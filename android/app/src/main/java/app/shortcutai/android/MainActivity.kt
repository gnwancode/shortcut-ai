package app.shortcutai.android

import android.Manifest
import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.content.pm.PackageManager
import android.media.projection.MediaProjectionManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.FilterChip
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import androidx.lifecycle.lifecycleScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

class MainActivity : ComponentActivity() {

    private lateinit var projectionManager: MediaProjectionManager
    private var overlayGranted by mutableStateOf(false)
    private var sharedText by mutableStateOf<String?>(null)
    private var sharedResult by mutableStateOf<String?>(null)
    private var updateStatus by mutableStateOf("")

    private val projectionLauncher =
        registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
            val data = result.data
            if (result.resultCode == Activity.RESULT_OK && data != null) {
                startBubble(result.resultCode, data)
            } else {
                toast("Izin rekam layar ditolak")
            }
        }

    private val audioLauncher =
        registerForActivityResult(ActivityResultContracts.RequestPermission()) {
            requestProjection()
        }

    private val notificationLauncher =
        registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
            if (granted) {
                requestProjection()
            } else {
                toast("Izin notifikasi diperlukan untuk foreground service")
            }
        }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        projectionManager = getSystemService(MediaProjectionManager::class.java)
        overlayGranted = Settings.canDrawOverlays(this)
        handleShare(intent)

        setContent {
            ShortcutTheme {
                var refresh by remember { mutableIntStateOf(0) }
                val historyStore = remember { HistoryStore(this) }
                DisposableEffect(Unit) { onDispose { historyStore.close() } }
                AppScreen(
                    overlayGranted = overlayGranted,
                    sharedText = sharedText,
                    sharedResult = sharedResult,
                    updateStatus = updateStatus,
                    historyRefresh = refresh,
                    loadHistory = { query ->
                        if (query.isBlank()) historyStore.recent() else historyStore.search(query)
                    },
                    onStartBubble = { startBubbleFlow() },
                    onStopBubble = { stopBubble() },
                    onOpenOverlaySettings = { openOverlaySettings() },
                    onOpenBatterySettings = { openBatterySettings() },
                    onProcessShared = { processSharedText() },
                    onClearShared = {
                        sharedText = null
                        sharedResult = null
                    },
                    onCheckUpdate = { checkForUpdate() },
                    onHistoryFavorite = { id, favorite ->
                        historyStore.setFavorite(id, favorite)
                        refresh++
                    },
                    onClearHistory = {
                        historyStore.clear()
                        refresh++
                    }
                )
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleShare(intent)
    }

    override fun onResume() {
        super.onResume()
        overlayGranted = Settings.canDrawOverlays(this)
    }

    private fun startBubbleFlow() {
        if (!Settings.canDrawOverlays(this)) {
            toast("Izinkan tampil di atas aplikasi lain dulu")
            openOverlaySettings()
            return
        }
        if (Build.VERSION.SDK_INT >= 33 &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            notificationLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
            return
        }
        requestProjection()
    }

    private fun requestProjection() {
        if (!AppConfig.isConfigured(this)) {
            toast("Isi API key provider dulu")
            return
        }
        if (ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            audioLauncher.launch(Manifest.permission.RECORD_AUDIO)
            return
        }
        projectionLauncher.launch(projectionManager.createScreenCaptureIntent())
    }

    private fun startBubble(resultCode: Int, data: Intent) {
        val intent = Intent(this, BubbleService::class.java).apply {
            action = BubbleService.ACTION_START
            putExtra(BubbleService.EXTRA_RESULT_CODE, resultCode)
            putExtra(BubbleService.EXTRA_RESULT_DATA, data)
        }
        ContextCompat.startForegroundService(this, intent)
        toast("Bubble aktif")
        moveTaskToBack(true)
    }

    private fun stopBubble() {
        stopService(Intent(this, BubbleService::class.java))
        toast("Bubble dihentikan")
    }

    private fun openOverlaySettings() {
        startActivity(
            Intent(
                Settings.ACTION_MANAGE_OVERLAY_PERMISSION,
                Uri.parse("package:$packageName")
            )
        )
    }

    private fun openBatterySettings() {
        startActivity(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS))
    }

    private fun handleShare(intent: Intent?) {
        if (intent?.action != Intent.ACTION_SEND) return
        val text = intent.getStringExtra(Intent.EXTRA_TEXT)?.trim().orEmpty()
        if (text.isNotEmpty()) {
            sharedText = text
            sharedResult = null
        }
    }

    private fun processSharedText() {
        val text = sharedText?.trim().orEmpty()
        if (text.isEmpty()) return
        sharedResult = "Memproses teks…"
        lifecycleScope.launch {
            try {
                val result = withContext(Dispatchers.IO) {
                    Api.complete(
                        this@MainActivity,
                        listOf(
                            ChatMessage(
                                "user",
                                "Ringkas teks berikut dalam bahasa Indonesia. Berikan poin-poin penting.\n\n$text"
                            )
                        )
                    )
                }
                sharedResult = plainText(result.text)
            } catch (error: Exception) {
                sharedResult = error.message ?: "Gagal memproses teks"
            }
        }
    }

    private fun checkForUpdate() {
        updateStatus = "Memeriksa pembaruan…"
        lifecycleScope.launch {
            try {
                val update = Updater.check(this@MainActivity)
                if (update == null) {
                    updateStatus = "Android ${currentVersion()} adalah versi terbaru."
                } else {
                    updateStatus = "Mengunduh ${update.version}…"
                    val file = Updater.downloadAndInstall(
                        this@MainActivity,
                        update
                    ) { progress ->
                        runOnUiThread { updateStatus = "Mengunduh ${update.version} · $progress%" }
                    }
                    updateStatus = "Membuka installer…"
                    Updater.launchInstaller(this@MainActivity, file)
                }
            } catch (error: Exception) {
                updateStatus = error.message ?: "Gagal memeriksa pembaruan"
            }
        }
    }

    private fun currentVersion(): String = runCatching {
        packageManager.getPackageInfo(packageName, 0).versionName.orEmpty()
    }.getOrDefault("1.2.0")

    private fun toast(message: String) {
        Toast.makeText(this, message, Toast.LENGTH_SHORT).show()
    }
}

