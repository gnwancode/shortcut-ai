package app.shortcutai.android

import android.Manifest
import android.app.Activity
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
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

class MainActivity : ComponentActivity() {

    private lateinit var projectionManager: MediaProjectionManager
    private var overlayGranted by mutableStateOf(false)

    private val projectionLauncher =
        registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
            val data = result.data
            if (result.resultCode == Activity.RESULT_OK && data != null) {
                startBubble(result.resultCode, data)
            } else {
                toast("Izin rekam layar ditolak")
            }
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

        setContent {
            ShortcutTheme {
                var refresh by remember { mutableIntStateOf(0) }
                val historyStore = remember { HistoryStore(this) }
                DisposableEffect(Unit) { onDispose { historyStore.close() } }
                AppScreen(
                    overlayGranted = overlayGranted,
                    historyRefresh = refresh,
                    loadHistory = { historyStore.recent() },
                    onStartBubble = { startBubbleFlow() },
                    onStopBubble = { stopBubble() },
                    onOpenOverlaySettings = { openOverlaySettings() },
                    onOpenBatterySettings = { openBatterySettings() },
                    onClearHistory = {
                        historyStore.clear()
                        refresh++
                    }
                )
            }
        }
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
    historyRefresh: Int,
    loadHistory: () -> List<HistoryEntry>,
    onStartBubble: () -> Unit,
    onStopBubble: () -> Unit,
    onOpenOverlaySettings: () -> Unit,
    onOpenBatterySettings: () -> Unit,
    onClearHistory: () -> Unit
) {
    val context = androidx.compose.ui.platform.LocalContext.current
    var baseUrl by remember { mutableStateOf(AppConfig.baseUrl(context)) }
    var model by remember { mutableStateOf(AppConfig.model(context)) }
    var language by remember { mutableStateOf(AppConfig.language(context)) }
    var apiKey by remember { mutableStateOf(AppConfig.apiKey(context)) }
    var history by remember { mutableStateOf<List<HistoryEntry>>(emptyList()) }

    LaunchedEffect(historyRefresh) {
        history = loadHistory()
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
                "Android v1.1.1 · bubble + MediaProjection + ML Kit OCR",
                fontSize = 13.sp,
                color = Color(0xFF9CA3AF)
            )

            StatusCard(overlayGranted, onOpenOverlaySettings, onOpenBatterySettings)

            SettingsCard(
                baseUrl = baseUrl,
                model = model,
                language = language,
                apiKey = apiKey,
                onBaseUrl = { baseUrl = it },
                onModel = { model = it },
                onLanguage = { language = it },
                onApiKey = { apiKey = it },
                onSave = {
                    AppConfig.setBaseUrl(context, baseUrl)
                    AppConfig.setModel(context, model)
                    AppConfig.setLanguage(context, language)
                    AppConfig.setApiKey(context, apiKey)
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

            HistoryCard(history, onClearHistory)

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
    onOpenOverlaySettings: () -> Unit,
    onOpenBatterySettings: () -> Unit
) {
    SectionCard("Izin") {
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
    baseUrl: String,
    model: String,
    language: String,
    apiKey: String,
    onBaseUrl: (String) -> Unit,
    onModel: (String) -> Unit,
    onLanguage: (String) -> Unit,
    onApiKey: (String) -> Unit,
    onSave: () -> Unit
) {
    SectionCard("Provider") {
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
        Spacer(Modifier.height(4.dp))
        Text(
            "Kunci disimpan dengan Android Keystore (AES-GCM), bukan plaintext.",
            fontSize = 11.sp,
            color = Color(0xFF9CA3AF)
        )
        Spacer(Modifier.height(10.dp))
        Button(
            onClick = onSave,
            modifier = Modifier.fillMaxWidth(),
            shape = RoundedCornerShape(14.dp)
        ) {
            Text("Simpan pengaturan")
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
private fun HistoryCard(history: List<HistoryEntry>, onClear: () -> Unit) {
    SectionCard("Riwayat") {
        if (history.isEmpty()) {
            Text("Belum ada riwayat.", fontSize = 13.sp, color = Color(0xFF9CA3AF))
        } else {
            val formatter = SimpleDateFormat("dd MMM HH:mm", Locale("id", "ID"))
            history.take(10).forEach { entry ->
                Column(Modifier.padding(vertical = 6.dp)) {
                    Text(
                        "${entry.action} · ${formatter.format(Date(entry.createdAt))}",
                        fontSize = 12.sp,
                        color = Color(0xFF8B7CFF),
                        fontWeight = FontWeight.SemiBold
                    )
                    Text(
                        entry.output.replace('\n', ' ').take(140),
                        fontSize = 13.sp,
                        color = Color(0xFFE5E7EB)
                    )
                }
            }
            Spacer(Modifier.height(6.dp))
            OutlinedButton(onClick = onClear, modifier = Modifier.fillMaxWidth()) {
                Text("Hapus riwayat")
            }
        }
    }
}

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
