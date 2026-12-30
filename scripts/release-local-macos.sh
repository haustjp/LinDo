#!/usr/bin/env bash
# Fast local-hybrid release publisher for Lindo (zero macOS queue, zero 250MB residential re-upload):
#   1. Builds macOS arm64 + x64 (.dmg & .zip, ~48 MB) locally on Apple Silicon Mac (~4 min)
#      using the exact same build/codesign/ditto/DMG pipeline as .github/workflows/release.yml.
#   2. Waits for release.yml to finish building Windows x64/arm64 + Linux x64/arm64 + Android APK
#      and staging them into the Draft Release inside GitHub's datacenter (~3s upload, zero queue).
#   3. Fast path (default): downloads ONLY the 1 KB `cloud-assets-meta.json` from the Draft Release,
#      generates 100%-identical latest.json / update-manifest.json / SHA256SUMS.txt / release-notes.md,
#      uploads ONLY the 4 macOS packages (~48 MB) + 3 tiny manifest files (~10 KB), removes
#      cloud-assets-meta.json, flips --draft=false atomically, and refreshes website.yml.
#   4. Fallback path (--run-id on older workflows without stage-cloud-draft): downloads the 5 cloud
#      artifacts and uploads the full 18-asset Release.
#
# Usage:
#   ./scripts/release-local-macos.sh v1.2.0-beta.7
#   ./scripts/release-local-macos.sh v1.2.0-beta.7 --run-id 52300336660
#   ./scripts/release-local-macos.sh v1.2.0-beta.7 --skip-macos-build --dry-run

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
REPO="${LINDO_GITHUB_REPO:-lucaslus/LinDo}"

TAG=""
RUN_ID=""
SKIP_MACOS_BUILD=0
DRY_RUN=0
CUSTOM_NOTES_FILE=""

usage() {
  cat <<'EOF'
Usage: ./scripts/release-local-macos.sh <vX.Y.Z[-beta.N]> [options]

Options:
  --run-id <id>          Explicit GitHub Actions release.yml run ID
  --skip-macos-build     Reuse existing macOS .dmg/.zip already in staging dir
  --notes-file <path>    Custom raw bullet release notes file (lines starting with "- ")
  --dry-run              Build and generate manifests/SHA256SUMS without modifying GitHub Release
  -h, --help             Show this help
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --run-id)
      RUN_ID="${2:?--run-id requires a value}"
      shift 2
      ;;
    --skip-macos-build)
      SKIP_MACOS_BUILD=1
      shift
      ;;
    --notes-file)
      CUSTOM_NOTES_FILE="${2:?--notes-file requires a path}"
      shift 2
      ;;
    --dry-run)
      DRY_RUN=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    -*)
      echo "ERROR: Unknown option: $1" >&2
      usage >&2
      exit 2
      ;;
    *)
      if [[ -z "$TAG" ]]; then
        TAG="$1"
      else
        echo "ERROR: Unexpected extra argument: $1" >&2
        exit 2
      fi
      shift
      ;;
  esac
done

if [[ -z "$TAG" || "$TAG" != v* ]]; then
  echo "ERROR: Release tag starting with 'v' is required (e.g. v1.2.0-beta.7)." >&2
  usage >&2
  exit 2
fi

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "ERROR: scripts/release-local-macos.sh must run on macOS." >&2
  exit 1
fi

