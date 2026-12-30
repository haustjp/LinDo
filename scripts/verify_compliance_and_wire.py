#!/usr/bin/env python3
"""
Lindo Compliance, Trust-Level & Outbound Wire Hygiene Static Gate.

Enforces AGENTS.md §8 and official Linux.do Web wire invariants across ALL active stacks
(Rust lindo-core, native-ech, Desktop Tauri TS/Rust/Obj-C, Android Compose Kotlin,
HarmonyOS NEXT ArkTS) in < 1 second, fail-closed.

Rules:
  C1  No hidden Cloudflare challenge / Turnstile scraping / proactive CF refresh / auto OAuth approve.
  C2  No compliance-sensitive or inaccurate phrasing in production code, logs, comments, or UI copy.
  C3  No Lindo-branded User-Agent outside explicitly allowlisted GitHub/Pages app-update checkers.
  C4  No unregistered internal X-LinDo-* headers, and all 3 outbound wire strips remain intact.
  C5  Honest 60s user presence, in-memory timings parity, official /topics/timings alignment,
      official X-SILENCE-LOGGER casing, and intact Golden Wire Contract BDD suite.

Usage:
  python3 scripts/verify_compliance_and_wire.py
  python3 scripts/verify_compliance_and_wire.py --self-test
"""

from __future__ import annotations

import argparse
import os
import re
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path
from typing import Iterable, List, Sequence, Tuple

SCAN_ROOTS: Tuple[str, ...] = (
    "crates/lindo-core/src",
    "crates/lindo-core/assets",
    "native-ech/src",
    "desktop-tauri/src",
    "desktop-tauri/src-tauri/src",
    "desktop-tauri/src-tauri/native",
    "composeApp/src/commonMain",
    "composeApp/src/androidMain",
    "harmony-app/entry/src/main",
)

SCAN_EXTENSIONS: Tuple[str, ...] = (
    ".rs",
    ".ts",
    ".tsx",
    ".js",
    ".mjs",
    ".cjs",
    ".kt",
    ".ets",
    ".m",
    ".mm",
    ".h",
    ".swift",
)

SKIP_DIR_NAMES = {
    "target",
    "build",
    "node_modules",
    "dist",
    ".git",
    "__tests__",
    "__mocks__",
    "test",
    "ohosTest",
}

SKIP_FILE_SUFFIXES = (
    ".test.ts",
    ".test.tsx",
    ".test.js",
    ".test.ets",
    ".spec.ts",
    ".spec.tsx",
    "_tests.rs",
)

SKIP_EXACT_FILENAMES = {
    "tests.rs",
}

# Rule C1: Strictly forbidden compliance-risk patterns in production code.
C1_FORBIDDEN_PATTERNS: Tuple[Tuple[str, re.Pattern[str], str], ...] = (
    (
        "C1.hidden_silent_challenge",
        re.compile(r"__lindo_silent_challenge__|__lindo_preclearance", re.IGNORECASE),
        "Hidden silent challenge / pre-clearance MITM route is strictly forbidden (AGENTS.md §8.1).",
    ),
    (
        "C1.near_expiry_refresh",
        re.compile(
            r"maybe_silent_near_expiry_refresh|CF_NEAR_EXPIRY_SILENT_REFRESH",
            re.IGNORECASE,
        ),
        "Proactive near-expiry cf_clearance background refresh is strictly forbidden (AGENTS.md §8.1).",
    ),
    (
        "C1.turnstile_scraping_or_render",
        re.compile(
            r"data-sitekey|turnstile\.render\s*\(|challenges\.cloudflare\.com/turnstile/v0/api\.js",
            re.IGNORECASE,
        ),
        "Automated Turnstile sitekey scraping or hidden widget rendering is forbidden (AGENTS.md §8.1).",
    ),
    (
        "C1.oauth_auto_approve",
        re.compile(r"oauth2/approve", re.IGNORECASE),
        "Automated Connect OAuth approval without explicit user confirmation is forbidden (AGENTS.md §8.3).",
    ),
)

