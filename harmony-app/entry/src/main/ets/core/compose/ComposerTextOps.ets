// @contract
// Owned state:    none (pure cursor-aware Markdown selection wrapping & line-prefix text transforms)
// Inputs/Events:  ComposerTextEditResult, wrapSelectionText, toggleLinePrefixText, insertAtCursorText
// Forbidden:      UI/storage side effects or @kit imports
// Log tag:        [harmony.composer.text_ops]
// Targeted test:  node scripts/test-harmony-regressions.cjs

export class ComposerTextEditResult {
  readonly text: string;
  readonly selectionStart: number;
  readonly selectionEnd: number;

  constructor(text: string, selectionStart: number, selectionEnd: number) {
    this.text = text;
    this.selectionStart = selectionStart;
    this.selectionEnd = selectionEnd;
  }
}

function alignUtf16SurrogateBoundary(raw: string, offset: number): number {
  if (offset <= 0 || offset >= raw.length) {
    return offset;
  }
  const curr: number = raw.charCodeAt(offset);
  const prev: number = raw.charCodeAt(offset - 1);
  if (curr >= 0xDC00 && curr <= 0xDFFF && prev >= 0xD800 && prev <= 0xDBFF) {
    return offset - 1;
  }
  return offset;
}

function clampSelectionRange(raw: string, selStart: number, selEnd: number): number[] {
  const len: number = raw.length;
  if (!Number.isFinite(selStart) || !Number.isFinite(selEnd) || selStart < 0 || selEnd < 0) {
    return [len, len];
  }
  const s: number = alignUtf16SurrogateBoundary(raw, Math.max(0, Math.min(len, Math.floor(selStart))));
  const e: number = alignUtf16SurrogateBoundary(raw, Math.max(0, Math.min(len, Math.floor(selEnd))));
  return s <= e ? [s, e] : [e, s];
}

/**
 * 光标/选区感知包裹（如 Bold `**...**`、Italic `*...*`、Strike `~~...~~`、Code `` `...` ``、Spoiler `[spoiler]...[/spoiler]`）：
 * - 有选中内容时：若首尾已被完全相同标记包裹则脱去（toggle），否则原地包裹选区；
 * - 无选中内容时：在光标处插入 `prefix + placeholder + suffix`，并将光标/选区落在 placeholder 上。
 */
export function wrapSelectionText(
  raw: string,
  selStart: number,
  selEnd: number,
  prefix: string,
  suffix: string,
  placeholder: string = ''
): ComposerTextEditResult {
  const bounds: number[] = clampSelectionRange(raw, selStart, selEnd);
  const start: number = bounds[0];
  const end: number = bounds[1];
  const before: string = raw.slice(0, start);
  const selected: string = raw.slice(start, end);
  const after: string = raw.slice(end);

  if (selected.length > 0) {
    if (
      prefix.length > 0 &&
      suffix.length > 0 &&
      before.endsWith(prefix) &&
      after.startsWith(suffix)
    ) {
      const unwrapped: string = before.slice(0, before.length - prefix.length) +
        selected +
        after.slice(suffix.length);
      const nextStart: number = start - prefix.length;
      return new ComposerTextEditResult(unwrapped, nextStart, nextStart + selected.length);
    }
    const wrapped: string = before + prefix + selected + suffix + after;
    const nextStart: number = start + prefix.length;
    return new ComposerTextEditResult(wrapped, nextStart, nextStart + selected.length);
  }

  const inner: string = placeholder;
  const inserted: string = before + prefix + inner + suffix + after;
  const innerStart: number = start + prefix.length;
  return new ComposerTextEditResult(inserted, innerStart, innerStart + inner.length);
}

/**
 * 光标/选区感知行前缀切换（如 `> `、`- `、`- [ ] `、`## `）：
 * - 对选区覆盖的所有行（或光标所在当前行）统一加/去 `prefix`；
 * - 若所有非空行均已含该前缀则全部移除，否则为缺少前缀的行补齐。
 */
