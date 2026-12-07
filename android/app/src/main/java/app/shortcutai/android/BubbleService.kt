package app.shortcutai.android

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.PixelFormat
import android.graphics.Rect
import android.graphics.drawable.GradientDrawable
import android.hardware.display.DisplayManager
import android.hardware.display.VirtualDisplay
import android.media.ImageReader
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.speech.RecognitionListener
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import android.speech.tts.TextToSpeech
import android.text.InputType
import android.util.DisplayMetrics
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.WindowManager
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat
import com.google.android.gms.tasks.Tasks
import com.google.mlkit.vision.common.InputImage
import com.google.mlkit.vision.text.TextRecognition
import com.google.mlkit.vision.text.latin.TextRecognizerOptions
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okhttp3.Call
import java.util.Locale
import java.util.concurrent.TimeUnit
import kotlin.math.abs
import kotlin.math.min

class BubbleService : Service() {

    companion object {
        const val ACTION_START = "app.shortcutai.android.action.START"
        const val ACTION_STOP = "app.shortcutai.android.action.STOP"
        const val EXTRA_RESULT_CODE = "result_code"
        const val EXTRA_RESULT_DATA = "result_data"
        private const val CHANNEL_ID = "shortcut-ai"
        private const val NOTIFICATION_ID = 41
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private lateinit var windowManager: WindowManager
    private var bubble: TextView? = null
    private var panel: View? = null
    private var resultScroll: ScrollView? = null
    private var resultText: TextView? = null
    private var statusText: TextView? = null
    private var askInput: EditText? = null
    private var stopButton: TextView? = null

    private var projection: MediaProjection? = null
    private var virtualDisplay: VirtualDisplay? = null
    private var imageReader: ImageReader? = null
    private var stopping = false
    private var busy = false
    private var lastBitmap: Bitmap? = null
    private var currentCall: Call? = null
    private var regionOverlay: View? = null
    private var speechRecognizer: SpeechRecognizer? = null
    private var tts: TextToSpeech? = null
    private val conversation = mutableListOf<ChatMessage>()
    private val history by lazy { HistoryStore(this) }
    private val recognizer by lazy {
        TextRecognition.getClient(TextRecognizerOptions.DEFAULT_OPTIONS)
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        windowManager = getSystemService(WINDOW_SERVICE) as WindowManager
        createChannel()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_STOP -> {
                stopSelf()
                return START_NOT_STICKY
            }
            ACTION_START -> {
                startForegroundNotification()
                showBubble()
                val resultCode = intent.getIntExtra(EXTRA_RESULT_CODE, 0)
                val data = if (Build.VERSION.SDK_INT >= 33) {
                    intent.getParcelableExtra(EXTRA_RESULT_DATA, Intent::class.java)
                } else {
                    @Suppress("DEPRECATION")
                    intent.getParcelableExtra(EXTRA_RESULT_DATA)
                }
                if (projection == null && data != null) {
                    startProjection(resultCode, data)
                }
            }
        }
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        stopping = true
        currentCall?.cancel()
        scope.cancel()
        removeOverlays()
        removeRegionOverlay()
        releaseProjection()
        speechRecognizer?.destroy()
        speechRecognizer = null
        tts?.shutdown()
        tts = null
        lastBitmap?.recycle()
        lastBitmap = null
        history.close()
        recognizer.close()
        super.onDestroy()
    }

    // ---- Foreground notification -------------------------------------------------

    private fun createChannel() {
        val manager = getSystemService(NotificationManager::class.java)
        val channel = NotificationChannel(
            CHANNEL_ID,
            "Shortcut AI",
            NotificationManager.IMPORTANCE_LOW
        ).apply {
            description = "Bubble dan pembacaan layar"
            setShowBadge(false)
        }
        manager.createNotificationChannel(channel)
    }

    private fun startForegroundNotification() {
        val open = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )
        val stop = PendingIntent.getService(
            this,
            1,
            Intent(this, BubbleService::class.java).setAction(ACTION_STOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )
        val notification: Notification = NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle("Shortcut AI aktif")
            .setContentText("Ketuk bubble untuk membaca layar")
            .setContentIntent(open)
            .setOngoing(true)
            .setSilent(true)
            .addAction(0, "Hentikan", stop)
            .build()
        ServiceCompat.startForeground(
            this,
            NOTIFICATION_ID,
            notification,
            ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION
        )
    }

    // ---- MediaProjection ---------------------------------------------------------