@Composable
private fun ShortcutTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = darkColorScheme(
            primary = Color(0xFF8B7CFF),
            onPrimary = Color.White,
            surface = Color(0xFF15151F),
            onSurface = Color(0xFFF0F0F8),
            background = Color(0xFF0B0B12),
            onBackground = Color(0xFFF0F0F8),
            surfaceVariant = Color(0xFF20202C),
            onSurfaceVariant = Color(0xFFB8BBD0)
        ),
        content = content
    )
}

@Composable
private fun AppScreen(
    overlayGranted: Boolean,
    sharedText: String?,
    sharedResult: String?,
    updateStatus: String,
    historyRefresh: Int,
    loadHistory: (String) -> List<HistoryEntry>,
    onStartBubble: () -> Unit,
    onStopBubble: () -> Unit,
    onOpenOverlaySettings: () -> Unit,
    onOpenBatterySettings: () -> Unit,
    onProcessShared: () -> Unit,
    onClearShared: () -> Unit,
    onCheckUpdate: () -> Unit,
    onHistoryFavorite: (Long, Boolean) -> Unit,
    onClearHistory: () -> Unit
) {
    val context = androidx.compose.ui.platform.LocalContext.current
    val scope = rememberCoroutineScope()
    var provider by remember { mutableStateOf(AppConfig.provider(context)) }
    var baseUrl by remember { mutableStateOf(AppConfig.baseUrl(context)) }
    var model by remember { mutableStateOf(AppConfig.model(context)) }
    var language by remember { mutableStateOf(AppConfig.language(context)) }
    var apiKey by remember { mutableStateOf(AppConfig.apiKey(context)) }
    var incognito by remember { mutableStateOf(AppConfig.incognito(context)) }
    var testStatus by remember { mutableStateOf("") }
    var historyQuery by remember { mutableStateOf("") }
    var history by remember { mutableStateOf<List<HistoryEntry>>(emptyList()) }

    LaunchedEffect(historyRefresh, historyQuery) {
        history = loadHistory(historyQuery)
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(
                Brush.verticalGradient(
                    listOf(Color(0xFF0B0B12), Color(0xFF141427))
                )
            )
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp)
        ) {
            Text(
                "Shortcut AI",
                fontSize = 30.sp,
                fontWeight = FontWeight.Bold,
                color = Color.White
            )
            Text(
                "Android v${context.packageManager.getPackageInfo(context.packageName, 0).versionName} · bubble, vision, area capture, voice, updater",
                fontSize = 13.sp,
                color = Color(0xFF9CA3AF)
            )

            if (!sharedText.isNullOrBlank()) {
                SharedCard(
                    text = sharedText,
                    result = sharedResult,
                    onProcess = onProcessShared,
                    onClear = onClearShared
                )
            }

            StatusCard(
                overlayGranted = overlayGranted,
                updateStatus = updateStatus,
                onOpenOverlaySettings = onOpenOverlaySettings,
                onOpenBatterySettings = onOpenBatterySettings,
                onCheckUpdate = onCheckUpdate
            )

            SettingsCard(
                provider = provider,
                baseUrl = baseUrl,
                model = model,
                language = language,
                apiKey = apiKey,
                incognito = incognito,
                testStatus = testStatus,
                onProvider = { selected ->
                    provider = selected
                    val preset = AppConfig.preset(selected)
                    baseUrl = preset.first
                    model = preset.second
                    apiKey = AppConfig.apiKey(context, selected)
                    testStatus = ""
                },
                onBaseUrl = { baseUrl = it },
                onModel = { model = it },
                onLanguage = { language = it },
                onApiKey = { apiKey = it },
                onIncognito = { incognito = it },
                onTest = {
                    testStatus = "Menguji koneksi…"
                    scope.launch {
                        testStatus = try {
                            val answer = withContext(Dispatchers.IO) { Api.test(context) }
                            "Terhubung · ${answer.take(60)}"
                        } catch (error: Exception) {
                            error.message ?: "Koneksi gagal"
                        }
                    }
                },
                onSave = {
                    AppConfig.setApiKey(context, provider, apiKey)
                    AppConfig.setProvider(context, provider)
                    AppConfig.setBaseUrl(context, baseUrl)
                    AppConfig.setModel(context, model)
                    AppConfig.setLanguage(context, language)
                    AppConfig.setIncognito(context, incognito)
                    Toast.makeText(context, "Pengaturan disimpan", Toast.LENGTH_SHORT).show()
                }
            )

            Button(
                onClick = onStartBubble,
                modifier = Modifier
                    .fillMaxWidth()
                    .height(52.dp),
                shape = RoundedCornerShape(16.dp),
                colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF6D5EF8))
            ) {
                Text("Mulai bubble", fontWeight = FontWeight.SemiBold)
            }
            OutlinedButton(
                onClick = onStopBubble,
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(16.dp)
            ) {
                Text("Hentikan bubble")
            }
            Text(
                "Izin rekam layar diminta sekali setiap sesi. Tidak ada Accessibility Service. " +
                    "Bubble hanya membaca layar saat kamu menekan aksi.",
                fontSize = 12.sp,
                color = Color(0xFF9CA3AF)
            )

            HistoryCard(
                history = history,
                query = historyQuery,
                onQuery = { historyQuery = it },
                onFavorite = onHistoryFavorite,
                onClear = onClearHistory
            )

            Text(
                "Build sideload pribadi · GPL-3.0-or-later · github.com/gnwancode/shortcut-ai",
                fontSize = 11.sp,
                color = Color(0xFF6B7280)
            )
            Spacer(Modifier.height(12.dp))
        }
    }
}