# Rule C2: Prohibited compliance-sensitive / inaccurate wording in production code, comments, logs & UI.
C2_FORBIDDEN_TERMS: Tuple[Tuple[str, re.Pattern[str]], ...] = (
    ("静默过盾", re.compile(r"静默过盾")),
    ("静默续期", re.compile(r"静默续期")),
    ("无感触发", re.compile(r"无感触发")),
    ("无损静默", re.compile(r"无损静默")),
    ("Pre-Clearance", re.compile(r"pre[-_ ]?clearance", re.IGNORECASE)),
    ("保级", re.compile(r"保级")),
    ("anti-drop", re.compile(r"anti[-_ ]drop", re.IGNORECASE)),
    ("zero-drop", re.compile(r"zero[-_ ]drop", re.IGNORECASE)),
    ("绕过盾/绕过风控", re.compile(r"绕过(?:盾|风控)")),
)

# Additional text resource / config files scanned for Rule C2 prohibited wording.
EXTRA_C2_FILES: Tuple[str, ...] = (
    "composeApp/src/androidMain/res/values/strings.xml",
    "desktop-tauri/src-tauri/tauri.conf.json",
)

# Rule C3: Lindo-branded User-Agents are ONLY allowed in dedicated GitHub/Pages app-update checkers.
C3_LINDO_UA_PATTERN = re.compile(
    r"LindoNetProbe|Lindo-Desktop/|Lindo-Android/|Lindo-Harmony/|(?<![A-Za-z0-9_/-])(?:Lindo|lindo-core)/[0-9]"
)
C3_UPDATER_ALLOWLIST = {
    "desktop-tauri/src-tauri/src/commands/update.rs",
    "composeApp/src/commonMain/kotlin/do_/linux/lindo/core/update/AppUpdateManager.kt",
    "harmony-app/entry/src/main/ets/core/update/AppUpdateManager.ets",
}

# Rule C4: Every internal X-LinDo-* header token must be explicitly registered and stripped before wire.
C4_X_LINDO_HEADER_PATTERN = re.compile(r"\bX-LinDo-[A-Za-z0-9-]+\b", re.IGNORECASE)
C4_REGISTERED_INTERNAL_HEADERS = {
    "x-lindo-referer",
    "x-lindo-force-retry",
    "x-lindo-connection-probe",
    "x-lindo-single-attempt",
    # Synthetic local OkHttp response header in Android image interceptor (never dispatched on wire).
    "x-lindo-image-disconnected",
}

# Rule C5: Any non-canonical casing of X-SILENCE-LOGGER (official Discourse CORS header is uppercase).
C5_ANY_SILENCE_LOGGER = re.compile(r'["\'](x-silence-logger)["\']', re.IGNORECASE)


@dataclass(frozen=True)
class Violation:
    rule_id: str
    rel_path: str
    line_no: int
    detail: str
    snippet: str = ""


def _is_ident_char(ch: str) -> bool:
    return ch.isalnum() or ch == "_"


def _try_consume_rust_raw_string_start(line_text: str, idx: int) -> Tuple[int, int] | None:
    """
    If `line_text[idx:]` starts a Rust raw string (`r"..."`, `r#"..."#`, `br#"..."#`, `cr#"..."#`),
    return `(hash_count, next_idx_after_opening_quote)`. Otherwise return None.
    """
    n = len(line_text)
    if idx > 0 and _is_ident_char(line_text[idx - 1]):
        return None
    pos = idx
    if line_text[pos] in ("b", "c") and pos + 1 < n and line_text[pos + 1] == "r":
        pos += 2
    elif line_text[pos] == "r":
        pos += 1
    else:
        return None
    hashes = 0
    while pos < n and line_text[pos] == "#":
        hashes += 1
        pos += 1
    if pos < n and line_text[pos] == '"':
        return hashes, pos + 1
    return None


