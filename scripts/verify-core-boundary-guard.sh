#!/usr/bin/env bash
# Tier-0 Core Protection Gate — guards canonical Auth / Session / Verify / Routing / ECH boundaries.
# Whenever ANY Tier-0 Core file (or any Core BDD test / guard script itself) is touched in git diff,
# this script prints a loud [CORE-GUARD] audit list and MANDATES running all 5 Core Golden Invariant
# BDD suites plus `bridge::tests` orchestration regressions so routine UI/feature edits can never
# silently regress login persistence, Cloudflare verification, or ECH routing.
#
# Usage:
#   scripts/verify-core-boundary-guard.sh                  # Check staged + unstaged + untracked vs HEAD
#   scripts/verify-core-boundary-guard.sh --base <git-ref> # Also include commits in <git-ref>...HEAD
#   scripts/verify-core-boundary-guard.sh --always-run     # Force-run all Core BDD + bridge::tests suites
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BASE_REF=""
ALWAYS_RUN=false
CHECK_ONLY=false

while [[ $# -gt 0 ]]; do
  case "$1" in
    --base)
      if [[ $# -lt 2 || -z "$2" || "$2" == --* ]]; then
        echo "--base requires a non-empty git ref" >&2
        exit 2
      fi
      BASE_REF="$2"
      shift 2
      ;;
    --always-run)
      ALWAYS_RUN=true
      shift
      ;;
    --check-only)
      CHECK_ONLY=true
      shift
      ;;
    -h|--help)
      sed -n '2,12p' "$0"
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 2
      ;;
  esac
done

# Toolchain auto-discovery (works in non-interactive shells, including cold boring2 builds needing cmake)
if [[ -d "$HOME/.cargo/bin" ]]; then
  export PATH="$HOME/.cargo/bin:$PATH"
fi
if ! command -v cmake >/dev/null 2>&1; then
  for sdk_dir in "${ANDROID_HOME:-}" "${ANDROID_SDK_ROOT:-}" "$HOME/Library/Android/sdk" "$HOME/Android/Sdk"; do
    if [[ -n "$sdk_dir" && -d "$sdk_dir/cmake" ]]; then
      LATEST_CMAKE_BIN="$(ls -1d "$sdk_dir/cmake"/*/bin 2>/dev/null | sort -V | tail -n1 || true)"
      if [[ -n "$LATEST_CMAKE_BIN" ]]; then
        export PATH="$LATEST_CMAKE_BIN:$PATH"
        break
      fi
    fi
  done
fi

# 1. Verify all canonical Core BDD suites are intact (cannot be silently deleted/emptied)
for bdd_name in auth_bdd verify_bdd routing_bdd screentrack_bdd message_bus_bdd compliance_wire_bdd core_auth_verify_protection_bdd; do
  bdd_file="$ROOT_DIR/crates/lindo-core/tests/${bdd_name}.rs"
  if [[ ! -s "$bdd_file" ]]; then
    echo "[CORE-GUARD] FATAL: $bdd_file is missing or empty!" >&2
    exit 1
  fi
done

# 2. Validate BASE_REF fail-closed if provided
if [[ -n "$BASE_REF" ]]; then
  if ! git -C "$ROOT_DIR" rev-parse --verify "${BASE_REF}^{commit}" >/dev/null 2>&1; then
    echo "[CORE-GUARD] FATAL: invalid --base git ref '$BASE_REF' (cannot resolve commit)." >&2
    exit 1
  fi
fi

# 3. Collect changed files against BASE_REF...HEAD (if provided) plus working tree + staged + untracked
#    Fail-closed on any git error; disable rename hiding (--no-renames) & path quoting (core.quotepath=false).
TOUCHED_TIER0="$(python3 - "$ROOT_DIR" "$BASE_REF" <<'PYGUARD'
import subprocess, sys

root, base_ref = sys.argv[1], sys.argv[2]

