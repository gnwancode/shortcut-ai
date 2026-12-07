# Shortcut AI for Android (v1.1)

Sideload-only companion app: a floating bubble that reads the screen with
MediaProjection + ML Kit OCR and asks an OpenAI-compatible provider for help.
No Accessibility Service, no Play Store, no background screen recording.

## What works

- Floating bubble over other apps (manual start from the app).
- One MediaProjection consent per session; the projection ends when the bubble
  service stops or Android revokes it.
- Local OCR with ML Kit; the bubble hides itself before capture so it does not
  read its own UI.
- Actions: read screen text, summarize, translate, explain, ask follow-up.
- OpenAI-compatible `/chat/completions` providers. Defaults to OpenCode Go
  (`https://opencode.ai/zen/go/v1`, `claude-haiku-5-5`) and also works with
  OpenAI, OpenRouter, or a LAN Ollama endpoint (cleartext is allowed for local
  testing).
- API key encrypted with Android Keystore AES-GCM; settings and history stay on
  the device.
- Local history (SQLite) with clear action.

## Requirements

- Android 12+ (`minSdk 31`), arm64 phone recommended.
- "Display over other apps" permission.
- Notification permission on Android 13+.
- Battery optimization exemption recommended on Xiaomi/Oppo/Vivo/Samsung; OEM
  task killers otherwise stop the bubble.
- MediaProjection consent prompt every time you start the bubble.

## Build

The project uses Gradle Kotlin DSL and AGP 8.7.3. With Android SDK and JDK 17:

```bash
cd android
gradle assembleDebug
```

Release signing is configured through environment variables:

```
ANDROID_KEYSTORE_PATH
ANDROID_KEYSTORE_PASSWORD
ANDROID_KEY_ALIAS
ANDROID_KEY_PASSWORD
```

Without them, `assembleRelease` produces an unsigned APK. The GitHub Actions
workflow `.github/workflows/android.yml` builds and signs the APK from repository
secrets, then attaches it to an `android-v*` release.

## Security and privacy

- Screen content is captured only after you tap an action.
- OCR text is sent to the provider you configure; it is not sent anywhere else.
- The API key is never written in plaintext.
- `allowBackup=false` so the encrypted key is not backed up to Google.
- This is a personal sideload build: review the source before installing.

## Known limits

- No continuous streaming/translation; each action is one capture.
- Secure/DRM windows appear black to MediaProjection.
- Some OEMs require locking the app in the recent-apps list.
- The bubble cannot read its own panel; it hides for ~180 ms before capture.