@Composable
private fun StatusCard(
    overlayGranted: Boolean,
    updateStatus: String,
    onOpenOverlaySettings: () -> Unit,
    onOpenBatterySettings: () -> Unit,
    onCheckUpdate: () -> Unit
) {
    SectionCard("Izin & pembaruan") {
        StatusRow(
            label = "Tampil di atas aplikasi",
            ok = overlayGranted,
            action = if (!overlayGranted) "Buka" else null,
            onAction = onOpenOverlaySettings
        )
        Spacer(Modifier.height(8.dp))
        Row(verticalAlignment = androidx.compose.ui.Alignment.CenterVertically) {
            Text(
                "Baterai: izinkan Shortcut AI berjalan di latar belakang agar bubble tidak dibunuh OEM.",
                modifier = Modifier.weight(1f),
                fontSize = 12.sp,
                color = Color(0xFFB8BBD0)
            )
            Spacer(Modifier.width(8.dp))
            OutlinedButton(onClick = onOpenBatterySettings) { Text("Atur") }
        }
        Spacer(Modifier.height(10.dp))
        OutlinedButton(onClick = onCheckUpdate, modifier = Modifier.fillMaxWidth()) {
            Text("Periksa pembaruan Android")
        }
        if (updateStatus.isNotBlank()) {
            Text(
                updateStatus,
                fontSize = 12.sp,
                color = Color(0xFF9CA3AF),
                modifier = Modifier.padding(top = 6.dp)
            )
        }
    }
}