def _try_consume_rust_char_literal(line_text: str, idx: int) -> int | None:
    """
    If `line_text[idx:]` starts a Rust char/byte literal (`'a'`, `'{'`, `'\\''`, `'\\u{7b}'`, `b'{'`),
    return the next index past the closing `'`. Lifetimes (`'a`, `'static`) return None.
    """
    n = len(line_text)
    q = idx
    if line_text[q] == "b" and q + 1 < n and line_text[q + 1] == "'":
        if q > 0 and _is_ident_char(line_text[q - 1]):
            return None
        q += 1
    if line_text[q] != "'" or q + 1 >= n:
        return None
    nxt = line_text[q + 1]
    if nxt == "\\":
        # Escaped char literal: scan past escape sequences until closing single quote on same line.
        pos = q + 2
        if pos >= n:
            return None
        pos += 1  # consume escaped char (handles \' and \\)
        while pos < n and line_text[pos] != "'":
            pos += 1
        return pos + 1 if pos < n and line_text[pos] == "'" else None
    if nxt != "'" and q + 2 < n and line_text[q + 2] == "'":
        return q + 3
    return None


def strip_rust_cfg_test_blocks(source: str) -> Tuple[str, List[int]]:
    """
    Replace Rust `#[cfg(test)]` items (modules, functions, impls) with blank lines so line numbers
    remain exact while unit tests inside src/*.rs do not trigger production-code rules.

    Handles Rust nested block comments (`/* ... */`), line comments (`//`), normal strings (`"..."`),
    raw strings (`r#"..."#`, `br#"..."#`, `cr#"..."#`), and char/byte literals (`'{'`, `'"'`, `'\\''`)
    so braces inside literals/comments never desynchronize brace depth. Returns `(stripped_text,
    unbalanced_start_lines)` so callers fail closed if a `#[cfg(test)]` item is unclosed.
    """
    lines = source.splitlines()
    out = list(lines)
    unbalanced_lines: List[int] = []
    n = len(lines)
    i = 0
    while i < n:
        stripped = lines[i].strip()
        if re.match(r"^#\[cfg\(test\)\]", stripped):
            start = i
            j = i + 1
            # Skip any chained attributes like #[allow(...)] or doc comments directly attached.
            while j < n and (
                lines[j].strip().startswith("#[")
                or lines[j].strip().startswith("///")
                or lines[j].strip().startswith("//")
                or lines[j].strip() == ""
            ):
                j += 1
            if j >= n:
                unbalanced_lines.append(start + 1)
                break
            # Find the item boundary (either `{ ... }` block or `;` for `mod tests;`).
            depth = 0
            seen_brace = False
            in_str = False
            raw_str_hashes: int | None = None
            block_comment_depth = 0
            k = j
            while k < n:
                line_text = lines[k]
                line_len = len(line_text)
                escape = False
                idx = 0
                while idx < line_len:
                    ch = line_text[idx]
                    if block_comment_depth > 0:
                        if ch == "/" and idx + 1 < line_len and line_text[idx + 1] == "*":
                            block_comment_depth += 1
                            idx += 2
                            continue
                        if ch == "*" and idx + 1 < line_len and line_text[idx + 1] == "/":
                            block_comment_depth -= 1
                            idx += 2
                            continue
                        idx += 1
                        continue
                    if raw_str_hashes is not None:
                        if ch == '"':
                            hashes_end = idx + 1 + raw_str_hashes
                            if hashes_end <= line_len and all(
                                line_text[p] == "#" for p in range(idx + 1, hashes_end)
                            ):
                                raw_str_hashes = None
                                idx = hashes_end
                                continue
                        idx += 1
                        continue
                    if in_str:
                        if escape:
                            escape = False
                        elif ch == "\\":
                            escape = True
                        elif ch == '"':
                            in_str = False
                        idx += 1
                        continue

                    # Normal Rust code state
                    if ch == "/" and idx + 1 < line_len and line_text[idx + 1] == "/":
                        break
                    if ch == "/" and idx + 1 < line_len and line_text[idx + 1] == "*":
                        block_comment_depth = 1
                        idx += 2
                        continue
                    raw_start = _try_consume_rust_raw_string_start(line_text, idx)
                    if raw_start is not None:
                        raw_str_hashes, idx = raw_start
                        continue
                    char_end = _try_consume_rust_char_literal(line_text, idx)
                    if char_end is not None:
                        idx = char_end
                        continue
                    if ch == '"':
                        in_str = True
                        escape = False
                        idx += 1
                        continue
                    if ch == "{":
                        depth += 1
                        seen_brace = True
                    elif ch == "}":
                        if depth > 0:
                            depth -= 1
                    elif ch == ";" and not seen_brace:
                        seen_brace = True
                        depth = 0
                        break
                    idx += 1
                if seen_brace and depth == 0 and block_comment_depth == 0 and not in_str and raw_str_hashes is None:
                    break
                k += 1
            if not (seen_brace and depth == 0 and block_comment_depth == 0 and not in_str and raw_str_hashes is None):
                unbalanced_lines.append(start + 1)
                break
            end = min(k, n - 1)
            for blank_idx in range(start, end + 1):
                out[blank_idx] = ""
            i = end + 1
            continue
        i += 1
    return "\n".join(out), unbalanced_lines


