package app.shortcutai.android

import androidx.compose.ui.graphics.Color

/** Obsidian + amber design tokens shared with the desktop app. */
object Palette {
    val Background = Color(0xFF0A0A0B)
    val Elevated = Color(0xFF121214)
    val Raised = Color(0xFF17171A)
    val Hover = Color(0xFF1E1E22)
    val Border = Color(0xFF26262B)
    val Text = Color(0xFFEDEDEF)
    val TextSecondary = Color(0xFFA1A1AA)
    val TextTertiary = Color(0xFF8B8B96)
    val Accent = Color(0xFFF5A524)
    val AccentHover = Color(0xFFFFC766)
    val Success = Color(0xFF3DD68C)
    val Danger = Color(0xFFFF5C5C)

    // android.graphics.Color ints for the overlay views in BubbleService.
    val BackgroundInt = 0xFF0A0A0B.toInt()
    val ElevatedInt = 0xFF121214.toInt()
    val RaisedInt = 0xFF17171A.toInt()
    val BorderInt = 0xFF26262B.toInt()
    val TextInt = 0xFFEDEDEF.toInt()
    val TextTertiaryInt = 0xFF8B8B96.toInt()
    val AccentInt = 0xFFF5A524.toInt()
    val AccentHoverInt = 0xFFFFC766.toInt()
}
