<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="website/public/brand/emblem-amber-192.png">
    <source media="(prefers-color-scheme: light)" srcset="website/public/brand/emblem-ceramic-192.png">
    <img src="website/public/brand/emblem-ceramic-192.png" width="84" height="84" alt="LinDo Emblem" />
  </picture>
</p>

<h1 align="center">LinDo</h1>

<p align="center">
  <strong>Open-source cross-platform client for LINUX DO</strong><br />
  Unified Rust core · Built-in ECH direct access · Real-time MessageBus notifications · Android / macOS / Windows / Linux / HarmonyOS NEXT
</p>

<p align="center">
  <a href="https://github.com/lucaslus/LinDo/releases/latest"><img src="https://img.shields.io/github/v/release/lucaslus/LinDo?label=Latest&color=e07b08" alt="Latest Release" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-GPL--3.0-2563eb.svg" alt="GPL-3.0" /></a>
  <a href="https://lucaslus.github.io/LinDo/"><img src="https://img.shields.io/badge/Website-%26%20Docs-151922" alt="Website & Docs" /></a>
</p>

<p align="center">
  <a href="README.md">简体中文</a> · <strong>English</strong>
</p>

<p align="center">
  <a href="https://lucaslus.github.io/LinDo/">Website</a> ·
  <a href="#downloads">Downloads</a> ·
  <a href="https://lucaslus.github.io/LinDo/docs/features/">Features</a> ·
  <a href="https://lucaslus.github.io/LinDo/docs/verification/">Verification Guide</a> ·
  <a href="https://linux.do/t/topic/3374964">HarmonyOS AppTest</a> ·
  <a href="https://linux.do/">LINUX DO Community</a>
</p>

<br />

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="website/public/shots/v1.1.62/desktop-dark.webp">
    <source media="(prefers-color-scheme: light)" srcset="website/public/shots/v1.1.62/desktop-light.webp">
    <img src="website/public/shots/v1.1.62/desktop-light.webp" width="90%" alt="LinDo desktop split-pane view showing topic list and thread reader">
  </picture>
</p>

<p align="center">
  <sub>Desktop split-pane workbench (adapts to GitHub light & dark themes)</sub>
</p>

<details>
  <summary><strong>More form factors (Phone · Foldable · Tablet)</strong></summary>

  <br />

  <p align="center">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="website/public/shots/v1.1.62/phone-dark.webp">
      <source media="(prefers-color-scheme: light)" srcset="website/public/shots/v1.1.62/phone-light.webp">
      <img src="website/public/shots/v1.1.62/phone-light.webp" width="310" alt="Android phone portrait reader">
    </picture>
  </p>
  <p align="center"><sub>Phone portrait reader with floating floor controls</sub></p>

  <br />

  <p align="center">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="website/public/shots/v1.1.62/fold-dark.webp">
      <source media="(prefers-color-scheme: light)" srcset="website/public/shots/v1.1.62/fold-light.webp">
      <img src="website/public/shots/v1.1.62/fold-light.webp" width="58%" alt="Foldable inner display split-pane view">
    </picture>
  </p>
  <p align="center"><sub>Foldable inner display with resizable split pane</sub></p>

  <br />

  <p align="center">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="website/public/shots/v1.1.62/tablet-dark.webp">
      <source media="(prefers-color-scheme: light)" srcset="website/public/shots/v1.1.62/tablet-light.webp">
      <img src="website/public/shots/v1.1.62/tablet-light.webp" width="84%" alt="Android tablet landscape split view">
    </picture>
  </p>
  <p align="center"><sub>Tablet landscape side-by-side layout</sub></p>
</details>

---

## Downloads

