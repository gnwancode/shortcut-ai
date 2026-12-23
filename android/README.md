# Shortcut AI for Android (v1.2.2)

Sideload-only companion app and the primary mobile client: a floating bubble that
reads the screen with MediaProjection + ML Kit OCR, optionally sends the image to
a vision model, and keeps short conversations on-device.

No Accessibility Service, no Play Store, no background screen recording.

## Highlights

- **Floating bubble** over other apps, draggable, with a compact action panel.
- **Region capture** — drag a rectangle and analyse only that area.
- **Vision** — send the screenshot to an OpenAI-compatible, Anthropic, or Gemini
  vision model.
- **Streaming answers** with a real **Stop** button; one HTTP call at a time.
- **Voice input** (Android SpeechRecognizer) and **read aloud** (TTS).
- **Share target** — share text from another app into Shortcut AI.
- **History** with search, favourites, clear, and Markdown share.
- **Incognito** mode: answers are not written to history.
- **Local redaction** of API keys, emails and Luhn-valid card numbers in OCR text,
  shared text and follow-up questions before provider calls. Screenshots sent for
  vision are not redacted.
- **Checksum-verified in-app updater** — checks GitHub Releases, downloads the APK,
  requires a matching SHA-256 entry in `SHA256SUMS.txt` (fail closed), then opens
  the Android installer. Android's package manager still enforces the APK signing key.
- OpenAI-compatible (default OpenCode Go), Anthropic, and Gemini providers, all with
  streaming and a working Stop button.
- API key encrypted with Android Keystore AES-GCM.
- `minSdk 31` (Android 12+), arm64 phone recommended.

## Requirements

- Android 12+.
- "Display over other apps" permission.
- Microphone permission for voice input (optional).
- Notification permission on Android 13+.
- Battery optimization exemption recommended on Xiaomi/Oppo/Vivo/Samsung.
- MediaProjection consent every time the bubble starts.

## Build

Gradle Kotlin DSL + AGP 8.7.3. With Android SDK and JDK 17:

```bash
cd android
./gradlew assembleDebug          # Windows: gradlew.bat assembleDebug
```

Release signing uses environment variables:

```
ANDROID_KEYSTORE_PATH
ANDROID_KEYSTORE_PASSWORD
ANDROID_KEY_ALIAS
ANDROID_KEY_PASSWORD
```

Without them, `assembleRelease` produces an unsigned APK. The GitHub Actions
workflow `.github/workflows/android.yml` builds and signs the APK from repository
secrets, then attaches it to an `android-v*` prerelease. Android releases are
prereleases so the desktop updater’s `releases/latest/latest.json` is not
shadowed.

## Security and privacy

- Screen content is captured only after an explicit action.
- OCR runs locally; only the redacted OCR text or a downscaled JPEG is sent to the
  provider you configure. Vision screenshots are not redacted.
- The API key is never written in plaintext; `allowBackup=false`.
- The release build enables R8 minification and resource shrinking.
- This is a personal sideload build: review the source before installing.

## Known limits

- Secure/DRM windows appear black to MediaProjection.
- Voice recognition depends on the phone’s speech service and language pack.
- Some OEMs require locking the app in the recent-apps list.
- The bubble hides for ~180 ms before capture so it does not read its own UI.
- In-app updates require “install unknown apps” permission for Shortcut AI.
