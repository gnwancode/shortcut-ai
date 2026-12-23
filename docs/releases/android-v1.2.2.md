# Shortcut AI Android v1.2.2

Security, streaming and design parity release for the sideload Android client.

## Changed

- **Streaming for all providers** — Anthropic and Gemini now stream through SSE
  like the OpenAI-compatible provider, so the Stop button cancels them too.
- **Fail-closed updater** — downloads are capped at 200 MB and require a valid
  64-hex SHA-256 entry from `SHA256SUMS.txt`; failed verification deletes the
  file. Android's package manager still enforces the APK signing key.
- **Connectivity test** uses the exact provider/base URL/model/key typed in the
  form instead of previously saved values.
- **Microphone is optional** — starting the bubble no longer requests
  `RECORD_AUDIO`; grant it from the status card only if voice input is needed.
- **Privacy** — shared text and follow-up questions are redacted locally
  before provider calls; screenshots sent for vision are not redacted.
- **Design parity** — obsidian/amber palette replaces the purple gradient and
  hardcoded colors; launcher icon and system bars match the desktop brand.
- **Build** — R8 minification + resource shrinking, Gradle wrapper, JUnit test
  for redaction, and Android builds are verified in CI.

## Install

Download `shortcut-ai-android-1.2.2.apk`, allow install from unknown apps, or:

```bash
adb install -r shortcut-ai-android-1.2.2.apk
```

This release is a prerelease so the desktop updater remains the repository’s
“Latest” release.

Source: https://github.com/gnwancode/shortcut-ai
License: GPL-3.0-or-later
