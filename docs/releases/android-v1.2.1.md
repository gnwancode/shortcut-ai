# Shortcut AI Android v1.2.1

Cost and security patch for the sideload Android client.

## Changed

- API keys are now stored **per provider** (OpenAI-compatible, Anthropic, Gemini)
  with a one-time migration from the old shared key slot.
- Gemini uses the `x-goog-api-key` header instead of a key in the URL.
- Cheap defaults stay: OpenCode Go `claude-haiku-5-5`, Anthropic
  `claude-haiku-5-5`, Gemini `gemini-2.5-flash`.
- `max_tokens` stays at 1200; no automatic upgrade to expensive models.
- Version/build number comes from the `android-vX.Y.Z` tag; APK names are no
  longer hardcoded in CI.
- Redaction also covers GitHub tokens, JWTs, Bearer tokens, URL credentials and
  `password=...` assignments.

## Install

Download `shortcut-ai-android-1.2.1.apk`, allow install from unknown apps, or:

```bash
adb install -r shortcut-ai-android-1.2.1.apk
```

This release is a prerelease so the desktop updater remains the repository’s
“Latest” release.

Source: https://github.com/gnwancode/shortcut-ai
License: GPL-3.0-or-later