    private fun startProjection(resultCode: Int, data: Intent) {
        val manager = getSystemService(MediaProjectionManager::class.java)
        projection = runCatching { manager.getMediaProjection(resultCode, data) }.getOrNull()
        if (projection == null) {
            toast("Izin rekam layar ditolak")
            stopSelf()
            return
        }
        projection?.registerCallback(object : MediaProjection.Callback() {
            override fun onStop() {
                if (!stopping) {
                    stopping = true
                    releaseProjection()
                    stopSelf()
                }
            }
        }, Handler(Looper.getMainLooper()))

        val metrics: DisplayMetrics = resources.displayMetrics
        val screenWidth = metrics.widthPixels
        val screenHeight = metrics.heightPixels
        imageReader = ImageReader.newInstance(screenWidth, screenHeight, PixelFormat.RGBA_8888, 2)
        virtualDisplay = projection?.createVirtualDisplay(
            "shortcut-ai",
            screenWidth,
            screenHeight,
            metrics.densityDpi,
            DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR,
            imageReader?.surface,
            null,
            null
        )
        if (virtualDisplay == null) {
            toast("Gagal memulai rekam layar")
            stopSelf()
        }
    }

    private fun releaseProjection() {
        virtualDisplay?.release()
        virtualDisplay = null
        imageReader?.close()
        imageReader = null
        projection?.stop()
        projection = null
    }

    // ---- Overlay bubble ----------------------------------------------------------

    private fun showBubble() {
        if (bubble != null) return
        val size = dp(58)
        val view = TextView(this).apply {
            text = "✦"
            textSize = 26f
            gravity = Gravity.CENTER
            setTextColor(Color.WHITE)
            background = GradientDrawable(
                GradientDrawable.Orientation.TL_BR,
                intArrayOf(0xFF6D5EF8.toInt(), 0xFF3B82F6.toInt())
            ).apply {
                shape = GradientDrawable.OVAL
                setStroke(dp(1), 0x55FFFFFF)
            }
            elevation = dp(10).toFloat()
        }
        val params = WindowManager.LayoutParams(
            size,
            size,
            WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY,
            WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or
                WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS,
            PixelFormat.TRANSLUCENT
        ).apply {
            gravity = Gravity.TOP or Gravity.START
            x = resources.displayMetrics.widthPixels - size - dp(12)
            y = resources.displayMetrics.heightPixels / 2
        }

        var downX = 0f
        var downY = 0f
        var startX = 0
        var startY = 0
        var moved = false
        view.setOnTouchListener { _, event ->
            when (event.actionMasked) {
                android.view.MotionEvent.ACTION_DOWN -> {
                    downX = event.rawX
                    downY = event.rawY
                    startX = params.x
                    startY = params.y
                    moved = false
                    true
                }
                android.view.MotionEvent.ACTION_MOVE -> {
                    val dx = (event.rawX - downX).toInt()
                    val dy = (event.rawY - downY).toInt()
                    if (abs(dx) > dp(6) || abs(dy) > dp(6)) moved = true
                    params.x = startX + dx
                    params.y = startY + dy
                    windowManager.updateViewLayout(view, params)
                    true
                }
                android.view.MotionEvent.ACTION_UP -> {
                    if (!moved) showPanel()
                    true
                }
                else -> false
            }
        }
        windowManager.addView(view, params)
        bubble = view
    }

    // ---- Overlay panel -----------------------------------------------------------

