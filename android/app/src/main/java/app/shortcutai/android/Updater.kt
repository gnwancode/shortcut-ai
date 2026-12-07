package app.shortcutai.android

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.Settings
import androidx.core.content.FileProvider
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.security.MessageDigest
import java.util.concurrent.TimeUnit

data class UpdateInfo(
    val version: String,
    val apkName: String,
    val apkUrl: String,
    val checksumUrl: String?,
    val notes: String
)

object Updater {
    private const val REPO = "gnwancode/shortcut-ai"
    private val client = OkHttpClient.Builder()
        .connectTimeout(20, TimeUnit.SECONDS)
        .readTimeout(120, TimeUnit.SECONDS)
        .build()

    suspend fun check(context: Context): UpdateInfo? = withContext(Dispatchers.IO) {
        val request = Request.Builder()
            .url("https://api.github.com/repos/$REPO/releases?per_page=20")
            .header("Accept", "application/vnd.github+json")
            .header("User-Agent", "shortcut-ai-android")
            .build()
        val raw = client.newCall(request).execute().use { response ->
            if (!response.isSuccessful) error("GitHub HTTP ${response.code}")
            response.body?.string().orEmpty()
        }
        val releases = JSONArray(raw)
        val current = currentVersion(context)
        for (i in 0 until releases.length()) {
            val release = releases.optJSONObject(i) ?: continue
            if (release.optBoolean("draft")) continue
            val tag = release.optString("tag_name")
            if (!tag.startsWith("android-v")) continue
            val version = tag.removePrefix("android-v")
            if (!isNewer(version, current)) continue
            val assets = release.optJSONArray("assets") ?: continue
            var apkName = ""
            var apkUrl = ""
            var checksumUrl: String? = null
            for (j in 0 until assets.length()) {
                val asset = assets.optJSONObject(j) ?: continue
                val name = asset.optString("name")
                if (name.endsWith(".apk")) {
                    apkName = name
                    apkUrl = asset.optString("browser_download_url")
                }
                if (name == "SHA256SUMS.txt") {
                    checksumUrl = asset.optString("browser_download_url")
                }
            }
            if (apkUrl.isNotBlank()) {
                return@withContext UpdateInfo(
                    version = version,
                    apkName = apkName,
                    apkUrl = apkUrl,
                    checksumUrl = checksumUrl,
                    notes = release.optString("body").take(600)
                )
            }
        }
        null
    }

    suspend fun downloadAndInstall(
        context: Context,
        update: UpdateInfo,
        onProgress: (Int) -> Unit
    ): File = withContext(Dispatchers.IO) {
        val directory = File(context.cacheDir, "updates").apply { mkdirs() }
        val target = File(directory, update.apkName)
        val request = Request.Builder().url(update.apkUrl).build()
        client.newCall(request).execute().use { response ->
            if (!response.isSuccessful) error("Unduhan HTTP ${response.code}")
            val body = response.body ?: error("Unduhan kosong")
            val total = body.contentLength()
            var written = 0L
            body.byteStream().use { input ->
                FileOutputStream(target).use { output ->
                    val buffer = ByteArray(64 * 1024)
                    var read: Int
                    while (input.read(buffer).also { read = it } > 0) {
                        output.write(buffer, 0, read)
                        written += read
                        if (total > 0) onProgress(((written * 100) / total).toInt())
                    }
                }
            }
        }
        update.checksumUrl?.let { url ->
            val expected = fetchChecksum(url, update.apkName)
            if (expected != null) {
                val actual = sha256(target)
                if (!actual.equals(expected, ignoreCase = true)) {
                    target.delete()
                    error("Checksum APK tidak cocok")
                }
            }
        }
        onProgress(100)
        target
    }

    fun launchInstaller(context: Context, file: File) {
        if (!context.packageManager.canRequestPackageInstalls()) {
            val intent = Intent(
                Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                Uri.parse("package:${context.packageName}")
            ).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            context.startActivity(intent)
            error("Izinkan instalasi dari Shortcut AI, lalu coba lagi")
        }
        val uri = FileProvider.getUriForFile(
            context,
            "${context.packageName}.files",
            file
        )
        val intent = Intent(Intent.ACTION_VIEW)
            .setDataAndType(uri, "application/vnd.android.package-archive")
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        context.startActivity(intent)
    }

    private fun fetchChecksum(url: String, apkName: String): String? {
        val request = Request.Builder().url(url).build()
        return client.newCall(request).execute().use { response ->
            response.body?.string()?.lineSequence()
                ?.firstOrNull { it.endsWith("  $apkName") }
                ?.substringBefore("  ")
                ?.trim()
        }
    }

    private fun sha256(file: File): String {
        val digest = MessageDigest.getInstance("SHA-256")
        file.inputStream().use { input ->
            val buffer = ByteArray(64 * 1024)
            var read: Int
            while (input.read(buffer).also { read = it } > 0) {
                digest.update(buffer, 0, read)
            }
        }
        return digest.digest().joinToString("") { "%02x".format(it) }
    }

    private fun currentVersion(context: Context): String = runCatching {
        context.packageManager.getPackageInfo(context.packageName, 0).versionName.orEmpty()
    }.getOrDefault("0")

    private fun isNewer(candidate: String, current: String): Boolean {
        fun parts(value: String) = value.split('.').map { it.toIntOrNull() ?: 0 }
        val a = parts(candidate)
        val b = parts(current)
        for (i in 0 until maxOf(a.size, b.size)) {
            val left = a.getOrElse(i) { 0 }
            val right = b.getOrElse(i) { 0 }
            if (left != right) return left > right
        }
        return false
    }
}
