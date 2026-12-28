// @contract
// Owned state:    none (pure helpers for inline child reply media previews and exact post timestamps)
// Inputs/Events:  extractInlineReplyImageUrls, formatExactPostTime
// Forbidden:      network/storage side effects or @kit imports
// Log tag:        [harmony.ui.inline_reply_helpers]
// Targeted test:  node scripts/test-harmony-regressions.cjs

import { normalizeAbsoluteLinuxDoUrl } from '../core/theme/LinDoPalette';

function pad2Num(n: number): string {
  return Math.max(0, Math.floor(n)).toString().padStart(2, '0');
}

/**
 * 将 ISO 时间格式化为精确日期时间 (`yyyy/MM/dd HH:mm`)，对齐 Android `showExactPostTime`。
 */
export function formatExactPostTime(rawIso: string): string {
  const clean: string = rawIso.trim();
  if (clean.length === 0) {
    return '';
  }
  const ts: number = Date.parse(clean);
  if (Number.isNaN(ts) || ts <= 0) {
    return clean.replace('T', ' ').split('.')[0].split('Z')[0].slice(0, 16);
  }
  const dt: Date = new Date(ts);
  return dt.getFullYear().toString() + '/' +
    pad2Num(dt.getMonth() + 1) + '/' +
    pad2Num(dt.getDate()) + ' ' +
    pad2Num(dt.getHours()) + ':' +
    pad2Num(dt.getMinutes());
}

/**
 * 从楼中楼子回复 `cookedHtml` 中提取非表情、非头像的插图 URL（最多 `limit` 张），用于原地缩略图条展示与点击查看大图。
 */
export function extractInlineReplyImageUrls(cookedHtml: string, limit: number = 3): string[] {
  if (cookedHtml.trim().length === 0 || limit <= 0) {
    return [];
  }
  const out: string[] = [];
  const seen: Set<string> = new Set<string>();
  const imgRe: RegExp = /<img\b([^>]*)>/gi;
  let m: RegExpExecArray | null = imgRe.exec(cookedHtml);
  while (m !== null && out.length < limit) {
    const attrs: string = m[1] ?? '';
    const isDecorative: boolean = /class\s*=\s*(?:"[^"]*(?:emoji|avatar|site-icon|favicon)[^"]*"|'[^']*(?:emoji|avatar|site-icon|favicon)[^']*')/i.test(attrs);
    if (!isDecorative) {
      const srcM: RegExpExecArray | null = /(?:^|[\s"'/])src\s*=\s*(?:"([^"]*)"|'([^']*)')/i.exec(attrs);
      const primarySrc: string = (srcM !== null ? (srcM[1] ?? srcM[2] ?? '') : '').trim();
      const dataSrcM: RegExpExecArray | null = /\bdata-src\s*=\s*(?:"([^"]*)"|'([^']*)')/i.exec(attrs);
      const fallbackSrc: string = (dataSrcM !== null ? (dataSrcM[1] ?? dataSrcM[2] ?? '') : '').trim();
      const rawSrc: string = (primarySrc.length > 0 && !primarySrc.toLowerCase().startsWith('data:'))
        ? primarySrc
        : fallbackSrc;
      if (rawSrc.length > 0 && !rawSrc.includes('/images/emoji/') && !rawSrc.includes('/user_avatar/')) {
        const absUrl: string = normalizeAbsoluteLinuxDoUrl(rawSrc);
        if (absUrl.length > 0 && !seen.has(absUrl)) {
          seen.add(absUrl);
          out.push(absUrl);
        }
      }
    }
    if (imgRe.lastIndex === m.index) {
      imgRe.lastIndex += 1;
    }
    m = imgRe.exec(cookedHtml);
  }
  return out;
}