def iter_production_files(root: Path) -> Iterable[Tuple[str, Path]]:
    for rel_root in SCAN_ROOTS:
        base = root / rel_root
        if not base.exists():
            continue
        for dirpath, dirnames, filenames in os.walk(base):
            dirnames[:] = sorted(d for d in dirnames if d not in SKIP_DIR_NAMES)
            for fname in sorted(filenames):
                if fname in SKIP_EXACT_FILENAMES:
                    continue
                if fname.endswith(SKIP_FILE_SUFFIXES):
                    continue
                if not fname.endswith(SCAN_EXTENSIONS):
                    continue
                fpath = Path(dirpath) / fname
                rel = fpath.relative_to(root).as_posix()
                yield rel, fpath


def check_structural_invariants(root: Path) -> List[Violation]:
    violations: List[Violation] = []

    def require_file_contains(
        rule_id: str,
        rel_path: str,
        needles: Sequence[Tuple[str, str]],
        allow_missing_file: bool = False,
    ) -> None:
        fpath = root / rel_path
        if not fpath.exists():
            if not allow_missing_file:
                violations.append(
                    Violation(
                        rule_id=rule_id,
                        rel_path=rel_path,
                        line_no=1,
                        detail="Required compliance-guarded file is missing.",
                    )
                )
            return
        text = fpath.read_text(encoding="utf-8", errors="replace")
        for needle, reason in needles:
            if needle not in text:
                violations.append(
                    Violation(
                        rule_id=rule_id,
                        rel_path=rel_path,
                        line_no=1,
                        detail=f"Missing required invariant ({reason}): expected `{needle}`",
                    )
                )

    # C4: Mandatory outbound wire strips on all 3 platforms (Core + Android fallback + Harmony fallback)
    require_file_contains(
        "C4.wire_strip_core",
        "crates/lindo-core/src/bridge/site_transport.rs",
        [
            ('lower.starts_with("x-lindo-")', "Core outbound wire sanitizer must strip all X-LinDo-* headers"),
            ('safe_headers.retain(|k, _| !k.eq_ignore_ascii_case("discourse-present"));', "Core must strip Discourse-Present from non-timings background requests"),
        ],
    )
    require_file_contains(
        "C4.wire_strip_android",
        "composeApp/src/commonMain/kotlin/do_/linux/lindo/core/network/LinDoNetworkStack.kt",
        [
            ('!k.startsWith("X-LinDo-", ignoreCase = true)', "Android fallback must strip all unknown X-LinDo-* headers"),
        ],
    )
    require_file_contains(
        "C4.wire_strip_harmony",
        "harmony-app/entry/src/main/ets/core/network/DiscourseClient.ets",
        [
            ("lowK === 'x-lindo-single-attempt'", "Harmony fallback must extract x-lindo-single-attempt case-insensitively before building outbound headers"),
            ("else if (!lowK.startsWith('x-lindo-'))", "Harmony fallback must strip ALL X-LinDo-* headers before dispatch"),
        ],
    )
    harmony_dc = root / "harmony-app/entry/src/main/ets/core/network/DiscourseClient.ets"
    if harmony_dc.exists():
        dc_text = harmony_dc.read_text(encoding="utf-8", errors="replace")
        if "|| lowK === 'x-lindo-single-attempt'" in dc_text:
            violations.append(
                Violation(
                    rule_id="C4.wire_strip_harmony",
                    rel_path="harmony-app/entry/src/main/ets/core/network/DiscourseClient.ets",
                    line_no=1,
                    detail="Harmony fallback must NOT admit x-lindo-single-attempt into outbound headers map.",
                )
            )

    # C5: Golden Wire Contract BDD file must stay intact and non-empty
    bdd_rel = "crates/lindo-core/tests/compliance_wire_bdd.rs"
    bdd_path = root / bdd_rel
    if not bdd_path.exists() or bdd_path.stat().st_size < 500:
        violations.append(
            Violation(
                rule_id="C5.golden_bdd_missing",
                rel_path=bdd_rel,
                line_no=1,
                detail="Official-Web Golden Wire Contract BDD suite is missing or emptied.",
            )
        )

    # C5: Proactive near-expiry silent refresh must stay hard-disabled in Core
    require_file_contains(
        "C5.near_expiry_disabled",
        "crates/lindo-core/src/net/network_history.rs",
        [
            (
                "pub fn should_trigger_near_expiry_silent_refresh(",
                "ABI-safe near-expiry silent refresh gate function must exist",
            ),
        ],
    )
    nh_path = root / "crates/lindo-core/src/net/network_history.rs"
    if nh_path.exists():
        nh_text = nh_path.read_text(encoding="utf-8", errors="replace")
        m = re.search(
            r"pub fn should_trigger_near_expiry_silent_refresh\([^)]*\)\s*->\s*bool\s*\{([^}]*)\}",
            nh_text,
            re.DOTALL,
        )
        if not m or m.group(1).strip() != "false":
            violations.append(
                Violation(
                    rule_id="C5.near_expiry_reenabled",
                    rel_path="crates/lindo-core/src/net/network_history.rs",
                    line_no=1,
                    detail="should_trigger_near_expiry_silent_refresh MUST unconditionally return false (AGENTS.md §8.1).",
                )
            )

    # C5: Official POST /topics/timings alignment in Core
    require_file_contains(
        "C5.timings_official_alignment",
        "crates/lindo-core/src/discourse/connect_uploads.rs",
        [
            ('format!("{LINUX_DO_ORIGIN}/t/topic/{topic_id}")', "POST /topics/timings Referer must match official /t/topic/{id}"),
            ('.with_header("Accept", "*/*")', "POST /topics/timings Accept must match official */*"),
            ('.with_header("X-SILENCE-LOGGER", "true")', "POST /topics/timings must carry X-SILENCE-LOGGER: true"),
            ('.with_header("Discourse-Present", "true")', "POST /topics/timings must attach Discourse-Present: true when active"),
        ],
    )

    # C5: Honest 60s presence window across all 3 platforms + Harmony MessageBus activity forwarding
    require_file_contains(
        "C5.presence_desktop",
        "desktop-tauri/src/lib/screenTrack.ts",
        [("USER_PRESENCE_WINDOW_MS = 60_000", "Desktop ScreenTrack presence window must be 60_000ms")],
    )
    require_file_contains(
        "C5.presence_desktop_mb",
        "desktop-tauri/src/lib/messageBus.ts",
        [("USER_PRESENCE_IDLE_MS = 60_000", "Desktop MessageBus presence window must be 60_000ms")],
    )
    require_file_contains(
        "C5.presence_desktop_enhanced",
        "desktop-tauri/src/lib/enhancedReading.ts",
        [("ENHANCED_READ_USER_PRESENCE_MS = 60_000", "Desktop EnhancedReading presence window must be 60_000ms")],
    )
    require_file_contains(
        "C5.presence_android",
        "composeApp/src/commonMain/kotlin/do_/linux/lindo/core/connect/ConnectAndActivityEngine.kt",
        [("USER_UNSEEN_TIMEOUT_MS = 60_000L", "Android UserPresenceService window must be 60_000L")],
    )
    require_file_contains(
        "C5.presence_android_timings",
        "composeApp/src/commonMain/kotlin/do_/linux/lindo/core/network/LinDoNetworkStack.kt",
        [('put("isPresent", UserPresenceService.isPresent())', "Android sendTopicTimings must use UserPresenceService.isPresent()")],
    )
    require_file_contains(
        "C5.presence_harmony_bridge",
        "harmony-app/entry/src/main/ets/core/network/ArkWebApiBridge.ets",
        [("isUserPresent(", "Harmony ArkWebApiBridge must expose 60s isUserPresent()")],
    )
    require_file_contains(
        "C5.presence_harmony_mb",
        "harmony-app/entry/src/main/ets/core/network/HarmonyMessageBusClient.ets",
        [("MB_USER_PRESENCE_IDLE_MS: number = 60000", "Harmony MessageBus presence window must be 60000ms")],
    )
    require_file_contains(
        "C5.presence_harmony_index_forward",
        "harmony-app/entry/src/main/ets/pages/Index.ets",
        [("HarmonyMessageBusClient.shared().markUserActivity()", "Harmony Index.ets must forward touch/key activity to HarmonyMessageBusClient")],
    )

    return violations