export function toggleLinePrefixText(
  raw: string,
  selStart: number,
  selEnd: number,
  prefix: string
): ComposerTextEditResult {
  const bounds: number[] = clampSelectionRange(raw, selStart, selEnd);
  const start: number = bounds[0];
  const end: number = bounds[1];

  const lineStart: number = start <= 0 ? 0 : (raw.lastIndexOf('\n', start - 1) + 1);
  const searchEndAnchor: number = end > start && raw.charAt(end - 1) === '\n' ? end - 1 : end;
  const nextNl: number = raw.indexOf('\n', searchEndAnchor);
  const lineEnd: number = nextNl >= 0 ? nextNl : raw.length;

  const block: string = raw.slice(lineStart, lineEnd);
  const lines: string[] = block.split('\n');
  let hasNonEmptyLine: boolean = false;
  for (let i = 0; i < lines.length; i++) {
    if (lines[i].trim().length > 0) {
      hasNonEmptyLine = true;
      break;
    }
  }
  let allHavePrefix: boolean = lines.length > 0;
  for (let i = 0; i < lines.length; i++) {
    if (hasNonEmptyLine && lines[i].trim().length === 0) {
      continue;
    }
    if (!lines[i].startsWith(prefix)) {
      allHavePrefix = false;
      break;
    }
  }

  const nextLines: string[] = [];
  for (let i = 0; i < lines.length; i++) {
    const line: string = lines[i];
    if (hasNonEmptyLine && line.trim().length === 0) {
      nextLines.push(line);
    } else if (allHavePrefix) {
      nextLines.push(line.startsWith(prefix) ? line.slice(prefix.length) : line);
    } else if (line.startsWith(prefix)) {
      nextLines.push(line);
    } else {
      nextLines.push(prefix + line);
    }
  }
  const replacedBlock: string = nextLines.join('\n');
  const nextText: string = raw.slice(0, lineStart) + replacedBlock + raw.slice(lineEnd);
  const nextCursor: number = lineStart + replacedBlock.length;
  return new ComposerTextEditResult(nextText, nextCursor, nextCursor);
}

/**
 * 在当前光标处精确插入行内片段或独立 Markdown 块，避免所有工具按钮无脑追加到文末。
 */
export function insertAtCursorText(
  raw: string,
  selStart: number,
  selEnd: number,
  snippet: string,
  asBlock: boolean = false
): ComposerTextEditResult {
  const bounds: number[] = clampSelectionRange(raw, selStart, selEnd);
  const start: number = bounds[0];
  const end: number = bounds[1];
  const before: string = raw.slice(0, start);
  const after: string = raw.slice(end);

  if (!asBlock) {
    const needSpaceBefore: boolean = before.length > 0 &&
      !before.endsWith('\n') &&
      !before.endsWith(' ') &&
      !snippet.startsWith(' ') &&
      !snippet.startsWith('\n');
    const chunk: string = (needSpaceBefore ? ' ' : '') + snippet;
    const nextText: string = before + chunk + after;
    const nextCursor: number = before.length + chunk.length;
    return new ComposerTextEditResult(nextText, nextCursor, nextCursor);
  }

  let lead: string = '';
  if (before.length > 0) {
    if (before.endsWith('\n\n')) {
      lead = '';
    } else if (before.endsWith('\n')) {
      lead = '\n';
    } else {
      lead = '\n\n';
    }
  }
  const cleanSnippet: string = snippet.replace(/\n+$/, '');
  const trail: string = after.length === 0 ? '\n' : (after.startsWith('\n') ? '\n' : '\n\n');
  const nextText: string = before + lead + cleanSnippet + trail + after;
  const nextCursor: number = before.length + lead.length + cleanSnippet.length + 1;
  return new ComposerTextEditResult(nextText, nextCursor, nextCursor);
}
