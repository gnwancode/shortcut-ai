package app.shortcutai.android

import android.content.Context

/** User-editable provider settings. Secrets live in [SecureStore]. */
object AppConfig {
    private const val PREFS = "shortcut_ai"
    const val DEFAULT_BASE_URL = "https://opencode.ai/zen/go/v1"
    const val DEFAULT_MODEL = "claude-haiku-5-5"
    const val DEFAULT_LANGUAGE = "Indonesian"

    private fun prefs(context: Context) =
        context.applicationContext.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    fun baseUrl(context: Context): String =
        prefs(context).getString("base_url", DEFAULT_BASE_URL)?.trim().orEmpty()
            .ifBlank { DEFAULT_BASE_URL }

    fun setBaseUrl(context: Context, value: String) {
        prefs(context).edit().putString("base_url", value.trim()).apply()
    }

    fun model(context: Context): String =
        prefs(context).getString("model", DEFAULT_MODEL)?.trim().orEmpty()
            .ifBlank { DEFAULT_MODEL }

    fun setModel(context: Context, value: String) {
        prefs(context).edit().putString("model", value.trim()).apply()
    }

    fun language(context: Context): String =
        prefs(context).getString("language", DEFAULT_LANGUAGE)?.trim().orEmpty()
            .ifBlank { DEFAULT_LANGUAGE }

    fun setLanguage(context: Context, value: String) {
        prefs(context).edit().putString("language", value.trim()).apply()
    }

    fun apiKey(context: Context): String = SecureStore.load(context)

    fun setApiKey(context: Context, value: String) = SecureStore.save(context, value.trim())

    fun provider(context: Context): String =
        prefs(context).getString("provider", Api.PROVIDER_OPENAI)?.trim().orEmpty()
            .ifBlank { Api.PROVIDER_OPENAI }

    fun setProvider(context: Context, value: String) {
        prefs(context).edit().putString("provider", value.trim()).apply()
    }

    fun incognito(context: Context): Boolean =
        prefs(context).getBoolean("incognito", false)

    fun setIncognito(context: Context, value: Boolean) {
        prefs(context).edit().putBoolean("incognito", value).apply()
    }

    /** Presets used when the user switches provider. */
    fun preset(provider: String): Pair<String, String> = when (provider) {
        Api.PROVIDER_ANTHROPIC -> "https://api.anthropic.com" to "claude-3-5-sonnet-latest"
        Api.PROVIDER_GEMINI ->
            "https://generativelanguage.googleapis.com/v1beta" to "gemini-2.0-flash"
        else -> DEFAULT_BASE_URL to DEFAULT_MODEL
    }

    fun isConfigured(context: Context): Boolean = apiKey(context).isNotBlank()

    fun requiresOpenCodeSession(context: Context): Boolean =
        baseUrl(context).contains("opencode.ai", ignoreCase = true)
}
