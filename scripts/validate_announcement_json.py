#!/usr/bin/env python3
"""Validate website/public/announcement.json 1:1 against crates/lindo-core/src/announcement.rs."""

from __future__ import annotations

import argparse
from datetime import datetime, timezone
import json
from pathlib import Path
import re
import sys

ALLOWED_KEYS = frozenset({
    "schemaVersion",
    "enabled",
    "id",
    "display",
    "level",
    "title",
    "body",
    "topicId",
    "actionText",
    "minVersion",
    "maxVersion",
    "platforms",
    "startsAt",
    "endsAt",
})

ALLOWED_PLATFORMS = frozenset({
    "macos",
    "windows",
    "linux",
    "android",
    "harmony",
    "ios",
    "desktop",
    "mobile",
    "all",
})

MAX_BYTES = 16384
ID_RE = re.compile(r"^[A-Za-z0-9._-]{1,80}$")
SEMVER_RE = re.compile(r"^v?\d+\.\d+\.\d+(-[A-Za-z0-9.-]+)?(\+[A-Za-z0-9.-]+)?$")
UTC_TS_RE = re.compile(r"^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$")
FORBIDDEN_SINGLE_LINE_RE = re.compile(r"[\u0000-\u001f\u007f\u202a-\u202e\u2066-\u2069]")
FORBIDDEN_MULTILINE_RE = re.compile(r"[\u0000-\u0009\u000b-\u001f\u007f\u202a-\u202e\u2066-\u2069]")