export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$(ls -d "$HOME"/.nvm/versions/node/*/bin 2>/dev/null | sort -V | tail -n1):$PATH"

for cmd in gh node pnpm rustup uv python3 shasum codesign ditto; do
  if ! command -v "$cmd" >/dev/null 2>&1; then
    echo "ERROR: Required tool not found in PATH: $cmd" >&2
    exit 1
  fi
done

cd "$ROOT_DIR"

PKG_VER="$(node -p "require('./desktop-tauri/package.json').version")"
TAG_VER="${TAG#v}"
if [[ "$PKG_VER" != "$TAG_VER" ]]; then
  echo "ERROR: desktop-tauri/package.json version ($PKG_VER) does not match tag $TAG ($TAG_VER)." >&2
  exit 1
fi

if ! git rev-parse -q --verify "refs/tags/${TAG}" >/dev/null 2>&1; then
  echo "ERROR: Local git tag ${TAG} not found. Create and push the tag first." >&2
  exit 1
fi

STAGE_ROOT="/tmp/lindo-local-release-${TAG}"
MACOS_DIR="${STAGE_ROOT}/macos"
UPLOAD_DIR="${STAGE_ROOT}/upload"
META_FILE="${STAGE_ROOT}/cloud-assets-meta.json"
mkdir -p "$MACOS_DIR" "$UPLOAD_DIR"

# 1. Build macOS arm64 + x64 locally (exact parity with .github/workflows/release.yml)
if [[ "$SKIP_MACOS_BUILD" -eq 0 ]]; then
  for target in aarch64-apple-darwin x86_64-apple-darwin; do
    if ! rustup target list --installed | grep -Fxq "$target"; then
      echo "Installing missing Rust target: $target"
      rustup target add "$target"
    fi
  done

  echo "==> [1/4] Building macOS arm64 + x64 locally for Lindo ${PKG_VER}..."
  (
    cd "${ROOT_DIR}/desktop-tauri"
    pnpm build
    for pair in "arm64:aarch64-apple-darwin" "x64:x86_64-apple-darwin"; do
      ARCH="${pair%%:*}"
      TARGET="${pair#*:}"
      echo "--- Building Lindo.app (${ARCH} / ${TARGET}) ---"
      pnpm tauri build --target "$TARGET" --bundles app --config '{"build":{"beforeBuildCommand":null}}' -- --locked
      APP_PATH="src-tauri/target/${TARGET}/release/bundle/macos/Lindo.app"
      codesign --force --deep --sign - "$APP_PATH"

      ZIP_OUT="${MACOS_DIR}/Lindo-${PKG_VER}-macos-${ARCH}.zip"
      DMG_OUT="${MACOS_DIR}/Lindo-${PKG_VER}-macos-${ARCH}.dmg"
      rm -f "$ZIP_OUT" "$DMG_OUT"
      ditto -c -k --sequesterRsrc --keepParent "$APP_PATH" "$ZIP_OUT"
      uv run --with dmgbuild,pillow python3 ../scripts/build_macos_dmg.py \
        --app "$APP_PATH" \
        --icon src-tauri/icons/icon.icns \
        --out "$DMG_OUT"
    done
  )
else
  echo "==> [1/4] Skipping macOS build (--skip-macos-build), reusing ${MACOS_DIR}"
fi

for f in \
  "Lindo-${PKG_VER}-macos-arm64.dmg" \
  "Lindo-${PKG_VER}-macos-arm64.zip" \
  "Lindo-${PKG_VER}-macos-x64.dmg" \
  "Lindo-${PKG_VER}-macos-x64.zip"; do
  if [[ ! -s "${MACOS_DIR}/${f}" ]]; then
    echo "ERROR: Missing built macOS artifact: ${MACOS_DIR}/${f}" >&2
    exit 1
  fi
done

# 2. Wait for cloud release.yml (Win/Linux/Android + stage-cloud-draft)
if [[ -z "$RUN_ID" ]]; then
  echo "==> [2/4] Finding GitHub Actions release.yml run for ${TAG}..."
  TAG_SHA="$(git rev-list -n 1 "refs/tags/${TAG}")"
  for attempt in 1 2 3 4 5 6; do
    RUN_ID="$(gh run list --repo "$REPO" --workflow release.yml --branch "$TAG" --limit 5 --json databaseId --jq '.[0].databaseId // empty')"
    if [[ -z "$RUN_ID" ]]; then
      RUN_ID="$(gh run list --repo "$REPO" --workflow release.yml --commit "$TAG_SHA" --limit 5 --json databaseId --jq '.[0].databaseId // empty')"
    fi
    if [[ -n "$RUN_ID" ]]; then
      break
    fi
    if [[ "$attempt" -lt 6 ]]; then
      echo "Waiting for GitHub Actions to register release.yml run for ${TAG} (attempt ${attempt}/6)..."
      sleep 5
    fi
  done
  if [[ -z "$RUN_ID" ]]; then
    echo "ERROR: Could not find a release.yml run for ${TAG} (${TAG_SHA:0:8}). Pass --run-id <id> explicitly." >&2
    exit 1
  fi
fi

echo "==> [2/4] Checking cloud release.yml run #${RUN_ID}..."
RUN_STATUS="$(gh run view "$RUN_ID" --repo "$REPO" --json status --jq '.status')"
if [[ "$RUN_STATUS" != "completed" ]]; then
  echo "Waiting for Windows/Linux/Android cloud jobs in run #${RUN_ID} to finish..."
  gh run watch "$RUN_ID" --repo "$REPO" --interval 15 || true
fi

JOBS_JSON="$(gh run view "$RUN_ID" --repo "$REPO" --json jobs)"
python3 - "$JOBS_JSON" "$RUN_ID" <<'PY'
import json, sys
data = json.loads(sys.argv[1])
run_id = sys.argv[2]
jobs = {j.get("name", ""): (j.get("conclusion") or "missing") for j in data.get("jobs", [])}
required = [
    "Windows Tauri (x64 NSIS + MSI)",
    "Windows Tauri (arm64 NSIS + MSI)",
    "Linux Tauri (x64 AppImage + DEB + RPM)",
    "Linux Tauri (arm64 AppImage + DEB + RPM)",
    "Android APK (Release)",
]
for name in required:
    conc = jobs.get(name, "missing")
    if conc != "success":
        print(f"ERROR: Required cloud build job '{name}' in run #{run_id} is '{conc}' (expected 'success').", file=sys.stderr)
        sys.exit(1)
reg_conc = jobs.get("regression / Regression gate summary", "skipped")
if reg_conc not in ("success", "skipped"):
    print(f"ERROR: Cloud regression gate in run #{run_id} concluded '{reg_conc}'.", file=sys.stderr)
    sys.exit(1)
print(f"Verified all 5 cloud build jobs + regression ({reg_conc}) in run #{run_id}.")
PY

rm -rf "$UPLOAD_DIR" "$META_FILE" && mkdir -p "$UPLOAD_DIR"
cp -f "${MACOS_DIR}"/* "$UPLOAD_DIR/"

FAST_DRAFT_MODE=0
if gh release download "$TAG" --repo "$REPO" -p "cloud-assets-meta.json" -O "$META_FILE" >/dev/null 2>&1 && [[ -s "$META_FILE" ]]; then
  FAST_DRAFT_MODE=1
  echo "Fast draft mode active: downloaded 1 KB cloud-assets-meta.json (skipping 250 MB binary download & re-upload!)."
else
  echo "Fallback mode: downloading 5 cloud artifact bundles from run #${RUN_ID}..."
  for art in release-windows-x64 release-windows-arm64 release-linux-x64 release-linux-arm64 release-android-apk; do
    gh run download "$RUN_ID" --repo "$REPO" -n "$art" -D "$UPLOAD_DIR"
  done
fi

# 3. Render Release Notes, latest.json, update-manifest.json & SHA256SUMS.txt
echo "==> [3/4] Generating release notes, manifests & SHA256SUMS.txt..."
IS_PRERELEASE="false"
if [[ "$TAG" == *-* ]]; then
  IS_PRERELEASE="true"
fi

if [[ "$IS_PRERELEASE" == "true" ]]; then
  PREV_TAG="$(git tag --list 'v*' --sort=-version:refname | grep -Fxv "$TAG" | head -n1 || true)"
else
  PREV_TAG="$(git tag --list 'v*' --sort=-version:refname | grep -Fxv "$TAG" | grep -v -- '-' | head -n1 || true)"
fi

RAW_NOTES_FILE="${STAGE_ROOT}/raw-notes.md"
NOTES_FILE="${STAGE_ROOT}/release-notes.md"
if [[ -n "$CUSTOM_NOTES_FILE" ]]; then
  cp -f "$CUSTOM_NOTES_FILE" "$RAW_NOTES_FILE"
else
  git for-each-ref --format='%(contents:body)' "refs/tags/${TAG}" | grep '^- ' > "$RAW_NOTES_FILE" || true
  if [[ ! -s "$RAW_NOTES_FILE" ]]; then
    if [[ -n "$PREV_TAG" ]] && git rev-parse "$PREV_TAG" >/dev/null 2>&1; then
      git log "${PREV_TAG}..refs/tags/${TAG}" --no-merges --pretty=format:"- %s" \
        | grep -Ev '^- (chore\(release\)|docs\(readme\)):' \
        | head -n 8 > "$RAW_NOTES_FILE" || true
    else
      git log -n 6 --no-merges --pretty=format:"- %s" \
        | grep -Ev '^- (chore\(release\)|docs\(readme\)):' > "$RAW_NOTES_FILE" || true
    fi
  fi
  if [[ ! -s "$RAW_NOTES_FILE" ]]; then
    echo "- 常规体验优化与问题修复" > "$RAW_NOTES_FILE"
  fi
fi

EXTRA_META_ARGS=()
if [[ "$FAST_DRAFT_MODE" -eq 1 ]]; then
  EXTRA_META_ARGS=(--extra-assets-meta "$META_FILE")
fi

python3 scripts/render_download_matrix.py \
  --mode release \
  --repo "$REPO" \
  --tag "$TAG" \
  --prev-tag "$PREV_TAG" \
  --assets-dir "$UPLOAD_DIR" \
  "${EXTRA_META_ARGS[@]}" \
  --raw-notes-file "$RAW_NOTES_FILE" \
  --notes-out "$NOTES_FILE" \
  --manifest-out "${UPLOAD_DIR}/latest.json" \
  --update-manifest-out "${UPLOAD_DIR}/update-manifest.json" \
  --sha256sums-out "${UPLOAD_DIR}/SHA256SUMS.txt"

UPLOAD_COUNT="$(ls -1 "$UPLOAD_DIR" | wc -l | tr -d ' ')"
echo "Prepared ${UPLOAD_COUNT} local files to upload from ${UPLOAD_DIR}:"
ls -lh "$UPLOAD_DIR"

if [[ "$DRY_RUN" -eq 1 ]]; then
  echo "DRY RUN complete. No GitHub Release was created or modified."
  exit 0
fi

# 4. Upload local files (~48 MB in fast draft mode), clean temp meta, and publish atomically
echo "==> [4/4] Uploading & publishing GitHub Release ${TAG}..."
PRE_CREATE_FLAG=()
PRE_EDIT_FLAG=()
if [[ "$IS_PRERELEASE" == "true" ]]; then
  PRE_CREATE_FLAG=(--prerelease)
  PRE_EDIT_FLAG=(--prerelease=true)
fi

if ! gh release view "$TAG" --repo "$REPO" >/dev/null 2>&1; then
  gh release create "$TAG" \
    --verify-tag \
    --repo "$REPO" \
    --title "Lindo ${TAG}" \
    --notes-file "$NOTES_FILE" \
    "${PRE_CREATE_FLAG[@]}"
fi

# Upload local artifacts in parallel (up to 4 concurrent uploads) to cut upload wall time ~3x.
upload_assets_parallel() {
  local max_jobs=4
  local pids=()
  local files=()
  local failed_files=()
  local f pid idx

  for f in "${UPLOAD_DIR}"/*; do
    [[ -f "$f" ]] || continue
    gh release upload "$TAG" "$f" --repo "$REPO" --clobber &
    pids+=("$!")
    files+=("$f")
    if (( ${#pids[@]} >= max_jobs )); then
      for idx in "${!pids[@]}"; do
        if ! wait "${pids[$idx]}"; then
          failed_files+=("${files[$idx]}")
        fi
      done
      pids=()
      files=()
    fi
  done
  for idx in "${!pids[@]}"; do
    if ! wait "${pids[$idx]}"; then
      failed_files+=("${files[$idx]}")
    fi
  done

  if (( ${#failed_files[@]} > 0 )); then
    echo "Retrying ${#failed_files[@]} asset(s) sequentially after parallel upload hiccup..." >&2
    gh release upload "$TAG" "${failed_files[@]}" --repo "$REPO" --clobber
  fi
}

upload_assets_parallel

if [[ "$FAST_DRAFT_MODE" -eq 1 ]]; then
  gh release delete-asset "$TAG" "cloud-assets-meta.json" --repo "$REPO" --yes >/dev/null 2>&1 || true
fi

gh release edit "$TAG" \
  --repo "$REPO" \
  --title "Lindo ${TAG}" \
  --notes-file "$NOTES_FILE" \
  --draft=false \
  "${PRE_EDIT_FLAG[@]}"

gh workflow run website.yml --repo "$REPO" --ref main || true

echo "==> Published!"
gh release view "$TAG" --repo "$REPO" --json url,tagName,isPrerelease,isDraft,assets --jq '{url, tagName, isPrerelease, isDraft, assetCount: (.assets | length)}'