def scan_workspace(root: Path, check_structural: bool = True) -> Tuple[int, List[Violation]]:
    violations: List[Violation] = []
    scanned_files = 0

    for rel, fpath in iter_production_files(root):
        scanned_files += 1
        raw = fpath.read_text(encoding="utf-8", errors="replace")
        if rel.endswith(".rs"):
            text, unbalanced_lines = strip_rust_cfg_test_blocks(raw)
            for bad_line in unbalanced_lines:
                violations.append(
                    Violation(
                        "C0.rust_cfg_test_parse_error",
                        rel,
                        bad_line,
                        "Unbalanced #[cfg(test)] block could hide downstream production code from compliance scan.",
                    )
                )
        else:
            text = raw
        lines = text.splitlines()

        for idx, line in enumerate(lines, start=1):
            if not line:
                continue

            # Rule C1
            for rule_id, pat, msg in C1_FORBIDDEN_PATTERNS:
                if pat.search(line):
                    violations.append(
                        Violation(rule_id, rel, idx, msg, line.strip()[:140])
                    )

            # Rule C2
            for term_label, pat in C2_FORBIDDEN_TERMS:
                if pat.search(line):
                    violations.append(
                        Violation(
                            "C2.prohibited_wording",
                            rel,
                            idx,
                            f"Forbidden compliance-sensitive wording `{term_label}` in production code/logs/comments (AGENTS.md §8.4).",
                            line.strip()[:140],
                        )
                    )

            # Rule C3
            if rel not in C3_UPDATER_ALLOWLIST and C3_LINDO_UA_PATTERN.search(line):
                violations.append(
                    Violation(
                        "C3.lindo_user_agent_leak",
                        rel,
                        idx,
                        "Lindo-branded User-Agent is forbidden outside allowlisted GitHub/Pages app-update checkers.",
                        line.strip()[:140],
                    )
                )

            # Rule C4
            for match in C4_X_LINDO_HEADER_PATTERN.finditer(line):
                token = match.group(0)
                if token.lower() not in C4_REGISTERED_INTERNAL_HEADERS:
                    violations.append(
                        Violation(
                            "C4.unregistered_x_lindo_header",
                            rel,
                            idx,
                            f"Unregistered internal header `{token}` — register and verify outbound wire stripping before use.",
                            line.strip()[:140],
                        )
                    )

            # Rule C5: any non-canonical casing of X-SILENCE-LOGGER
            for match in C5_ANY_SILENCE_LOGGER.finditer(line):
                if match.group(1) != "X-SILENCE-LOGGER":
                    violations.append(
                        Violation(
                            "C5.header_casing_drift",
                            rel,
                            idx,
                            f"Use canonical uppercase `X-SILENCE-LOGGER` instead of `{match.group(1)}`.",
                            line.strip()[:140],
                        )
                    )

    # Rule C2 on additional resource / config files (e.g., Android strings.xml, tauri.conf.json)
    for rel in EXTRA_C2_FILES:
        fpath = root / rel
        if not fpath.exists():
            continue
        scanned_files += 1
        for idx, line in enumerate(fpath.read_text(encoding="utf-8", errors="replace").splitlines(), start=1):
            for term_label, pat in C2_FORBIDDEN_TERMS:
                if pat.search(line):
                    violations.append(
                        Violation(
                            "C2.prohibited_wording",
                            rel,
                            idx,
                            f"Forbidden compliance-sensitive wording `{term_label}` in resource/config file (AGENTS.md §8.4).",
                            line.strip()[:140],
                        )
                    )

    if check_structural:
        violations.extend(check_structural_invariants(root))

    return scanned_files, violations