def parse_utc_timestamp(value: object, field_name: str) -> datetime:
    if not isinstance(value, str) or not UTC_TS_RE.fullmatch(value):
        raise ValueError(f"{field_name} must use exact YYYY-MM-DDTHH:MM:SSZ UTC format, got {value!r}")
    try:
        parsed = datetime.strptime(value, "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=timezone.utc)
    except ValueError as exc:
        raise ValueError(f"{field_name} is not a valid calendar UTC timestamp: {value!r}") from exc
    if parsed.strftime("%Y-%m-%dT%H:%M:%SZ") != value:
        raise ValueError(f"{field_name} normalized mismatch: {value!r}")
    return parsed


def validate_manifest_bytes(raw_bytes: bytes, source_label: str = "<input>") -> str:
    if len(raw_bytes) > MAX_BYTES:
        raise ValueError(f"{source_label}: file exceeds {MAX_BYTES} bytes ({len(raw_bytes)} bytes)")
    try:
        raw_text = raw_bytes.decode("utf-8")
    except UnicodeDecodeError as exc:
        raise ValueError(f"{source_label}: invalid UTF-8") from exc
    if len(raw_text) > MAX_BYTES:
        raise ValueError(f"{source_label}: text length exceeded {MAX_BYTES}")

    try:
        root = json.loads(raw_text)
    except json.JSONDecodeError as exc:
        raise ValueError(f"{source_label}: invalid JSON ({exc})") from exc

    if not isinstance(root, dict):
        raise ValueError(f"{source_label}: top-level JSON value must be an object")

    unknown_keys = sorted(set(root.keys()) - ALLOWED_KEYS)
    if unknown_keys:
        raise ValueError(f"{source_label}: unexpected keys present (external URLs/HTML forbidden): {unknown_keys}")

    schema_version = root.get("schemaVersion")
    if type(schema_version) is not int or schema_version != 1:
        raise ValueError(f"{source_label}: schemaVersion must equal integer 1, got {schema_version!r}")

    enabled = root.get("enabled")
    if type(enabled) is not bool:
        raise ValueError(f"{source_label}: enabled must be boolean, got {enabled!r}")

    if not enabled:
        return f"OK {source_label}: disabled announcement manifest"

    ann_id = root.get("id")
    if not isinstance(ann_id, str) or not ID_RE.fullmatch(ann_id.strip()):
        raise ValueError(f"{source_label}: invalid id {ann_id!r}")

    display = root.get("display")
    if not isinstance(display, str) or display.strip() not in ("modal", "banner"):
        raise ValueError(f"{source_label}: display must be 'modal' or 'banner', got {display!r}")

    level = root.get("level", "info")
    if not isinstance(level, str) or level.strip() not in ("info", "warning"):
        raise ValueError(f"{source_label}: level must be 'info' or 'warning', got {level!r}")

    title = root.get("title")
    if not isinstance(title, str) or FORBIDDEN_SINGLE_LINE_RE.search(title):
        raise ValueError(f"{source_label}: title must be a clean single-line string")
    if not (1 <= len(title.strip()) <= 80):
        raise ValueError(f"{source_label}: title length must be 1..80 chars")

    body = root.get("body")
    if not isinstance(body, str):
        raise ValueError(f"{source_label}: body must be a string")
    norm_body = body.replace("\r\n", "\n")
    if FORBIDDEN_MULTILINE_RE.search(norm_body):
        raise ValueError(f"{source_label}: body contains forbidden control or bidi-override characters")
    if not (1 <= len(norm_body.strip()) <= 600):
        raise ValueError(f"{source_label}: body length must be 1..600 chars")

    topic_id = root.get("topicId", 0)
    if topic_id is not None:
        if type(topic_id) is not int or not (0 <= topic_id <= 2147483647):
            raise ValueError(f"{source_label}: topicId must be 0..2147483647 integer, got {topic_id!r}")

    action_text = root.get("actionText", "")
    if action_text is not None:
        if not isinstance(action_text, str) or FORBIDDEN_SINGLE_LINE_RE.search(action_text):
            raise ValueError(f"{source_label}: actionText must be a clean single-line string")
        if len(action_text.strip()) > 24:
            raise ValueError(f"{source_label}: actionText exceeds 24 chars")

    for ver_field in ("minVersion", "maxVersion"):
        ver_val = root.get(ver_field)
        if ver_val is not None:
            if not isinstance(ver_val, str):
                raise ValueError(f"{source_label}: {ver_field} must be a string")
            if ver_val.strip() and (len(ver_val.strip()) > 64 or not SEMVER_RE.fullmatch(ver_val.strip())):
                raise ValueError(f"{source_label}: invalid {ver_field} {ver_val!r}")

    platforms = root.get("platforms")
    if platforms is not None:
        if not isinstance(platforms, list):
            raise ValueError(f"{source_label}: platforms must be a list")
        for idx, item in enumerate(platforms):
            if not isinstance(item, str) or item.strip().lower() not in ALLOWED_PLATFORMS:
                raise ValueError(f"{source_label}: invalid platforms[{idx}]={item!r}")

    start_dt = None
    end_dt = None
    starts_raw = root.get("startsAt")
    if starts_raw is not None:
        if not isinstance(starts_raw, str):
            raise ValueError(f"{source_label}: startsAt must be a string")
        if starts_raw.strip():
            start_dt = parse_utc_timestamp(starts_raw.strip(), "startsAt")
    ends_raw = root.get("endsAt")
    if ends_raw is not None:
        if not isinstance(ends_raw, str):
            raise ValueError(f"{source_label}: endsAt must be a string")
        if ends_raw.strip():
            end_dt = parse_utc_timestamp(ends_raw.strip(), "endsAt")
    if start_dt is not None and end_dt is not None and end_dt <= start_dt:
        raise ValueError(f"{source_label}: endsAt must be strictly after startsAt")

    return (
        f"OK {source_label}: enabled id={ann_id.strip()} display={display.strip()} "
        f"level={level.strip()} topicId={topic_id or 0}"
    )


def run_self_test() -> None:
    disabled_ok = json.dumps({
        "schemaVersion": 1,
        "enabled": False,
    }).encode("utf-8")
    assert "disabled announcement" in validate_manifest_bytes(disabled_ok, "self-test-disabled")

    valid_enabled = {
        "schemaVersion": 1,
        "enabled": True,
        "id": "2026-12-31-proxy-first",
        "display": "modal",
        "level": "warning",
        "title": "默认网络模式更新",
        "body": "第一行说明\n第二行说明",
        "topicId": 3328943,
        "actionText": "查看详情",
        "minVersion": "1.2.6-beta.3",
        "maxVersion": "",
        "platforms": ["macos", "android", "harmony"],
        "startsAt": "2026-12-31T00:00:00Z",
        "endsAt": "2027-01-31T00:00:00Z",
    }
    assert "enabled id=2026-12-31-proxy-first" in validate_manifest_bytes(
        json.dumps(valid_enabled).encode("utf-8"),
        "self-test-enabled",
    )

    bad_cases = []
    for label, mutator in [
        ("bool_schema", lambda d: d.update({"schemaVersion": True})),
        ("non_bool_enabled", lambda d: d.update({"enabled": "true"})),
        ("bad_id", lambda d: d.update({"id": "bad id/with/slash"})),
        ("bad_display", lambda d: d.update({"display": "toast"})),
        ("bad_level", lambda d: d.update({"level": "danger"})),
        ("empty_title", lambda d: d.update({"title": "   "})),
        ("title_newline", lambda d: d.update({"title": "line1\nline2"})),
        ("body_bidi", lambda d: d.update({"body": "bad\u202etext"})),
        ("bool_topic_id", lambda d: d.update({"topicId": True})),
        ("neg_topic_id", lambda d: d.update({"topicId": -1})),
        ("external_url_key", lambda d: d.update({"url": "https://example.com"})),
        ("bad_platform", lambda d: d.update({"platforms": ["playstation"]})),
        ("inverted_window", lambda d: d.update({"endsAt": "2026-12-30T00:00:00Z"})),
    ]:
        payload = json.loads(json.dumps(valid_enabled))
        mutator(payload)
        bad_cases.append((label, json.dumps(payload).encode("utf-8")))

    bad_cases.append(("oversized", b" " * (MAX_BYTES + 1)))
    for label, raw in bad_cases:
        try:
            validate_manifest_bytes(raw, f"self-test-{label}")
        except ValueError:
            continue
        raise AssertionError(f"Expected validation failure for {label}")

    print(f"OK announcement.json validator self-test passed ({len(bad_cases) + 2} cases)")


def main() -> int:
    parser = argparse.ArgumentParser(description="Validate Lindo remote announcement manifest.")
    parser.add_argument("manifest", nargs="?", help="Path to announcement.json")
    parser.add_argument("--self-test", action="store_true", help="Run validator unit self-test suite")
    args = parser.parse_args()

    if args.self_test:
        run_self_test()
        if not args.manifest:
            return 0

    manifest_path = Path(args.manifest) if args.manifest else (
        Path(__file__).resolve().parent.parent / "website" / "public" / "announcement.json"
    )
    if not manifest_path.is_file():
        print(f"ERROR: Manifest file not found: {manifest_path}", file=sys.stderr)
        return 1

    try:
        summary = validate_manifest_bytes(manifest_path.read_bytes(), str(manifest_path))
    except ValueError as exc:
        print(f"ERROR: {exc}", file=sys.stderr)
        return 1

    print(summary)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