    private fun showPanel() {
        if (panel != null) return
        bubble?.visibility = View.GONE

        val card = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(18), dp(14), dp(18), dp(16))
            background = rounded(0xF21A1A24.toInt(), dp(20), 0x33FFFFFF)
            elevation = dp(12).toFloat()
        }

        val header = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        val title = TextView(this).apply {
            text = "Shortcut AI"
            textSize = 16f
            setTextColor(0xFFF4F4FA.toInt())
            setTypeface(typeface, android.graphics.Typeface.BOLD)
        }
        val copy = actionText("Salin")
        val close = actionText("✕")
        header.addView(title, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        header.addView(copy)
        header.addView(close)
        card.addView(header)

        statusText = TextView(this).apply {
            text = "Siap membaca layar. Pilih aksi."
            textSize = 12f
            setTextColor(0xFF9CA3AF.toInt())
            setPadding(0, dp(6), 0, dp(10))
        }
        card.addView(statusText)

        resultText = TextView(this).apply {
            textSize = 14f
            setTextColor(0xFFE8E8F0.toInt())
            setTextIsSelectable(true)
            setLineSpacing(dp(3).toFloat(), 1f)
            setPadding(dp(2), dp(2), dp(2), dp(2))
        }
        resultScroll = ScrollView(this).apply {
            visibility = View.GONE
            addView(resultText)
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                dp(250)
            ).apply { bottomMargin = dp(10) }
        }
        card.addView(resultScroll)

        val grid = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        val row1 = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        row1.addView(button("Baca layar") { handleAction("read") }, weight())
        row1.addView(button("Ringkas") { handleAction("summarize") }, weight())
        val row2 = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        row2.addView(button("Terjemahkan") { handleAction("translate") }, weight())
        row2.addView(button("Jelaskan") { handleAction("explain") }, weight())
        val row3 = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        row3.addView(button("Vision") { handleAction("vision") }, weight())
        row3.addView(button("Area") { chooseRegion() }, weight())
        val row4 = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        row4.addView(button("🎤 Suara") { startVoiceInput() }, weight())
        row4.addView(button("🔊 Bacakan") { speakResult() }, weight())
        grid.addView(row1)
        grid.addView(row2)
        grid.addView(row3)
        grid.addView(row4)
        card.addView(grid)

        stopButton = actionText("Hentikan").apply {
            visibility = View.GONE
            background = rounded(0x33FF5C5C, dp(12), 0x66FF5C5C)
            setOnClickListener {
                currentCall?.cancel()
                setStatus("Menghentikan…")
            }
        }
        card.addView(stopButton)

        val askRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, dp(8), 0, 0)
        }
        askInput = EditText(this).apply {
            hint = "Tanya lanjutan…"
            textSize = 14f
            setTextColor(0xFFF4F4FA.toInt())
            setHintTextColor(0xFF7C8296.toInt())
            background = rounded(0xFF242432.toInt(), dp(12), 0x22FFFFFF)
            setPadding(dp(12), dp(8), dp(12), dp(8))
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES
            imeOptions = EditorInfo.IME_ACTION_SEND
            maxLines = 3
            setOnEditorActionListener { _, actionId, _ ->
                if (actionId == EditorInfo.IME_ACTION_SEND) {
                    submitQuestion()
                    true
                } else {
                    false
                }
            }
        }
        val send = button("Tanya") { submitQuestion() }
        askRow.addView(askInput, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        askRow.addView(send)
        card.addView(askRow)

        val width = min(resources.displayMetrics.widthPixels - dp(32), dp(430))
        val params = WindowManager.LayoutParams(
            width,
            WindowManager.LayoutParams.WRAP_CONTENT,
            WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY,
            WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN,
            PixelFormat.TRANSLUCENT
        ).apply {
            gravity = Gravity.CENTER
            softInputMode = WindowManager.LayoutParams.SOFT_INPUT_ADJUST_PAN
        }
        windowManager.addView(card, params)
        panel = card

        copy.setOnClickListener {
            val text = resultText?.text?.toString().orEmpty()
            if (text.isBlank()) {
                toast("Belum ada hasil untuk disalin")
            } else {
                val clipboard = getSystemService(ClipboardManager::class.java)
                clipboard.setPrimaryClip(ClipData.newPlainText("Shortcut AI", text))
                toast("Disalin")
            }
        }
        close.setOnClickListener { closePanel() }
    }

    private fun submitQuestion() {
        val question = askInput?.text?.toString()?.trim().orEmpty()
        if (question.isEmpty()) return
        askInput?.setText("")
        askInput?.clearFocus()
        (getSystemService(INPUT_METHOD_SERVICE) as InputMethodManager)
            .hideSoftInputFromWindow(askInput?.windowToken, 0)
        handleAction("ask", question)
    }

    private fun closePanel() {
        currentCall?.cancel()
        removeRegionOverlay()
        panel?.let { runCatching { windowManager.removeView(it) } }
        panel = null
        resultScroll = null
        resultText = null
        statusText = null
        askInput = null
        stopButton = null
        bubble?.visibility = View.VISIBLE
    }

    private fun removeOverlays() {
        panel?.let { runCatching { windowManager.removeView(it) } }
        panel = null
        bubble?.let { runCatching { windowManager.removeView(it) } }
        bubble = null
    }

    // ---- Capture + OCR -----------------------------------------------------------

    private suspend fun captureBitmap(): Bitmap {
        val reader = imageReader ?: error("Rekam layar belum aktif. Mulai ulang bubble dari aplikasi.")
        val wasPanelVisible = panel != null
        bubble?.visibility = View.INVISIBLE
        panel?.visibility = View.INVISIBLE
        delay(180)
        return try {
            val bitmap = withContext(Dispatchers.IO) { readLatestBitmap(reader) }
            lastBitmap?.recycle()
            lastBitmap = bitmap
            bitmap
        } finally {
            if (wasPanelVisible) panel?.visibility = View.VISIBLE else bubble?.visibility = View.VISIBLE
        }
    }

    private suspend fun ocr(bitmap: Bitmap): String = withContext(Dispatchers.IO) {
        val result = Tasks.await(
            recognizer.process(InputImage.fromBitmap(bitmap, 0)),
            25,
            TimeUnit.SECONDS
        )
        Privacy.redact(result.text.trim())
    }

    private fun readLatestBitmap(reader: ImageReader): Bitmap {
        repeat(20) {
            val image = reader.acquireLatestImage()
            if (image != null) {
                return try {
                    val plane = image.planes[0]
                    val pixelStride = plane.pixelStride
                    val rowStride = plane.rowStride
                    val paddedWidth = rowStride / pixelStride
                    val padded = Bitmap.createBitmap(
                        paddedWidth,
                        image.height,
                        Bitmap.Config.ARGB_8888
                    )
                    padded.copyPixelsFromBuffer(plane.buffer)
                    val cropped = Bitmap.createBitmap(padded, 0, 0, image.width, image.height)
                    padded.recycle()
                    cropped
                } finally {
                    image.close()
                }
            }
            Thread.sleep(50)
        }
        error("Layar belum siap. Coba lagi.")
    }

    private fun crop(source: Bitmap, rect: Rect): Bitmap {
        val left = rect.left.coerceIn(0, source.width - 1)
        val top = rect.top.coerceIn(0, source.height - 1)
        val right = rect.right.coerceIn(left + 1, source.width)
        val bottom = rect.bottom.coerceIn(top + 1, source.height)
        return Bitmap.createBitmap(source, left, top, right - left, bottom - top)
    }

    // ---- Actions -----------------------------------------------------------------

    private fun handleAction(
        action: String,
        question: String? = null,
        bitmapOverride: Bitmap? = null,
        region: Rect? = null
    ) {
        if (busy) {
            toast("Tunggu permintaan sebelumnya")
            return
        }
        busy = true
        currentCall = null
        stopButton?.visibility = View.VISIBLE
        setStatus(if (action == "read") "Membaca layar?" else "Menghubungi provider?")
        scope.launch {
            var cropped: Bitmap? = null
            try {
                val base = bitmapOverride ?: captureBitmap()
                val working = if (region != null) {
                    crop(base, region).also { cropped = it }
                } else {
                    base
                }
                val text = if (action == "vision") "" else ocr(working)
                if (action == "read") {
                    if (text.isBlank()) {
                        setStatus("Tidak ada teks yang terbaca di layar ini.")
                        return@launch
                    }
                    showResult(text)
                    setStatus("${text.length} karakter ? teks layar")
                    return@launch
                }

                val followUp = action == "ask" && question != null && conversation.isNotEmpty()
                val prompt = if (followUp) question.orEmpty() else buildPrompt(action, text, question)
                if (!followUp) conversation.clear()
                val image = if (action == "vision") working else null
                val requestTurns = conversation.toList() + ChatMessage("user", prompt, image)
                resultText?.text = ""
                resultScroll?.visibility = View.VISIBLE
                setStatus("Menghubungi ${AppConfig.model(this@BubbleService)}?")

                val result = Api.complete(
                    this@BubbleService,
                    requestTurns,
                    onChunk = { chunk -> scope.launch { appendResult(chunk) } },
                    callRef = { currentCall = it }
                )
                conversation += ChatMessage("user", prompt)
                conversation += ChatMessage("assistant", result.text)
                showResult(result.text)
                val tokens = result.totalTokens?.let { " ? $it token" }.orEmpty()
                val cost = result.cost?.takeIf { it > 0 }?.let { " ? $${"%.4f".format(Locale.US, it)}" }.orEmpty()
                setStatus("Selesai$tokens$cost")
                if (!AppConfig.incognito(this@BubbleService)) {
                    history.add(action, text.ifBlank { prompt }, result.text)
                }
            } catch (_: ApiCancelledException) {
                setStatus("Dihentikan")
            } catch (error: Exception) {
                setStatus(error.message ?: "Terjadi kesalahan")
            } finally {
                cropped?.recycle()
                busy = false
                currentCall = null
                stopButton?.visibility = View.GONE
            }
        }
    }

    private fun appendResult(chunk: String) {
        resultText?.append(chunk)
        resultScroll?.post { resultScroll?.fullScroll(View.FOCUS_DOWN) }
    }

    private fun buildPrompt(action: String, screen: String, question: String?): String {
        val language = AppConfig.language(this)
        return when (action) {
            "summarize" ->
                "Ringkas teks layar berikut. Pertahankan angka, nama, dan tanggal penting.\n\n$screen"
            "translate" ->
                "Terjemahkan teks layar berikut ke bahasa $language. " +
                    "Berikan hanya hasil terjemahan tanpa penjelasan.\n\n$screen"
            "explain" ->
                "Jelaskan isi teks layar berikut dengan singkat dan praktis.\n\n$screen"
            "vision" ->
                "Jelaskan apa yang terlihat di gambar layar ini. Sebutkan elemen UI penting, " +
                    "teks yang terbaca, dan potensi masalah atau langkah berikutnya."
            else ->
                "Konteks layar:\n$screen\n\nPertanyaan: ${question?.trim().orEmpty()}"
        }
    }

    private fun showResult(text: String) {
        resultText?.text = plainText(text)
        resultScroll?.visibility = View.VISIBLE
        resultScroll?.post { resultScroll?.fullScroll(View.FOCUS_DOWN) }
    }

    /** Light Markdown cleanup so a TextView does not show raw ** markers. */
    private fun plainText(value: String): String = value
        .replace(Regex("\\*\\*(.+?)\\*\\*"), "$1")
        .replace(Regex("__(.+?)__"), "$1")
        .replace(Regex("`([^`]+)`"), "$1")
        .replace(Regex("(?m)^#{1,6}\\s+"), "")
        .replace(Regex("(?m)^\\s*[-*]\\s+"), "• ")
        .replace(Regex("(?m)^\\?\\s+"), "• ")

    private fun setStatus(text: String) {
        statusText?.text = text
    }

    // ---- Region capture ----------------------------------------------------------

    private fun chooseRegion() {
        if (busy) return
        busy = true
        setStatus("Menyiapkan pemilihan area?")
        scope.launch {
            try {
                val bitmap = captureBitmap()
                busy = false
                showRegionOverlay(bitmap)
            } catch (error: Exception) {
                busy = false
                setStatus(error.message ?: "Gagal menyiapkan area")
            }
        }
    }

    private fun showRegionOverlay(bitmap: Bitmap) {
        removeRegionOverlay()
        panel?.visibility = View.GONE
        bubble?.visibility = View.GONE
        setStatus("Tarik kotak untuk memilih area?")
        val view = RegionView(this) { rect ->
            removeRegionOverlay()
            panel?.visibility = View.VISIBLE
            if (rect != null && rect.width() > dp(24) && rect.height() > dp(24)) {
                handleAction("vision", bitmapOverride = bitmap, region = rect)
            } else {
                setStatus("Area terlalu kecil ? coba lagi")
            }
        }
        val params = WindowManager.LayoutParams(
            WindowManager.LayoutParams.MATCH_PARENT,
            WindowManager.LayoutParams.MATCH_PARENT,
            WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY,
            WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN,
            PixelFormat.TRANSLUCENT
        ).apply { gravity = Gravity.TOP or Gravity.START }
        windowManager.addView(view, params)
        regionOverlay = view
    }

    private fun removeRegionOverlay() {
        regionOverlay?.let { runCatching { windowManager.removeView(it) } }
        regionOverlay = null
    }

    // ---- Voice + TTS -------------------------------------------------------------

    private fun startVoiceInput() {
        if (ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            toast("Izinkan mikrofon lewat aplikasi Shortcut AI dulu")
            return
        }
        if (!SpeechRecognizer.isRecognitionAvailable(this)) {
            toast("Speech recognition tidak tersedia di perangkat ini")
            return
        }
        speechRecognizer?.destroy()
        val recognizer = SpeechRecognizer.createSpeechRecognizer(this)
        speechRecognizer = recognizer
        recognizer.setRecognitionListener(object : RecognitionListener {
            override fun onReadyForSpeech(params: Bundle?) = setStatus("Mendengarkan?")
            override fun onBeginningOfSpeech() = Unit
            override fun onRmsChanged(rmsdB: Float) = Unit
            override fun onBufferReceived(buffer: ByteArray?) = Unit
            override fun onEndOfSpeech() = Unit
            override fun onError(error: Int) = setStatus("Suara tidak dikenali. Coba lagi.")
            override fun onResults(results: Bundle?) {
                val text = results
                    ?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)
                    ?.firstOrNull()
                    .orEmpty()
                if (text.isBlank()) {
                    setStatus("Tidak ada suara yang terbaca")
                } else {
                    askInput?.setText(text)
                    submitQuestion()
                }
            }
            override fun onPartialResults(partialResults: Bundle?) = Unit
            override fun onEvent(eventType: Int, params: Bundle?) = Unit
        })
        val intent = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH).apply {
            putExtra(
                RecognizerIntent.EXTRA_LANGUAGE_MODEL,
                RecognizerIntent.LANGUAGE_MODEL_FREE_FORM
            )
            putExtra(RecognizerIntent.EXTRA_LANGUAGE, "id-ID")
            putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, false)
        }
        recognizer.startListening(intent)
    }

    private fun speakResult() {
        val text = resultText?.text?.toString()?.trim().orEmpty()
        if (text.isBlank()) {
            toast("Belum ada hasil untuk dibacakan")
            return
        }
        val speak = {
            tts?.language = Locale("id", "ID")
            tts?.stop()
            tts?.speak(text, TextToSpeech.QUEUE_FLUSH, null, "shortcut-ai")
        }
        if (tts == null) {
            tts = TextToSpeech(this) { status ->
                if (status == TextToSpeech.SUCCESS) speak() else setStatus("TTS tidak tersedia")
            }
        } else {
            speak()
        }
    }

    // ---- Small view helpers ------------------------------------------------------

    private fun button(label: String, onClick: () -> Unit): TextView =
        actionText(label).apply {
            background = rounded(0xFF2A2A3A.toInt(), dp(12), 0x22FFFFFF)
            setPadding(dp(12), dp(10), dp(12), dp(10))
            setOnClickListener { onClick() }
        }

    private fun actionText(label: String): TextView = TextView(this).apply {
        text = label
        textSize = 13f
        gravity = Gravity.CENTER
        setTextColor(0xFFE8E8F0.toInt())
        setPadding(dp(10), dp(8), dp(10), dp(8))
        isClickable = true
        isFocusable = true
    }

    private fun weight() = LinearLayout.LayoutParams(
        0,
        LinearLayout.LayoutParams.WRAP_CONTENT,
        1f
    ).apply { setMargins(dp(3), dp(3), dp(3), dp(3)) }

    private fun rounded(color: Int, radius: Int, stroke: Int): GradientDrawable =
        GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            setColor(color)
            cornerRadius = radius.toFloat()
            if (stroke != 0) setStroke(dp(1), stroke)
        }

    private fun dp(value: Int): Int =
        (value * resources.displayMetrics.density).toInt()

    private fun toast(message: String) {
        Toast.makeText(this, message, Toast.LENGTH_SHORT).show()
    }
}

