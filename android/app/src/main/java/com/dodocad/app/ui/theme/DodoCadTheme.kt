package com.dodocad.app.ui.theme

import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

private val Colors = darkColorScheme(
    primary = Color(0xFF50E4CF),
    onPrimary = Color(0xFF07181B),
    primaryContainer = Color(0xFF163C40),
    onPrimaryContainer = Color(0xFF50E4CF),
    secondary = Color(0xFF71CEFF),
    onSecondary = Color(0xFF07181B),
    tertiary = Color(0xFFF1B971),
    onTertiary = Color(0xFF07181B),
    error = Color(0xFFFF808A),
    onError = Color(0xFF07181B),
    background = Color(0xFF0F141B),
    onBackground = Color(0xFFEEF5FF),
    surface = Color(0xFF161D27),
    onSurface = Color(0xFFEEF5FF),
    onSurfaceVariant = Color(0xFFB8C8D9),
    surfaceContainerLowest = Color(0xFF0F141B),
    surfaceContainerLow = Color(0xFF161D27),
    surfaceContainer = Color(0xFF192431),
    surfaceContainerHigh = Color(0xFF263447),
    surfaceContainerHighest = Color(0xFF263447),
    outline = Color(0xFF718399),
    outlineVariant = Color(0xFF2B394A),
)

private fun style(size: Int, line: Int, weight: Int) =
    TextStyle(fontSize = size.sp, lineHeight = line.sp, fontWeight = FontWeight(weight))

private val Type = Typography(
    titleMedium = style(16, 22, 600),
    bodyLarge = style(14, 20, 500),
    bodyMedium = style(14, 20, 500),
    labelLarge = style(14, 20, 500),
    labelMedium = style(12, 16, 600),
)

/** 숫자 폭이 변하지 않는 좌표·치수 서체. */
val NumberStyle = style(13, 18, 500).copy(fontFamily = FontFamily.Monospace, fontFeatureSettings = "tnum")

/** 키패드와 입력값. */
val KeypadStyle = style(18, 24, 600).copy(fontFeatureSettings = "tnum")

val PanelShape = RoundedCornerShape(16.dp)
val KeyShape = RoundedCornerShape(10.dp)

/** 도면 색을 지키기 위해 시스템 동적 색상을 쓰지 않는다. */
@Composable
fun DodoCadTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = Colors,
        typography = Type,
        shapes = Shapes(small = KeyShape, medium = PanelShape, large = PanelShape),
        content = content,
    )
}
