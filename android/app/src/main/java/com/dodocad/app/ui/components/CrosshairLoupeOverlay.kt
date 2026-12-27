package com.dodocad.app.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.layout
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.dodocad.app.R
import com.dodocad.app.bridge.HudState
import com.dodocad.app.ui.theme.KeyShape
import com.dodocad.app.ui.theme.NumberStyle
import kotlin.math.roundToInt

/**
 * 십자선과 루페에 붙는 글자 배지.
 *
 * 십자선·마커·루페 확대 화면은 네이티브가 같은 프레임에 그린다. 여기서는 네이티브가 알려 준 Surface 픽셀
 * 좌표를 그대로 쓰며 손가락 오프셋이나 인셋을 다시 적용하지 않는다.
 */
@Composable
fun CrosshairLoupeOverlay(hud: HudState, decimals: Int, onBadge: () -> Unit, modifier: Modifier = Modifier) {
    if (hud.solid) return
    Box(modifier) {
        val snap = hud.snap
        val cursor = hud.cursor
        if (snap != null && cursor != null) {
            val name = stringResource(snap.label)
            // 16dp 마커의 위쪽 12dp.
            Badge(name, Color(snap.color), Modifier.centerAt(cursor.xPx, cursor.yPx, dy = (-30).dp))
        }
        hud.loupe?.let { loupe ->
            if (cursor != null) {
                Badge(
                    "${cursor.x.mm(decimals)}, ${cursor.y.mm(decimals)}",
                    MaterialTheme.colorScheme.onSurface,
                    Modifier.centerAt(loupe.xPx, loupe.yPx + loupe.radiusPx, dy = 14.dp),
                )
            }
        }
        hud.badge?.let { badge ->
            Box(
                modifier = Modifier
                    .centerAt(badge.xPx, badge.yPx)
                    .height(48.dp)
                    .clickable(onClickLabel = stringResource(if (hud.awaitingScale) R.string.scale_input else R.string.keypad), onClick = onBadge),
                contentAlignment = Alignment.Center,
            ) {
                val text = when {
                    !hud.awaitingScale -> "${badge.length.mm()}  ${badge.angle.mm()}°"
                    hud.dimensionValue != null -> "× ${hud.dimensionValue}"
                    else -> stringResource(R.string.scale_badge)
                }
                Badge(text, MaterialTheme.colorScheme.primary)
            }
        }
    }
}

@Composable
private fun Badge(text: String, color: Color, modifier: Modifier = Modifier) {
    Text(
        text = text,
        modifier = modifier
            .clip(KeyShape)
            .background(MaterialTheme.colorScheme.surfaceContainerLowest.copy(alpha = 0.9f))
            .padding(horizontal = 8.dp, vertical = 2.dp),
        color = color,
        style = NumberStyle,
        maxLines = 1,
    )
}

/** 중심을 픽셀 좌표에 맞추되 부모 밖으로 나가지 않게 한다. */
private fun Modifier.centerAt(xPx: Float, yPx: Float, dy: Dp = 0.dp): Modifier = layout { measurable, constraints ->
    val placeable = measurable.measure(constraints.copy(minWidth = 0, minHeight = 0))
    layout(constraints.maxWidth, constraints.maxHeight) {
        val x = (xPx - placeable.width / 2f).roundToInt()
        val y = (yPx + dy.toPx() - placeable.height / 2f).roundToInt()
        placeable.place(
            x.coerceIn(0, (constraints.maxWidth - placeable.width).coerceAtLeast(0)),
            y.coerceIn(0, (constraints.maxHeight - placeable.height).coerceAtLeast(0)),
        )
    }
}
