# ⚡ Shortcut AI

> An AI assistant that lives on your Windows desktop. Select text or look at your screen, press a hotkey, pick an action — the answer appears in a floating widget, no browser required.

![Rust](https://img.shields.io/badge/Rust-1.95%2B-orange)
![egui](https://img.shields.io/badge/UI-egui%2Feframe%200.38-amber)
![Platform](https://img.shields.io/badge/Platform-Windows-blue)
![License](https://img.shields.io/badge/License-GPL--3.0--or--later-green)
![Version](https://img.shields.io/badge/Version-2.1.0-amber)
![CI](https://github.com/gnwancode/shortcut-ai/actions/workflows/ci.yml/badge.svg)

Version **2.1.0** continues the **native Rust (eframe/egui + wgpu/DirectX 12)** desktop UI
with no Tauri, WebView2, HTML, JavaScript, or browser at runtime. It adds Soft Dark/Light/System
themes with Segoe UI typography, full **SQLCipher** encryption for `history.db`, update
confirmation before installing, a truly isolated portable mode, a screen-capsule fix so the
app never covers its own capture, and an optional purge on uninstall. The **OpenCode Go**
model-list fix is kept. Android ships separately in the
[Android v1.2.2 release](https://github.com/gnwancode/shortcut-ai/releases/tag/android-v1.2.2).

> **Download:** [Releases](https://github.com/gnwancode/shortcut-ai/releases) —
> per-user NSIS installer and portable zip. Windows builds are unsigned, so
> SmartScreen will warn on first run. See [SmartScreen notes](#install).

## Features

### 🖥 Context Capsule

- `Ctrl+Shift+S` reads the **active window** (not the whole desktop)
- UI Automation + local OCR + a screenshot only when an action needs pixels
- The panel shows **what it sees** before anything is sent
- Actions: Explain Screen, Summarize, Troubleshoot, Next Step, Draft Reply, Review UI (vision), Ask Screen, Translate Screen
- **Copy screen text** (already redacted, no model call)
- App denylist (password managers, banking), API key/email/card redaction, "nothing is sent until you choose"
- The capsule excludes itself from captures (`WDA_EXCLUDEFROMCAPTURE`)

### 📋 Clipboard actions

- Translate into 14 languages, explain, summarize, fix writing
- Explain/review code, describe images, OCR
- Free-form Ask AI + custom prompts with `{content}`, `{target_lang}`, `{user_prompt}`

### 🎨 UX

- Keyboard-first: `1–9`, `/`, `Esc`, `Ctrl+C`, `Ctrl+S`
- **Soft Dark** (default), **Light**, or **Follow System** theme; Segoe UI typography with larger, clearer text
- First-run provider onboarding + **Test connection**; custom Base URL + model dropdowns from provider model lists
- **Follow-up + Regenerate** in the result window; **Run again** for clipboard actions from history
- Auto-paste back into the source app
- Drag & drop images onto the popup, or pick a file
- **Start automatically at login** (hidden in tray)
- Local history **encrypted with SQLCipher** + FTS5 search, Markdown export, detail view with thumbnail
- **History retention** 7/30/90 days or forever, plus clear previews
- Streaming answers with markdown (headings, lists, task lists, tables, syntax-highlighted code blocks, safe links), real cancellation, pin, tray, single instance
- The screen capsule takes its screenshot **before** showing any window, so Shortcut AI never covers its own capture
- Updates show version + release notes and wait for **Download & Install** confirmation
- A second launch opens Settings

## AI providers

| Provider | Type | Vision | Streaming |
|---|---|---|---|
| Ollama | Local, free | ✅ (model-dependent) | ✅ NDJSON |
| OpenAI | Cloud, BYOK | ✅ | ✅ SSE |
| Google Gemini | Cloud, BYOK | ✅ | ✅ SSE |
| Anthropic | Cloud, BYOK | ✅ | ✅ SSE |
| OpenRouter | Cloud, BYOK | ✅ | ✅ SSE |
| **OpenCode Go** | Cloud, BYOK | ✅ | ✅ SSE |

OpenCode Go uses the OpenAI-compatible `https://opencode.ai/zen/go/v1` endpoint with an automatic `x-opencode-session` header. Default model: `claude-haiku-5-5`. Models are loaded from `/models` and offered in a dropdown in **Settings → Providers**.

## Architecture

```
crates/core/          config, prompts, detection, history (SQLite+FTS5),
                      Credential Manager + DPAPI, six providers (HTTP + SSE/NDJSON)
crates/context/       screen context: foreground window, UI Automation,
                      GDI capture, Windows OCR, privacy/redaction
apps/desktop/         native Rust app:
  src/lib.rs            eframe bootstrap + single-instance + cleanup
  src/app.rs            state, event loop, hotkeys, tray, streaming
  src/ui_popup.rs       clipboard popup + image picker + language picker
  src/ui_screen.rs      screen capsule
  src/ui_result.rs      streaming result window + follow-up + export
  src/ui_settings.rs    settings (general, screen, providers, prompts, history, about)
  src/theme.rs          soft dark/light themes, Segoe UI typography
  src/markdown.rs       egui markdown renderer + syntax highlighting
  src/capture.rs        target capture (all app windows hidden before sampling pixels)
  src/clipboard.rs      text/image clipboard handling
  src/update.rs         updater: manifest check → confirmation → download → minisign verify
installer/            per-user NSIS installer script + portable.flag
android/              sideload Android app (Kotlin + Compose + ML Kit)
```

**No TCP listener, local server, web IPC, or WebView.** UI and core live in one Rust
process; background threads send events over a channel, and windows are drawn as egui
immediate viewports above a hidden 1×1 host viewport.

### Screen context chain

1. **UI Automation** — structured text/roles/values, ~40–130 ms, no OCR errors
2. **OCR** (`Windows.Media.Ocr`, local) — Electron, terminals, canvas, games
3. **Vision model** — the screenshot is attached only when the action needs it

Capture uses `BitBlt` with a `PrintWindow` fallback, and the screen capsule is excluded from captures.

## Install

Download from [Releases](https://github.com/gnwancode/shortcut-ai/releases):

| File | Use |
|---|---|
| `Shortcut.AI_2.1.0_x64-setup.exe` | NSIS installer, per-user, no admin |
| `shortcut-ai_2.1.0_x64-portable.zip` | Portable: extract and run `shortcut-ai.exe`. Includes `portable.flag` so data + keys stay in `.\data` (DPAPI-encrypted) instead of the machine Credential Manager |
| `latest.json` + `.sig` | Signed minisign update manifest |
| [Android v1.2.2](https://github.com/gnwancode/shortcut-ai/releases/tag/android-v1.2.2) | Sideload APK for Android 12+ |

Windows builds are **unsigned**. On first run SmartScreen may show
**"Windows protected your PC"**:

1. Click **More info**.
2. Click **Run anyway**.

Verify the SHA-256 checksum in `SHA256SUMS.txt` before running the installer.
The source is public, so you can also build it yourself.

## Run

Runtime requirements: **Windows 10/11** with DirectX 12 (GPU or WARP). Building from source needs **Rust 1.95+** and **Perl** (used by `openssl-src` when compiling vendored SQLCipher/OpenSSL). NSIS is only needed to build the installer.

```bat
start.bat
```

Manual:

```bash
cargo run --release -p shortcut-ai
cargo run --release -p shortcut-ai -- --settings
```

Default hotkeys: `Ctrl+Shift+Q` (clipboard) and `Ctrl+Shift+S` (screen). Global shortcuts are exclusive — change them in Settings if they conflict. Settings, history, and credentials from v1.x keep working (`%USERPROFILE%\.shortcut-ai` layout unchanged).

## Build the installer

Requires [NSIS 3](https://nsis.sourceforge.io/) (`makensis` in `PATH`) and Perl (see above):

```powershell
cargo build --release --locked -p shortcut-ai
New-Item -ItemType Directory -Force dist | Out-Null
makensis /DVERSION=2.1.0 installer\shortcut-ai.nsi
```

Output: `dist\Shortcut.AI_2.1.0_x64-setup.exe`. The installer offers an optional **Desktop shortcut**
component, stops a running instance before replacing files, and keeps user data during updates.

**Uninstall:** personal data and API keys are kept unless you choose **Yes** in the interactive
uninstaller, or run `uninstall.exe /S /PURGE=1` (silent purge). Plain `/S` keeps data like an update.

The `.github/workflows/release.yml` workflow (tag `vX.Y.Z`) runs tests, builds the release
binary, builds the NSIS installer, signs it with the minisign key
(`TAURI_SIGNING_PRIVATE_KEY`), writes `latest.json`, a portable zip, and
`SHA256SUMS.txt`, then publishes the GitHub Release.

## Security

- **No HTTP server / WebView.** Native Rust UI, no web content or IPC.
- **AI output links** are limited to `http`, `https`, `mailto` and opened by the OS shell.
- **API keys** live in the **Windows Credential Manager** (DPAPI), never in `config.json`; portable mode stores them inside a DPAPI-protected `secrets.dat` in its local data folder.
- **SQLCipher-encrypted history** with a random 256-bit key stored in Credential Manager/DPAPI. Legacy plaintext databases are migrated automatically once and the plaintext copy is removed.
- **Signed updates**: manifests must come from this project's GitHub Releases, the version in the minisign trusted comment must match the manifest, and the installer is fully verified before running silently after user confirmation.
- **Logs** are pruned after 14 days; screen text/prompts are never written to logs.
- **On-demand screen capture**: no background capture, no network until an action is chosen.
- **App denylist** + UIA password-field detection + API key/bearer/email/card redaction (Luhn) **in text**; screenshots included for vision actions are sent as-is.
- **Prompt injection**: screen content is wrapped in `<screen_context>` and marked as untrusted data; it cannot trigger tools automatically.
- **Screen thumbnails** are DPAPI-encrypted, kept at most **24 hours**, then deleted; never included in Markdown export.

## Data & migration

Everything stays in `~/.shortcut-ai` (override with `SHORTCUT_AI_DATA`; legacy `RIGHTCLICK_AI_DATA` is still read):

| File | Compatibility |
|---|---|
| `config.json` | Old shape + screen fields; API keys stay placeholders |
| `custom_prompts.json` | Old prompts + 8 screen actions + custom prompts |
| `history.db` | SQLCipher-encrypted; old schema + `source/app/title/url` + `screen_thumbs`; legacy plaintext auto-migrated |
| `secrets.dat` | Portable mode only: DPAPI-encrypted credentials map (replaces Credential Manager) |
| Credential Manager | Targets `shortcut-ai` / `provider@shortcut-ai`; one-time migration from `rightclick-ai` / Python |
| `keys.json` + `.encryption_key` | Legacy Fernet store decrypted once and moved to the vault |

No need to re-enter API keys. Screen history stores text + metadata; encrypted previews expire after 24 hours.

## Development

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

**83 tests** cover detection, prompts, config/history migration, FTS (including offset pagination), wildcard escaping, a real Python Fernet token, UTF-16 Credential Manager, DPAPI, 24-hour thumbnails, history retention, all provider stream parsers, Anthropic/Gemini system messages, explicit credential clearing, v1.0 folder/credential migration, SQLCipher encryption/plaintext migration/wrong-key rejection, minisign signature + signed-version verification, and multi-monitor/DPI window placement.

Context probe:

```bash
cargo run -p shortcut-context --example probe -- --title Notepad
```

Technical details and limitations: [docs/SCREEN_CONTEXT.md](docs/SCREEN_CONTEXT.md).

## Android (v1.2.2, sideload)

Floating bubble + MediaProjection + ML Kit OCR, no Accessibility Service. Code, limits and build steps are in [android/README.md](android/README.md). The signed APK is published through the [Android v1.2.2 release](https://github.com/gnwancode/shortcut-ai/releases/tag/android-v1.2.2).

## License

Shortcut AI source code is licensed under the **GNU General Public License v3.0 or later** (`GPL-3.0-or-later`). See [LICENSE](LICENSE).

The "Shortcut AI" name, logo, icon and wordmark are brand assets and are **not** licensed as trademarks by the GPL. Rebuilds may be distributed as long as the source is available and the license is preserved.

Third-party dependency licenses: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
