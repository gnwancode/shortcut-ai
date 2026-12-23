# ⚡ Shortcut AI

> An AI assistant that lives on your Windows desktop. Select text or look at your screen, press a hotkey, pick an action — the answer appears in a floating widget, no browser required.

![Rust](https://img.shields.io/badge/Rust-1.80%2B-orange)
![Tauri](https://img.shields.io/badge/Tauri-2.x-24C8DB)
![Platform](https://img.shields.io/badge/Platform-Windows-blue)
![License](https://img.shields.io/badge/License-GPL--3.0--or--later-green)
![Version](https://img.shields.io/badge/Version-1.0.4-amber)
![CI](https://github.com/gnwancode/shortcut-ai/actions/workflows/ci.yml/badge.svg)

Version 1.0.4 is a security and reliability audit release: Settings buttons
work again under the strict CSP, text redaction/privacy copy is accurate,
Android updates require a checksum, history gains pagination + previews, and
the Android theme matches the obsidian/amber palette. The foundation stays
**Rust + Tauri 2**, with no local HTTP server and no Python/Node at runtime.
Android ships separately in the
[Android v1.2.2 release](https://github.com/gnwancode/shortcut-ai/releases/tag/android-v1.2.2).

> **Download:** [Releases](https://github.com/gnwancode/shortcut-ai/releases) —
> NSIS/MSI installers and a portable exe. Windows builds are unsigned, so
> SmartScreen will warn on first run. See [SmartScreen notes](#install).

## Features

### 🖥 Context Capsule

- `Ctrl+Shift+S` reads the **active window** (not the whole desktop)
- UI Automation + local OCR + a screenshot only when an action needs pixels
- The panel shows **what it sees** before anything is sent
- Actions: Explain Screen, Summarize, Troubleshoot, Next Step, Draft Reply, Review UI (vision), Ask Screen, Translate Screen
- **Copy screen text** (already redacted, no model call)
- App denylist (password managers, banking), API key/email/card redaction, "nothing is sent until you choose"

### 📋 Clipboard actions

- Translate into 14 languages, explain, summarize, fix writing
- Explain/review code, describe images, OCR
- Free-form Ask AI + custom prompts with `{content}`, `{target_lang}`, `{user_prompt}`

### 🎨 UX

- Keyboard-first: `1–9`, `/`, `Esc`
- First-run provider onboarding + **Test connection**
- **Follow-up + Regenerate** in the result window
- Auto-paste back into the source app
- Local history with FTS5 search, Markdown export, re-run
- **History retention** 7/30/90 days or forever, plus clear previews
- Streaming answers with real cancellation, pin, tray, single instance

## Architecture

```
crates/core/       config, prompts, detection, history (SQLite+FTS5),
                   Credential Manager + DPAPI, six providers (HTTP + SSE/NDJSON)
crates/context/    screen context: foreground window, UI Automation,
                   GDI capture, Windows OCR, privacy/redaction
src-tauri/         Tauri shell: tray, two hotkeys, windows, clipboard,
                   native paste (SendInput), IPC commands
src/               vanilla HTML/CSS/JS — no bundler
android/           sideload Android app (Kotlin + Compose + ML Kit)
```

No TCP listener: the renderer calls Rust through Tauri IPC. No port, token file, CORS or `/docs`.

### Screen context chain

1. **UI Automation** — structured text/roles/values, ~40–130 ms, no OCR errors
2. **OCR** (`Windows.Media.Ocr`, local) — Electron, terminals, canvas, games
3. **Vision model** — the screenshot is attached only when the action needs it

Capture uses `BitBlt` (reliable for Chromium/GPU) with a `PrintWindow` fallback; the capsule excludes itself from captures (`WDA_EXCLUDEFROMCAPTURE`).

## Measured performance

| Metric | Python + Electron baseline | Rust + Tauri |
|---|---|---|
| App process (Rust) | 121.7 MB (Python backend alone) | **27.8–29 MB** |
| WebView2 runtime | Chromium in Electron (not measured) | **294–380 MB** (1–2 renderers) |
| Startup → tray ready | 5.4 s backend import | **0.51 s** warm · **0.72 s** first run |
| Hotkey → popup | 369–457 ms (PowerShell spawn) | **12–20 ms** |
| Runtime deps | 103 MB venv + 292 MB node_modules | **~8.0 MB binary** |
| Installer | — | **~3.10 MB** (NSIS) · **~4.13 MB** (MSI) |

### Context Capsule (release)

| App | Source | Context time |
|---|---|---|
| Notepad | UIA | **117–187 ms** |
| Chrome | page UIA (foreground) | **~270 ms** |
| Chrome | OCR fallback | **~383 ms** |
| VS Code | OCR (Electron) | **~457 ms** |
| Explorer | UIA | **~420 ms** |

Honest note: total RAM is still dominated by WebView2, the Chromium-based OS runtime Electron also uses. The rewrite wins on ~10× faster startup, ~65× smaller distribution, removing the 122 MB Python process, and 20–30× lower hotkey latency.

## Install

Download from [Releases](https://github.com/gnwancode/shortcut-ai/releases):

| File | Use |
|---|---|
| `Shortcut.AI_1.0.4_x64-setup.exe` | NSIS installer, per-user, no admin |
| `Shortcut.AI_1.0.4_x64_en-US.msi` | MSI installer for managed deployment |
| `shortcut-ai_1.0.4_x64-portable.zip` | Portable, extract and run |
| [Android v1.2.2](https://github.com/gnwancode/shortcut-ai/releases/tag/android-v1.2.2) | Sideload APK for Android 12+ |

Windows builds are **unsigned**. On first run SmartScreen may show
**"Windows protected your PC"**:

1. Click **More info**.
2. Click **Run anyway**.

Verify the SHA-256 checksum published with the release before running the
installer. The source is public, so you can also build it yourself.

## Run

Requirements: **Windows 10/11** (WebView2 preinstalled) and **Rust 1.80+** to build.

```bat
start.bat
```

Manual:

```bash
cargo run --release -p shortcut-ai
```

Default hotkeys: `Ctrl+Shift+Q` (clipboard) and `Ctrl+Shift+S` (screen). Global shortcuts are exclusive — change them in Settings if they conflict.

## Build the installer

```bash
npx --yes @tauri-apps/cli@2 build
```

Outputs `target/release/bundle/nsis/Shortcut AI_1.0.4_x64-setup.exe` and `.../msi/Shortcut AI_1.0.4_x64_en-US.msi`.

## Security

- No local HTTP server; UI ↔ core uses Tauri IPC.
- Strict CSP and a minimal capability set.
- AI output links are limited to `http`, `https`, `mailto` and opened by the OS shell.
- API keys live in the **Windows Credential Manager** (DPAPI), never in `config.json`.
- **Signed updates**: artifacts are verified against the minisign public key embedded in the app; build checksums are still published.
- **On-demand screen capture**: no background capture, no network until an action is chosen.
- **App denylist** + UIA password-field detection + API key/bearer/email/card redaction (Luhn) **in text**; screenshots included for vision actions are sent as-is.
- **Prompt injection**: screen content is wrapped in `<screen_context>` and marked as untrusted data; it cannot trigger tools automatically.
- **Screen thumbnails** are DPAPI-encrypted, kept at most **24 hours**, then deleted; never included in Markdown export.

## Data & migration

Everything stays in `~/.shortcut-ai` (v1.0 moves `~/.rightclick-ai` automatically; override with `SHORTCUT_AI_DATA`, the legacy `RIGHTCLICK_AI_DATA` is still read).
`config.json` keeps the old shape plus the new screen fields; `custom_prompts.json` gains eight screen actions; `history.db` adds `source/app/title/url` and a `screen_thumbs` table. Existing API keys move from the old `rightclick-ai` Credential Manager targets to `shortcut-ai` once, with a one-time Fernet migration for the Python store.

If the old folder cannot be moved, v1.0 copies the files and leaves the old
folder as a backup. The legacy `RIGHTCLICK_AI_LOG` variable is still read.

## Development

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

**76 tests** cover detection, prompts, config/history migration, FTS (including offset pagination), wildcard escaping, a real Python Fernet token, UTF-16 Credential Manager, DPAPI, 24-hour thumbnails, history retention, all provider stream parsers (with a line-length cap), Anthropic/Gemini system messages, explicit credential clearing, v1.0 folder/credential migration, prompt-copy migration, and the camelCase/snake_case IPC contracts.

Context probe:

```bash
cargo run -p shortcut-context --example probe -- --title Notepad
```

Technical details and limitations: [docs/SCREEN_CONTEXT.md](docs/SCREEN_CONTEXT.md).

## Android (v1.2.2, sideload)

Floating bubble + MediaProjection + ML Kit OCR, no Accessibility Service. Code,
limits and build steps are in [android/README.md](android/README.md). The signed
APK is published through the
[Android v1.2.2 release](https://github.com/gnwancode/shortcut-ai/releases/tag/android-v1.2.2).

| Action panel | Vision / panel |
|---|---|
| ![Android panel](docs/screenshots/android-home.png) | ![Android vision](docs/screenshots/android-panel.png) |

## License

Shortcut AI source code is licensed under the **GNU General Public License
v3.0 or later** (`GPL-3.0-or-later`). See [LICENSE](LICENSE).

The "Shortcut AI" name, logo, icon and wordmark are brand assets and are **not**
licensed as trademarks by the GPL. Rebuilds may be distributed as long as the
source is available and the license is preserved.

Third-party dependency licenses: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
