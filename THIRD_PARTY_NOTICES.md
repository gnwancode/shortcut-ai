# Third-party notices

Shortcut AI is licensed under the GNU General Public License v3.0 or later
(`GPL-3.0-or-later`). See [LICENSE](LICENSE).

This file lists the direct runtime dependencies and the licenses they are
distributed under. Transitive dependencies are pinned in `Cargo.lock`; their
license metadata can be listed with `cargo metadata` or `cargo-deny`.

## Rust crates

| Crate | License | Use |
|---|---|---|
| tauri | MIT OR Apache-2.0 | Desktop shell |
| tauri-plugin-clipboard-manager | MIT OR Apache-2.0 | Clipboard access |
| tauri-plugin-global-shortcut | MIT OR Apache-2.0 | Global hotkeys |
| tauri-plugin-single-instance | MIT OR Apache-2.0 | Single instance |
| tauri-plugin-dialog | MIT OR Apache-2.0 | File dialogs |
| tauri-plugin-updater | MIT OR Apache-2.0 | Signed updates |
| tauri-plugin-process | MIT OR Apache-2.0 | Relaunch after update |
| reqwest | MIT OR Apache-2.0 | HTTP client |
| tokio | MIT | Async runtime |
| tokio-util | MIT | Cancellation tokens |
| serde / serde_json | MIT OR Apache-2.0 | Serialization |
| rusqlite (bundled SQLite) | MIT; SQLite public domain | Local history |
| fernet | MIT OR Apache-2.0 | Local secrets |
| image | MIT OR Apache-2.0 | Screenshot encoding |
| base64 | MIT OR Apache-2.0 | Image payloads |
| tracing / tracing-subscriber | MIT | Logging |
| windows-sys | MIT OR Apache-2.0 | Win32 APIs |

## Fonts and assets

| Asset | License | Notes |
|---|---|---|
| Inter | SIL Open Font License 1.1 | UI font, if bundled |
| JetBrains Mono | SIL Open Font License 1.1 | Monospace font, if bundled |
| App icon and wordmark | Shortcut AI brand assets | Not covered by the GPL; see README |

## Services

Shortcut AI talks to the AI provider you configure (OpenAI, Anthropic, Gemini,
OpenRouter, OpenCode Go, Ollama). Those services are governed by their own
terms. No provider SDK is bundled; requests use plain HTTP.

If you redistribute a build, keep this file and `LICENSE` next to the binary
and make the corresponding source available as required by the GPL.