TIER0_EXACT = {
    # Guard scripts & canonical Core Golden Invariant BDD suites
    "scripts/verify-core-boundary-guard.sh",
    "scripts/verify_compliance_and_wire.py",
    "crates/lindo-core/tests/auth_bdd.rs",
    "crates/lindo-core/tests/verify_bdd.rs",
    "crates/lindo-core/tests/routing_bdd.rs",
    "crates/lindo-core/tests/screentrack_bdd.rs",
    "crates/lindo-core/tests/message_bus_bdd.rs",
    "crates/lindo-core/tests/compliance_wire_bdd.rs",
    "crates/lindo-core/tests/core_auth_verify_protection_bdd.rs",
    # Rust Core domains, bridges, probe scripts & ECH routing
    "crates/lindo-core/src/domains/session_auth.rs",
    "crates/lindo-core/src/domains/verify_routing.rs",
    "crates/lindo-core/src/domains/screentrack.rs",
    "crates/lindo-core/src/bridge/mod.rs",
    "crates/lindo-core/src/bridge/session.rs",
    "crates/lindo-core/src/bridge/cookie_jar.rs",
    "crates/lindo-core/src/bridge/verify_window.rs",
    "crates/lindo-core/src/bridge/site_transport.rs",
    "crates/lindo-core/src/bridge/route_recycle.rs",
    "crates/lindo-core/src/bridge/js_transport.rs",
    "crates/lindo-core/src/bridge/message_bus.rs",
    "crates/lindo-core/src/confirm-session-expiry.js",
    "crates/lindo-core/assets/visible-forum-page.js",
    "crates/lindo-core/assets/visible-login-session.js",
    "crates/lindo-core/src/net/verify_coordinator.rs",
    "crates/lindo-core/src/net/challenge_classify.rs",
    "crates/lindo-core/src/net/ech_routing.rs",
    "crates/lindo-core/src/net/command_dispatch.rs",
    "crates/lindo-core/src/net/message_bus_policy.rs",
    "crates/lindo-core/src/ech_desktop.rs",
    # Desktop (macOS/Windows/Linux) WebView & VPN bypass adapters
    "desktop-tauri/src/hooks/useTauriEventBridge.ts",
    "desktop-tauri/src-tauri/src/win_webview_bridge.rs",
    "desktop-tauri/src-tauri/src/linux_webview_bridge.rs",
    "desktop-tauri/src-tauri/src/vpn_bypass.rs",
    # Android session, WebView host, login modal, ECH & CF hygiene adapters
    "composeApp/src/androidMain/kotlin/do_/linux/lindo/SessionPersistenceWriter.kt",
    "composeApp/src/androidMain/kotlin/do_/linux/lindo/AndroidLindoWebViewHost.kt",
    "composeApp/src/androidMain/kotlin/do_/linux/lindo/webview/ApiWebViewHostController.kt",
    "composeApp/src/androidMain/kotlin/do_/linux/lindo/login/LoginModalController.kt",
    "composeApp/src/androidMain/kotlin/do_/linux/lindo/NetworkRecoveryMonitor.kt",
    "composeApp/src/androidMain/kotlin/do_/linux/lindo/ech/EchGatewayManager.kt",
    "composeApp/src/commonMain/kotlin/do_/linux/lindo/core/network/EchRoutingPolicy.kt",
    "composeApp/src/commonMain/kotlin/do_/linux/lindo/core/network/CfClearanceAuthority.kt",
    # HarmonyOS real auth/cookie/WebView/ECH boundaries (not UI preference facade SessionStore.ets)
    "harmony-app/entry/src/main/ets/core/network/HarmonyLindoWebViewHost.ets",
    "harmony-app/entry/src/main/ets/core/network/ArkWebApiBridge.ets",
    "harmony-app/entry/src/main/ets/core/network/bridge/CookieJarGateway.ets",
    "harmony-app/entry/src/main/ets/core/network/EchGatewayBridge.ets",
    "harmony-app/entry/src/main/ets/core/storage/AccountVault.ets",
    "harmony-app/entry/src/main/ets/core/storage/PreferenceBackend.ets",
}

TIER0_PREFIXES = (
    "crates/lindo-core/src/net_policy/",
    "crates/lindo-core/native/ios/",
    "native-ech/src/",
    "composeApp/src/commonMain/kotlin/do_/linux/lindo/core/session/",
    "composeApp/src/commonMain/kotlin/do_/linux/lindo/core/cf/",
    "desktop-tauri/src-tauri/native/macos/",
)

def git_lines(args):
    cmd = ["git", "-C", root, "-c", "core.quotepath=false", *args]
    p = subprocess.run(cmd, capture_output=True, text=True)
    if p.returncode != 0:
        sys.stderr.write(f"[CORE-GUARD] FATAL: git command failed ({p.returncode}): {' '.join(cmd)}\n{p.stderr}\n")
        sys.exit(1)
    return [line.strip() for line in p.stdout.splitlines() if line.strip()]

changed = set()
if base_ref:
    changed.update(git_lines(["diff", "--no-renames", "--name-only", f"{base_ref}...HEAD"]))
changed.update(git_lines(["diff", "--no-renames", "--name-only"]))
changed.update(git_lines(["diff", "--no-renames", "--name-only", "--cached"]))
changed.update(git_lines(["ls-files", "--others", "--exclude-standard"]))

touched = sorted(
    f for f in changed
    if f in TIER0_EXACT or any(f.startswith(prefix) for prefix in TIER0_PREFIXES)
)
for item in touched:
    print(item)
PYGUARD
)"

if [[ -z "$TOUCHED_TIER0" && "$ALWAYS_RUN" != "true" ]]; then
  echo "[CORE-GUARD] Clean: 0 Tier-0 Auth/Verify/Session/ECH core files modified."
  exit 0
fi

if [[ -n "$TOUCHED_TIER0" ]]; then
  echo "[CORE-GUARD] WARNING: Tier-0 Protected Core files modified — enforcing mandatory Core BDD + bridge::tests suites:"
  while IFS= read -r path; do
    [[ -n "$path" ]] && echo "  - $path"
  done <<< "$TOUCHED_TIER0"
  echo "[CORE-GUARD] Reminder: routine UI/feature tasks MUST NOT touch Tier-0 Core files."
else
  echo "[CORE-GUARD] Running full Core Golden Invariant BDD + bridge::tests suites (--always-run)."
fi

if [[ "$CHECK_ONLY" == "true" ]]; then
  echo "[CORE-GUARD] Audit complete (--check-only: full crates/lindo-core --lib --tests superset runs in Desktop Rust gate)."
  exit 0
fi

cargo test \
  --manifest-path "$ROOT_DIR/crates/lindo-core/Cargo.toml" \
  --locked \
  --test auth_bdd \
  --test verify_bdd \
  --test routing_bdd \
  --test screentrack_bdd \
  --test message_bus_bdd \
  --test compliance_wire_bdd \
  --test core_auth_verify_protection_bdd

cargo test \
  --manifest-path "$ROOT_DIR/crates/lindo-core/Cargo.toml" \
  --locked \
  --lib bridge::tests
