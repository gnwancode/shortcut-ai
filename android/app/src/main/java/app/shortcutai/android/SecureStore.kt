package app.shortcutai.android

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * API key storage backed by Android Keystore (AES/GCM). The Keystore key never
 * leaves the device; only the ciphertext is written to SharedPreferences.
 *
 * Keys are stored per provider so switching OpenAI-compatible -> Anthropic ->
 * Gemini does not reuse the wrong credential. Older versions had one shared
 * slot; [migrate] moves it once.
 */
object SecureStore {
    private const val ALIAS = "shortcut_ai_api_key"
    private const val PREFS = "shortcut_ai"
    private const val LEGACY_KEY = "api_key_cipher"
    private const val TRANSFORMATION = "AES/GCM/NoPadding"

    private fun prefs(context: Context) =
        context.applicationContext.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    private fun slot(provider: String) = "${LEGACY_KEY}_$provider"

    private fun secretKey(): SecretKey {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getEntry(ALIAS, null) as? KeyStore.SecretKeyEntry)?.let { return it.secretKey }
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        generator.init(
            KeyGenParameterSpec.Builder(
                ALIAS,
                KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
            )
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .build()
        )
        return generator.generateKey()
    }

    /** Move the single shared key of older versions into [provider]'s slot. */
    fun migrate(context: Context, provider: String) {
        val prefs = prefs(context)
        val old = prefs.getString(LEGACY_KEY, null) ?: return
        val target = slot(provider)
        if (prefs.getString(target, null) == null) {
            prefs.edit().putString(target, old).remove(LEGACY_KEY).apply()
        } else {
            // A per-provider key already exists; drop the stale shared slot.
            prefs.edit().remove(LEGACY_KEY).apply()
        }
    }

    fun save(context: Context, provider: String, value: String) {
        val prefs = prefs(context)
        if (value.isBlank()) {
            prefs.edit().remove(slot(provider)).remove(LEGACY_KEY).apply()
            return
        }
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, secretKey())
        val payload = cipher.iv + cipher.doFinal(value.toByteArray(Charsets.UTF_8))
        prefs.edit()
            .putString(slot(provider), Base64.encodeToString(payload, Base64.NO_WRAP))
            .remove(LEGACY_KEY)
            .apply()
    }

    fun load(context: Context, provider: String): String {
        val encoded = prefs(context).getString(slot(provider), null) ?: return ""
        return runCatching {
            val payload = Base64.decode(encoded, Base64.NO_WRAP)
            val iv = payload.copyOfRange(0, 12)
            val body = payload.copyOfRange(12, payload.size)
            val cipher = Cipher.getInstance(TRANSFORMATION)
            cipher.init(Cipher.DECRYPT_MODE, secretKey(), GCMParameterSpec(128, iv))
            String(cipher.doFinal(body), Charsets.UTF_8)
        }.getOrDefault("")
    }
}