def run_self_test() -> int:
    """Prove every single rule C1..C5 fails closed on synthetic violations."""
    with tempfile.TemporaryDirectory(prefix="lindo-compliance-selftest-") as tmp:
        root = Path(tmp)
        samples = {
            "crates/lindo-core/src/fake_c1.rs": (
                'const R: &str = "/__lindo_silent_challenge__";\n'
                'const S: &str = "data-sitekey";\n'
                'const O: &str = "https://connect.linux.do/oauth2/approve";\n'
                '#[cfg(test)]\nmod tests {\n'
                '  /* nested /* { */ block comment { */\n'
                '  const C1: char = \'{\';\n'
                '  const C2: char = \'"\';\n'
                '  const RAW: &str = r#" { "unbalanced" "#;\n'
                '  const IGNORED: &str = "静默过盾";\n'
                '}\n'
                'const AFTER_TEST_UA: &str = "Lindo/1.2.6";\n'
            ),
            "crates/lindo-core/src/fake_unclosed_test.rs": (
                '#[cfg(test)]\nmod broken {\n  fn x() {\n'
            ),
            "desktop-tauri/src/fake_c2.ts": (
                'export const msg = "准备静默续期并保级";\n'
            ),
            "composeApp/src/androidMain/res/values/strings.xml": (
                '<resources><string name="bad">静默过盾</string></resources>\n'
            ),
            "native-ech/src/fake_c3.rs": (
                'const UA: &str = "User-Agent: LindoNetProbe/1.0";\n'
                '// Targeted test: crates/lindo-core/Cargo.toml (must NOT false-positive)\n'
                'const UA2: &str = "lindo-core/1.2.6";\n'
            ),
            "desktop-tauri/src-tauri/src/attachments/fake_c3_attach.rs": (
                'const UA: &str = "Lindo-Desktop/1.2.5";\n'
            ),
            "crates/lindo-core/src/fake_c4.rs": (
                'const HDR: &str = "X-LinDo-Sneaky-Tag";\n'
                'const CASE1: &str = "X-Silence-Logger";\n'
                'const CASE2: &str = "x-silence-logger";\n'
                'const OK_CASE: &str = "X-SILENCE-LOGGER";\n'
            ),
            # Allowlisted updater UA must NOT fail C3
            "desktop-tauri/src-tauri/src/commands/update.rs": (
                'const UA: &str = "Lindo-Desktop/1.2.5";\n'
            ),
        }
        for rel, body in samples.items():
            p = root / rel
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_text(body, encoding="utf-8")

        _, violations = scan_workspace(root, check_structural=True)
        rule_ids = {v.rule_id for v in violations}
        expected = {
            "C0.rust_cfg_test_parse_error",
            "C1.hidden_silent_challenge",
            "C1.turnstile_scraping_or_render",
            "C1.oauth_auto_approve",
            "C2.prohibited_wording",
            "C3.lindo_user_agent_leak",
            "C4.unregistered_x_lindo_header",
            "C4.wire_strip_core",
            "C5.header_casing_drift",
            "C5.golden_bdd_missing",
        }
        missing = expected - rule_ids
        if missing:
            sys.stderr.write(f"[COMPLIANCE-GATE SELF-TEST] FAILED: missed rules {sorted(missing)}\n")
            return 1
        # Verify production code after complex #[cfg(test)] block was NOT swallowed
        after_test_ua_hits = [
            v for v in violations if v.rel_path.endswith("fake_c1.rs") and v.rule_id == "C3.lindo_user_agent_leak"
        ]
        # Verify both mixed-case & lowercase X-SILENCE-LOGGER were flagged, while canonical uppercase was not
        case_hits = [
            v for v in violations if v.rel_path.endswith("fake_c4.rs") and v.rule_id == "C5.header_casing_drift"
        ]
        # Verify strings.xml C2 wording was flagged
        strings_xml_hits = [
            v for v in violations if v.rel_path.endswith("strings.xml") and v.rule_id == "C2.prohibited_wording"
        ]
        # Verify allowlisted updater file produced zero violations and #[cfg(test)] was skipped
        updater_hits = [v for v in violations if v.rel_path.endswith("commands/update.rs")]
        cfg_test_hits = [
            v for v in violations if v.rel_path.endswith("fake_c1.rs") and v.rule_id == "C2.prohibited_wording"
        ]
        if (
            not after_test_ua_hits
            or len(case_hits) != 2
            or not strings_xml_hits
            or updater_hits
            or cfg_test_hits
        ):
            sys.stderr.write(
                f"[COMPLIANCE-GATE SELF-TEST] FAILED: after_test_ua={after_test_ua_hits}, "
                f"case_hits={case_hits}, strings_xml={strings_xml_hits}, "
                f"updater={updater_hits}, cfg_test={cfg_test_hits}\n"
            )
            return 1
        print(f"[COMPLIANCE-GATE SELF-TEST] PASS: verified {len(expected)} fail-closed rule classes and 0 false positives.")
        return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Lindo Compliance, Trust-Level & Outbound Wire Hygiene Gate")
    parser.add_argument("--self-test", action="store_true", help="Run fail-closed synthetic self-tests")
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parent.parent)
    args = parser.parse_args()

    if args.self_test:
        return run_self_test()

    scanned, violations = scan_workspace(args.root, check_structural=True)
    if violations:
        sys.stderr.write(
            f"[COMPLIANCE-GATE] FAIL: {len(violations)} violation(s) found across {scanned} production files:\n"
        )
        for v in violations:
            loc = f"{v.rel_path}:{v.line_no}"
            sys.stderr.write(f"  - [{v.rule_id}] {loc}: {v.detail}\n")
            if v.snippet:
                sys.stderr.write(f"      > {v.snippet}\n")
        return 1

    print(
        f"[COMPLIANCE-GATE] PASS: {scanned} production files audited across Core / native-ech / "
        f"Desktop / Android / HarmonyOS — 0 compliance, trust-level, or wire-fingerprint violations."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