private class RegionView(
    context: Context,
    private val onSelected: (Rect?) -> Unit
) : View(context) {
    private val dim = Paint().apply { color = 0x99000000.toInt() }
    private val fill = Paint().apply { color = 0x334F8CFF }
    private val border = Paint().apply {
        color = 0xFF8B7CFF.toInt()
        style = Paint.Style.STROKE
        strokeWidth = 4f
    }
    private val hint = Paint().apply {
        color = Color.WHITE
        textSize = 44f
        textAlign = Paint.Align.CENTER
        isAntiAlias = true
    }
    private var startX = 0f
    private var startY = 0f
    private var selection: Rect? = null

    override fun onDraw(canvas: Canvas) {
        super.onDraw(canvas)
        canvas.drawRect(0f, 0f, width.toFloat(), height.toFloat(), dim)
        canvas.drawText("Tarik kotak untuk memilih area", width / 2f, 180f, hint)
        selection?.let {
            canvas.drawRect(it, fill)
            canvas.drawRect(it, border)
        }
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                startX = event.x
                startY = event.y
                selection = Rect(event.x.toInt(), event.y.toInt(), event.x.toInt(), event.y.toInt())
                invalidate()
            }
            MotionEvent.ACTION_MOVE -> {
                selection = Rect(
                    minOf(startX, event.x).toInt(),
                    minOf(startY, event.y).toInt(),
                    maxOf(startX, event.x).toInt(),
                    maxOf(startY, event.y).toInt()
                )
                invalidate()
            }
            MotionEvent.ACTION_UP -> {
                val rect = selection
                onSelected(
                    rect?.takeIf { it.width() > 40 && it.height() > 40 }
                )
            }
        }
        return true
    }
}