@Composable
private fun SharedCard(
    text: String,
    result: String?,
    onProcess: () -> Unit,
    onClear: () -> Unit
) {
    SectionCard("Dibagikan dari aplikasi lain") {
        Text(text.take(400), fontSize = 13.sp, color = Color(0xFFE5E7EB))
        Spacer(Modifier.height(8.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(onClick = onProcess, shape = RoundedCornerShape(12.dp)) {
                Text("Ringkas")
            }
            OutlinedButton(onClick = onClear, shape = RoundedCornerShape(12.dp)) {
                Text("Tutup")
            }
        }
        if (!result.isNullOrBlank()) {
            Spacer(Modifier.height(8.dp))
            Text(result.orEmpty(), fontSize = 13.sp, color = Color(0xFFE5E7EB))
        }
    }
}

@Composable
private fun StatusRow(label: String, ok: Boolean, action: String?, onAction: () -> Unit) {
    Row(verticalAlignment = androidx.compose.ui.Alignment.CenterVertically) {
        Text(
            if (ok) "✓" else "•",
            color = if (ok) Color(0xFF4ADE80) else Color(0xFFFBBF24),
            fontWeight = FontWeight.Bold
        )
        Spacer(Modifier.width(8.dp))
        Text(label, modifier = Modifier.weight(1f), fontSize = 14.sp)
        if (action != null) {
            OutlinedButton(onClick = onAction) { Text(action) }
        }
    }
}

@Composable
private fun SettingsCard(
    provider: String,
    baseUrl: String,
    model: String,
    language: String,
    apiKey: String,
    incognito: Boolean,
    testStatus: String,
    onProvider: (String) -> Unit,
    onBaseUrl: (String) -> Unit,
    onModel: (String) -> Unit,
    onLanguage: (String) -> Unit,
    onApiKey: (String) -> Unit,
    onIncognito: (Boolean) -> Unit,
    onTest: () -> Unit,
    onSave: () -> Unit
) {
    SectionCard("Provider") {
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            listOf(
                "openai" to "OpenAI-compat",
                "anthropic" to "Anthropic",
                "gemini" to "Gemini"
            ).forEach { (id, label) ->
                FilterChip(
                    selected = provider == id,
                    onClick = { onProvider(id) },
                    label = { Text(label, fontSize = 11.sp) }
                )
            }
        }
        Spacer(Modifier.height(8.dp))
        Field("Base URL", baseUrl, onBaseUrl)
        Field("Model", model, onModel)
        Field("Bahasa jawaban", language, onLanguage)
        OutlinedTextField(
            value = apiKey,
            onValueChange = onApiKey,
            label = { Text("API key") },
            singleLine = true,
            visualTransformation = PasswordVisualTransformation(),
            modifier = Modifier.fillMaxWidth(),
            colors = fieldColors()
        )
        Spacer(Modifier.height(6.dp))
        FilterChip(
            selected = incognito,
            onClick = { onIncognito(!incognito) },
            label = { Text("Incognito · jangan simpan riwayat", fontSize = 11.sp) }
        )
        Text(
            "Kunci disimpan dengan Android Keystore (AES-GCM), bukan plaintext.",
            fontSize = 11.sp,
            color = Color(0xFF9CA3AF),
            modifier = Modifier.padding(top = 4.dp)
        )
        if (testStatus.isNotBlank()) {
            Text(
                testStatus,
                fontSize = 11.sp,
                color = Color(0xFF9CA3AF),
                modifier = Modifier.padding(top = 4.dp)
            )
        }
        Spacer(Modifier.height(10.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(onClick = onTest, modifier = Modifier.weight(1f)) {
                Text("Tes koneksi")
            }
            Button(onClick = onSave, modifier = Modifier.weight(1f)) {
                Text("Simpan")
            }
        }
    }
}

@Composable
private fun Field(label: String, value: String, onChange: (String) -> Unit) {
    OutlinedTextField(
        value = value,
        onValueChange = onChange,
        label = { Text(label) },
        singleLine = true,
        modifier = Modifier
            .fillMaxWidth()
            .padding(bottom = 8.dp),
        colors = fieldColors()
    )
}

@Composable
private fun fieldColors() = TextFieldDefaults.colors(
    focusedContainerColor = Color(0xFF1D1D29),
    unfocusedContainerColor = Color(0xFF1D1D29),
    focusedTextColor = Color.White,
    unfocusedTextColor = Color.White,
    focusedLabelColor = Color(0xFF8B7CFF),
    unfocusedLabelColor = Color(0xFF9CA3AF),
    cursorColor = Color(0xFF8B7CFF)
)

@Composable
private fun HistoryCard(
    history: List<HistoryEntry>,
    query: String,
    onQuery: (String) -> Unit,
    onFavorite: (Long, Boolean) -> Unit,
    onClear: () -> Unit
) {
    val context = androidx.compose.ui.platform.LocalContext.current
    SectionCard("Riwayat") {
        OutlinedTextField(
            value = query,
            onValueChange = onQuery,
            label = { Text("Cari riwayat") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth(),
            colors = fieldColors()
        )
        Spacer(Modifier.height(8.dp))
        if (history.isEmpty()) {
            Text(
                if (query.isBlank()) "Belum ada riwayat." else "Tidak ada hasil.",
                fontSize = 13.sp,
                color = Color(0xFF9CA3AF)
            )
        } else {
            val formatter = SimpleDateFormat("dd MMM HH:mm", Locale("id", "ID"))
            history.take(20).forEach { entry ->
                Column(Modifier.padding(vertical = 6.dp)) {
                    Row(verticalAlignment = androidx.compose.ui.Alignment.CenterVertically) {
                        Text(
                            "${entry.action} · ${formatter.format(Date(entry.createdAt))}",
                            modifier = Modifier.weight(1f),
                            fontSize = 12.sp,
                            color = Color(0xFF8B7CFF),
                            fontWeight = FontWeight.SemiBold
                        )
                        Text(
                            if (entry.favorite) "★" else "☆",
                            fontSize = 20.sp,
                            color = Color(0xFFFBBF24),
                            modifier = Modifier.clickable {
                                onFavorite(entry.id, !entry.favorite)
                            }
                        )
                    }
                    Text(
                        plainText(entry.output).replace('\n', ' ').take(180),
                        fontSize = 13.sp,
                        color = Color(0xFFE5E7EB)
                    )
                }
            }
            Spacer(Modifier.height(6.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedButton(
                    onClick = {
                        val text = buildString {
                            appendLine("# Shortcut AI - Android History")
                            appendLine()
                            history.forEach { entry ->
                                appendLine("## ${entry.action}")
                                appendLine(plainText(entry.output))
                                appendLine()
                            }
                        }
                        val send = Intent(Intent.ACTION_SEND)
                            .setType("text/plain")
                            .putExtra(Intent.EXTRA_TEXT, text)
                        context.startActivity(Intent.createChooser(send, "Bagikan riwayat"))
                    },
                    modifier = Modifier.weight(1f)
                ) { Text("Ekspor") }
                OutlinedButton(onClick = onClear, modifier = Modifier.weight(1f)) {
                    Text("Hapus")
                }
            }
        }
    }
}

private fun plainText(value: String): String = value
    .replace(Regex("\\*\\*(.+?)\\*\\*"), "$1")
    .replace(Regex("__(.+?)__"), "$1")
    .replace(Regex("`([^`]+)`"), "$1")
    .replace(Regex("(?m)^\\s*[-*]\\s+"), "• ")
    .replace(Regex("(?m)^#{1,6}\\s+"), "")
    .replace(Regex("(?m)^\\?\\s+"), "• ")

@Composable
private fun SectionCard(title: String, content: @Composable () -> Unit) {
    Card(
        modifier = Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(20.dp),
        colors = CardDefaults.cardColors(containerColor = Color(0xF215151F))
    ) {
        Column(Modifier.padding(16.dp)) {
            Text(
                title,
                fontSize = 13.sp,
                fontWeight = FontWeight.SemiBold,
                color = Color(0xFF8B7CFF)
            )
            Spacer(Modifier.height(10.dp))
            content()
        }
    }
}