> [Website Download Hub](https://lucaslus.github.io/LinDo/#download) · [GitHub Releases](https://github.com/lucaslus/LinDo/releases/latest) · [SHA256SUMS.txt](https://github.com/lucaslus/LinDo/releases/latest/download/SHA256SUMS.txt)

| Platform | Formats & Architectures | Status |
| :--- | :--- | :--- |
| **Android** | APK · `arm64-v8a` (Android 7.0+) | Stable · [Latest Release](https://github.com/lucaslus/LinDo/releases/latest) |
| **macOS** | Apple Silicon DMG · Intel DMG (macOS 11+) | Stable · [Latest Release](https://github.com/lucaslus/LinDo/releases/latest) |
| **Windows** | Installer `-setup.exe` · Portable `-portable.zip` · MSI (x64 / arm64, Win 10/11) | Stable · [Latest Release](https://github.com/lucaslus/LinDo/releases/latest) |
| **Linux** | AppImage · DEB · RPM (`x86_64` / `arm64`) | Stable · [Latest Release](https://github.com/lucaslus/LinDo/releases/latest) |
| **HarmonyOS NEXT** | Native client (Phone / Foldable / Tablet / PC) | **AppTest invites rolling out** · [Sign-up Thread](https://linux.do/t/topic/3374964) |

> [!IMPORTANT]
> **macOS first-launch warning ("Apple could not verify Lindo")**: GitHub Actions builds are not notarized with a paid Apple Developer account yet. Click **Done** (do not move to Trash), then open **System Settings → Privacy & Security → Open Anyway**, or run `xattr -cr /Applications/Lindo.app`. Only required on first install.

Arch Linux / Omarchy users can build locally via [`packaging/arch/PKGBUILD`](packaging/arch/PKGBUILD).

---

## Highlights

- **Unified Rust Core & Built-in ECH**: Single-track `crates/lindo-core` networking, session, and verification engine with built-in DoH/ECH. Switch to **Force Direct** to bypass shared proxy/TUN IPs when Cloudflare challenges loop.
- **Real-Time Background Notifications**: MessageBus long-polling delivers notifications, private messages, and direct chats in the background with native OS alerts and automatic challenge circuit-breaking (zero 429 polling bursts).
- **Focused Reading & Research Tools**: Resume reading position, TopicMap overview, floating floor capsule, local-only Pinned Topics drawer, direct topic URL navigation in search, and Markdown / PDF export.
- **Adaptive Split-Pane Across Form Factors**: Single-column on folded phones, resizable split-pane on unfolded foldables and tablets, plus multi-tab browsing and collapsible sidebars on desktop.
- **Chat Profiles, Attachments & Cross-Device Login**: Tap chat avatars for shared user cards and clean `@username` copy, drag/paste images and files with retryable recovery, and sign in across devices via one-time QR codes or passphrases.
- **New Dual-Tone Brand Emblem & Office Disguises**: Default adaptive ceramic/amber emblem across every platform, plus theme emblems and **4 discreet office-style disguise icons**.
- **Privacy First & Zero Telemetry**: Credentials and reading progress remain on your device. No relay backend, no analytics SDKs, and verifiable GitHub Actions builds with `SHA256SUMS.txt`.

---

## Repository Layout

| Directory | Responsibility |
| :--- | :--- |
| [`crates/lindo-core/`](crates/lindo-core) | Unified Rust core (network policy, CF verify, session auth, MessageBus, screentrack, FFI bridges) |
| [`native-ech/`](native-ech) | Built-in DoH / ECH local proxy gateway & TLS stack |
| [`desktop-tauri/`](desktop-tauri) | macOS, Windows, and Linux desktop client (Tauri 2 + Rust + React) |
| [`composeApp/`](composeApp) | Android client & shared Compose UI tests (Kotlin Multiplatform + Compose) |
| [`harmony-app/`](harmony-app) | Native HarmonyOS NEXT client (ArkTS / ArkUI + Rust N-API) |
| [`lindo-ui/`](lindo-ui) | Cross-platform design system SSOT (tokens, icons, 4-platform component specs) |
| [`website/`](website) | Official website & docs (Next.js + Nextra) |

## Building Locally

Requires Node.js 22+, pnpm 10+, Rust stable (for desktop/core), and JDK 21 + Android SDK (for Android).

```sh
# Desktop (Tauri 2)
cd desktop-tauri && pnpm install --frozen-lockfile && pnpm tauri dev

# Android
./gradlew :composeApp:assembleDebug

# Fast verification gate
scripts/fast-verify.sh --desktop-ts-only
```

## Contributing & License

Bug reports, ideas, and pull requests are welcome! Export sanitized diagnostic logs from **Profile → Network & System → Diagnostics** when filing a [bug report](https://github.com/lucaslus/LinDo/issues/new?template=bug_report.yml).

Licensed under [GNU General Public License v3.0 (GPL-3.0)](LICENSE). Community trademarks and screenshot content belong to their respective owners.
