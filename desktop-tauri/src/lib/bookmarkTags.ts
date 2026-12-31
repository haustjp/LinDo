export interface ParsedBookmarkName {
  tags: string[];
  note: string;
}

const MAX_BOOKMARK_NAME_LEN = 100;
const MAX_BOOKMARK_TAGS = 8;
const MAX_TAG_LEN = 24;
const MAX_HISTORY_TAGS = 40;
const MAX_HISTORY_NOTES = 40;
const LEADING_TAG_RE = /^#([^\s#,，]{1,24})(?:\s+|$)/;

/** Normalize a plain bookmark remark, discarding empty strings and `?` placeholders (matching FluxDO). */
export function normalizeBookmarkNote(raw?: string | null): string {
  const cleaned = String(raw || "").replace(/\s+/g, " ").trim();
  if (!cleaned || cleaned === "?" || cleaned === "？") return "";
  return cleaned;
}

export function normalizeBookmarkTag(raw: string): string {
  const cleaned = raw
    .trim()
    .replace(/^[#＃]+/, "")
    .replace(/[\s#,，]+/g, "")
    .slice(0, MAX_TAG_LEN);
  return cleaned;
}

export function parseBookmarkName(raw?: string | null): ParsedBookmarkName {
  let rest = String(raw || "").trim();
  if (!rest) return { tags: [], note: "" };

  const tags: string[] = [];
  const seen = new Set<string>();
  while (rest.startsWith("#") && tags.length < MAX_BOOKMARK_TAGS) {
    const match = LEADING_TAG_RE.exec(rest);
    if (!match) break;
    const tag = normalizeBookmarkTag(match[1]);
    if (tag) {
      const lower = tag.toLowerCase();
      if (!seen.has(lower)) {
        seen.add(lower);
        tags.push(tag);
      }
    }
    rest = rest.slice(match[0].length).trimStart();
  }

  if (rest.startsWith("· #")) {
    rest = rest.slice(2);
  }
  return { tags, note: rest.trim() };
}

export function serializeBookmarkName(tags: readonly string[], note: string): string {
  const uniqueTags: string[] = [];
  const seen = new Set<string>();
  for (const raw of tags) {
    const t = normalizeBookmarkTag(raw);
    if (!t) continue;
    const lower = t.toLowerCase();
    if (seen.has(lower)) continue;
    seen.add(lower);
    uniqueTags.push(t);
    if (uniqueTags.length >= MAX_BOOKMARK_TAGS) break;
  }

  let cleanNote = note.replace(/\s+/g, " ").trim();
  if (cleanNote.startsWith("#")) {
    cleanNote = `· ${cleanNote}`;
  }

  const prefix = uniqueTags.map((t) => `#${t}`).join(" ");
  const combined =
    prefix && cleanNote ? `${prefix} ${cleanNote}` : prefix || cleanNote;
  return Array.from(combined).slice(0, MAX_BOOKMARK_NAME_LEN).join("").trim();
}

function historyStorageKey(username?: string | null): string {
  const acct = (username || "default").trim().toLowerCase() || "default";
  return `lindo.bookmark_tags.v1:${acct}`;
}

function noteHistoryStorageKey(username?: string | null): string {
  const acct = (username || "default").trim().toLowerCase() || "default";
  return `lindo.bookmark_notes.v1:${acct}`;
}

export function loadBookmarkNoteHistory(username?: string | null): string[] {
  if (typeof localStorage === "undefined") return [];
  try {
    const raw = localStorage.getItem(noteHistoryStorageKey(username));
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    const out: string[] = [];
    const seen = new Set<string>();
    for (const item of parsed) {
      if (typeof item !== "string") continue;
      const n = normalizeBookmarkNote(item);
      if (!n) continue;
      const lower = n.toLowerCase();
      if (seen.has(lower)) continue;
      seen.add(lower);
      out.push(n);
      if (out.length >= MAX_HISTORY_NOTES) break;
    }
    return out;
  } catch {
    return [];
  }
}

function writeBookmarkNoteHistory(username: string | null | undefined, list: string[]): string[] {
  const capped = list.slice(0, MAX_HISTORY_NOTES);
  if (typeof localStorage !== "undefined") {
    try {
      localStorage.setItem(noteHistoryStorageKey(username), JSON.stringify(capped));
    } catch {
      // ignore quota failures
    }
  }
  return capped;
}

export function recordBookmarkNote(
  username: string | null | undefined,
  note: string | null | undefined
): string[] {
  const n = normalizeBookmarkNote(note);
  const existing = loadBookmarkNoteHistory(username);
  if (!n) return existing;
  const merged: string[] = [n];
  const seen = new Set<string>([n.toLowerCase()]);
  for (const item of existing) {
    const clean = normalizeBookmarkNote(item);
    if (!clean) continue;
    const lower = clean.toLowerCase();
    if (seen.has(lower)) continue;
    seen.add(lower);
    merged.push(clean);
    if (merged.length >= MAX_HISTORY_NOTES) break;
  }
  return writeBookmarkNoteHistory(username, merged);
}

export function loadBookmarkTagHistory(username?: string | null): string[] {
  if (typeof localStorage === "undefined") return [];
  try {
    const raw = localStorage.getItem(historyStorageKey(username));
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    const out: string[] = [];
    const seen = new Set<string>();
    for (const item of parsed) {
      if (typeof item !== "string") continue;
      const t = normalizeBookmarkTag(item);
      if (!t) continue;
      const lower = t.toLowerCase();
      if (seen.has(lower)) continue;
      seen.add(lower);
      out.push(t);
      if (out.length >= MAX_HISTORY_TAGS) break;
    }
    return out;
  } catch {
    return [];
  }
}

function writeBookmarkTagHistory(username: string | null | undefined, list: string[]): string[] {
  const capped = list.slice(0, MAX_HISTORY_TAGS);
  if (typeof localStorage !== "undefined") {
    try {
      localStorage.setItem(historyStorageKey(username), JSON.stringify(capped));
    } catch {
      // ignore quota failures
    }
  }
  return capped;
}

export function recordBookmarkTags(
  username: string | null | undefined,
  tags: readonly string[]
): string[] {
  const existing = loadBookmarkTagHistory(username);
  const merged: string[] = [];
  const seen = new Set<string>();
  for (const raw of [...tags, ...existing]) {
    const t = normalizeBookmarkTag(raw);
    if (!t) continue;
    const lower = t.toLowerCase();
    if (seen.has(lower)) continue;
    seen.add(lower);
    merged.push(t);
    if (merged.length >= MAX_HISTORY_TAGS) break;
  }
  return writeBookmarkTagHistory(username, merged);
}

export function ingestBookmarkNamesIntoHistory(
  username: string | null | undefined,
  names: readonly (string | null | undefined)[]
): string[] {
  const existing = loadBookmarkTagHistory(username);
  const extracted: string[] = [];
  const extractedNotes: string[] = [];
  for (const name of names) {
    if (!name) continue;
    const parsed = parseBookmarkName(name);
    for (const t of parsed.tags) extracted.push(t);
    const cleanNote = normalizeBookmarkNote(parsed.note);
    if (cleanNote) extractedNotes.push(cleanNote);
  }
  if (extractedNotes.length > 0) {
    const existingNotes = loadBookmarkNoteHistory(username);
    const mergedNotes: string[] = [];
    const seenNotes = new Set<string>();
    for (const raw of [...existingNotes, ...extractedNotes]) {
      const n = normalizeBookmarkNote(raw);
      if (!n) continue;
      const lower = n.toLowerCase();
      if (seenNotes.has(lower)) continue;
      seenNotes.add(lower);
      mergedNotes.push(n);
      if (mergedNotes.length >= MAX_HISTORY_NOTES) break;
    }
    writeBookmarkNoteHistory(username, mergedNotes);
  }
  if (extracted.length === 0) return existing;
  const merged: string[] = [];
  const seen = new Set<string>();
  for (const raw of [...existing, ...extracted]) {
    const t = normalizeBookmarkTag(raw);
    if (!t) continue;
    const lower = t.toLowerCase();
    if (seen.has(lower)) continue;
    seen.add(lower);
    merged.push(t);
    if (merged.length >= MAX_HISTORY_TAGS) break;
  }
  return writeBookmarkTagHistory(username, merged);
}

export function suggestBookmarkNotes(params: {
  username?: string | null;
  extractedNames?: readonly (string | null | undefined)[];
  currentNote?: string;
  limit?: number;
}): string[] {
  const current = normalizeBookmarkNote(params.currentNote).toLowerCase();
  const limit = Math.max(1, params.limit ?? 20);
  const candidates: string[] = [];
  const seen = new Set<string>();
  const pushNote = (raw: string | null | undefined) => {
    const n = normalizeBookmarkNote(raw);
    if (!n) return;
    const lower = n.toLowerCase();
    if (lower === current || seen.has(lower)) return;
    if (current && !lower.includes(current)) return;
    seen.add(lower);
    candidates.push(n);
  };
  for (const n of loadBookmarkNoteHistory(params.username)) {
    pushNote(n);
  }
  for (const rawName of params.extractedNames ?? []) {
    if (!rawName) continue;
    pushNote(parseBookmarkName(rawName).note);
  }
  return candidates.slice(0, limit);
}

export function suggestBookmarkTags(params: {
  username?: string | null;
  extractedNames?: readonly (string | null | undefined)[];
  selectedTags?: readonly string[];
  query?: string;
  limit?: number;
}): string[] {
  const selectedLower = new Set(
    (params.selectedTags ?? []).map((t) => normalizeBookmarkTag(t).toLowerCase()).filter(Boolean)
  );
  const q = normalizeBookmarkTag(params.query ?? "").toLowerCase();
  const limit = Math.max(1, params.limit ?? 12);

  const candidates: string[] = [];
  const seen = new Set<string>();
  const pushTag = (raw: string) => {
    const t = normalizeBookmarkTag(raw);
    if (!t) return;
    const lower = t.toLowerCase();
    if (selectedLower.has(lower) || seen.has(lower)) return;
    if (q && !lower.includes(q)) return;
    seen.add(lower);
    candidates.push(t);
  };

  for (const t of loadBookmarkTagHistory(params.username)) {
    pushTag(t);
  }
  for (const rawName of params.extractedNames ?? []) {
    if (!rawName) continue;
    for (const t of parseBookmarkName(rawName).tags) {
      pushTag(t);
    }
  }
  return candidates.slice(0, limit);
}

const BOOKMARK_TAG_SYNC_TTL_MS = 5 * 60 * 1000;
const BOOKMARK_TAG_SYNC_RETRY_COOLDOWN_MS = 60 * 1000;
const tagSyncNextAllowedAt = new Map<string, number>();
const tagSyncInFlight = new Map<string, Promise<string[]>>();

/**
 * Quietly pulls bookmark names from the server and merges any `#tag` prefixes into
 * the local per-account suggestion history. Cached with a 5-min TTL, in-flight deduped,
 * and cooled down for 60s on failure so opening the bookmark modal stays 429-safe.
 */
export async function syncBookmarkTagHistoryFromServer(
  username: string | null | undefined,
  fetchNames: (acct: string) => Promise<readonly (string | null | undefined)[]>
): Promise<string[]> {
  const acct = (username || "").trim();
  if (!acct) return loadBookmarkTagHistory(username);
  const key = acct.toLowerCase();
  const now = Date.now();
  const nextAllowed = tagSyncNextAllowedAt.get(key) ?? 0;
  if (now < nextAllowed) {
    return loadBookmarkTagHistory(acct);
  }
  const existingPromise = tagSyncInFlight.get(key);
  if (existingPromise) {
    return existingPromise;
  }

  const task = (async () => {
    try {
      const names = await fetchNames(acct);
      tagSyncNextAllowedAt.set(key, Date.now() + BOOKMARK_TAG_SYNC_TTL_MS);
      return ingestBookmarkNamesIntoHistory(acct, names);
    } catch {
      tagSyncNextAllowedAt.set(key, Date.now() + BOOKMARK_TAG_SYNC_RETRY_COOLDOWN_MS);
      return loadBookmarkTagHistory(acct);
    } finally {
      tagSyncInFlight.delete(key);
    }
  })();
  tagSyncInFlight.set(key, task);
  return task;
}
