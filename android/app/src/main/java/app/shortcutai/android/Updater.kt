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
    val checksumUrl: String,
    val notes: String
)

object Updater {
    private const val REPO = "gnwancode/shortcut-ai"
    private const val MAX_APK_BYTES = 200L * 1024 * 1024
    private val client = OkHttpClient.Builder()
        .connectTimeout(20, TimeUnit.SECONDS)
        .readTimeout(120, TimeUnit.SECONDS)
        .build()

    suspend fun check(context: Context): UpdateInfo? = withContext(Dispatchers.IO) {
        // The GitHub REST API is rate-limited (HTTP 403 on shared carrier IPs).
        // The Atom feed is static and includes prereleases, so use it instead.
        val request = Request.Builder()
            .url("https://github.com/$REPO/releases.atom")
            .header("User-Agent", "shortcut-ai-android")
            .build()
        val xml = client.newCall(request).execute().use { response ->
            if (!response.isSuccessful) error("GitHub HTTP ${response.code}")
            response.body?.string().orEmpty()
        }
        val current = currentVersion(context)
        val versions = Regex("""releases/tag/android-v([0-9]+(?:\.[0-9]+)*)""")
            .findAll(xml)
            .map { it.groupValues[1] }
            .distinct()
            .toList()
        val version = versions.firstOrNull { isNewer(it, current) } ?: return@withContext null
        val tag = "android-v$version"
        val apkName = "shortcut-ai-android-$version.apk"
        return@withContext UpdateInfo(
            version = version,
            apkName = apkName,
            apkUrl = "https://github.com/$REPO/releases/download/$tag/$apkName",
            checksumUrl = "https://github.com/$REPO/releases/download/$tag/SHA256SUMS.txt",
            notes = ""
        )
    }

    suspend fun downloadAndInstall(
        context: Context,
        update: UpdateInfo,
        onProgress: (Int) -> Unit
    ): File = withContext(Dispatchers.IO) {
        val directory = File(context.cacheDir, "updates").apply { mkdirs() }
        val target = File(directory, update.apkName)
        try {
            val request = Request.Builder().url(update.apkUrl).build()
            client.newCall(request).execute().use { response ->
                if (!response.isSuccessful) error("Unduhan HTTP ${response.code}")
                val body = response.body ?: error("Unduhan kosong")
                val total = body.contentLength()
                if (total > MAX_APK_BYTES) error("Ukuran APK tidak wajar")
                var written = 0L
                body.byteStream().use { input ->
                    FileOutputStream(target).use { output ->
                        val buffer = ByteArray(64 * 1024)
                        var read: Int
                        while (input.read(buffer).also { read = it } > 0) {
                            written += read
                            if (written > MAX_APK_BYTES) error("Unduhan melebihi batas ukuran")
                            output.write(buffer, 0, read)
                            if (total > 0) onProgress(((written * 100) / total).toInt())
                        }
                    }
                }
            }
            val expected = fetchChecksum(update.checksumUrl, update.apkName)
                ?: error("Checksum APK tidak ditemukan")
            val actual = sha256(target)
            if (!actual.equals(expected, ignoreCase = true)) {
                error("Checksum APK tidak cocok")
            }
            onProgress(100)
            target
        } catch (error: Exception) {
            target.delete()
            throw error
        }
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
            if (!response.isSuccessful) error("Checksum HTTP ${response.code}")
            response.body?.string()?.lineSequence()
                ?.map { it.trim() }
                ?.firstOrNull { it.endsWith("  $apkName") || it.endsWith(" *$apkName") }
                ?.substringBefore(' ')
                ?.trim()
                ?.takeIf { value ->
                    value.length == 64 && value.all { c -> c.isDigit() || c.lowercaseChar() in 'a'..'f' }
                }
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
