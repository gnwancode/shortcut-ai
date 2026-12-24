# Third-party notices

Shortcut AI is licensed under the GNU General Public License v3.0 or later
(`GPL-3.0-or-later`). See [LICENSE](LICENSE).

This file lists the direct runtime dependencies and the licenses they are
distributed under. Transitive dependencies are pinned in `Cargo.lock`; their
license metadata can be listed with `cargo metadata` or `cargo-deny`.

## Rust crates

| Crate | License | Use |
|---|---|---|
| eframe / egui / egui-wgpu | MIT OR Apache-2.0 | Native desktop UI and rendering |
| wgpu | MIT OR Apache-2.0 | DirectX 12 rendering backend |
| tray-icon | MIT OR Apache-2.0 | System tray icon and menu |
| global-hotkey | MIT OR Apache-2.0 | Global hotkeys |
| arboard | MIT OR Apache-2.0 | Clipboard text/image access |
| rfd | MIT OR Apache-2.0 | Native file dialogs |
| single-instance | MIT OR Apache-2.0 | Single-instance mutex |
| minisign-verify | MIT | Update signature verification |
| getrandom | MIT OR Apache-2.0 | History encryption key generation |
| reqwest | MIT OR Apache-2.0 | HTTP client |
| tokio | MIT | Async runtime |
| tokio-util | MIT | Cancellation tokens |
| serde / serde_json | MIT OR Apache-2.0 | Serialization |
| rusqlite (bundled SQLCipher 4) | MIT; SQLCipher BSD-3-Clause; OpenSSL Apache-2.0 | Encrypted local history + FTS5 |
| openssl-src (via vendored OpenSSL) | MIT OR Apache-2.0; OpenSSL Apache-2.0 | SQLCipher crypto provider |
| fernet | MIT OR Apache-2.0 | Legacy Python Fernet migration only |
| image | MIT OR Apache-2.0 | Screenshot encoding |
| base64 | MIT OR Apache-2.0 | Image payloads |
| regex | MIT OR Apache-2.0 | Privacy redaction patterns |
| tracing / tracing-subscriber | MIT | Logging |
| tracing-appender | MIT | Daily log rotation |
| windows / uiautomation / pollster | MIT OR Apache-2.0 | Windows OCR and UI Automation |
| windows-sys | MIT OR Apache-2.0 | Win32 APIs |

## Android

| Component | License | Use |
|---|---|---|
| AndroidX / Jetpack Compose | Apache-2.0 | Android UI |
| Kotlin / kotlinx.coroutines | Apache-2.0 | Language and async |
| OkHttp | Apache-2.0 | Provider HTTP client |
| Google ML Kit Text Recognition | Google ML Kit terms | On-device OCR |

## Fonts and assets

The UI bundles egui's default fonts (Ubuntu-Light, Hack, Noto Emoji and
emoji-icon-font) under their respective open-source licenses. System fonts
may be used as fallbacks. The app icon and wordmark are
Shortcut AI brand assets and are not covered by the GPL; see README.

## Services

Shortcut AI talks to the AI provider you configure (OpenAI, Anthropic, Gemini,
OpenRouter, OpenCode Go, Ollama). Those services are governed by their own
terms. No provider SDK is bundled; requests use plain HTTP. Google ML Kit runs
on the device and is governed by Google's ML Kit terms.

If you redistribute a build, keep this file and `LICENSE` next to the binary
and make the corresponding source available as required by the GPL.
