package com.dodocad.app.ui.components

import android.view.KeyEvent
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import com.dodocad.app.R
import com.dodocad.app.bridge.DimensionField
import com.dodocad.app.bridge.HudState
import com.dodocad.app.ui.theme.KeyShape
import com.dodocad.app.ui.theme.KeypadStyle
import com.dodocad.app.ui.theme.NumberStyle
import kotlinx.coroutines.delay

private val HudShape = RoundedCornerShape(13.dp)
private val BadgeShape = RoundedCornerShape(7.dp)
private val SelectionColor = Color(0xFF203B50)

/**
 * 좌표·스냅·선택 수·배율·측정값 표시줄. 전체가 한 버튼이며 누르면 치수 키패드를 연다.
 *
 * 좁은 도면에서는 상태를 좌표 아래 줄로 내린다. 넓어도 자리가 모자라면 X, Y, 배지 사이에서만 줄을 바꾼다.
 */
@Composable
fun PrecisionHud(hud: HudState, decimals: Int, onInput: () -> Unit, modifier: Modifier = Modifier) {
    val colors = MaterialTheme.colorScheme
    val hint = stringResource(if (hud.awaitingScale) R.string.scale_input else R.string.keypad)
    BoxWithConstraints(modifier) {
        val stacked = maxWidth <= 550.dp
        Column(
            modifier = Modifier
                .clip(HudShape)
                .background(BarColor.copy(alpha = 0.92f))
                .border(1.dp, BarOutline, HudShape)
                .clickable(onClickLabel = hint, role = Role.Button, onClick = onInput)
                .heightIn(min = 48.dp)
                .padding(horizontal = 10.dp, vertical = 6.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp, Alignment.CenterVertically),
        ) {
            hud.guide?.let {
                Text(
                    stringResource(it),
                    style = MaterialTheme.typography.labelMedium,
                    color = colors.primary,
                    maxLines = 1,
                )
            }
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(12.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
                itemVerticalAlignment = Alignment.CenterVertically,
            ) {
                Coordinate("X", hud.cursor?.x?.mm(decimals))
                Coordinate("Y", hud.cursor?.y?.mm(decimals)?.plus(" mm"))
                hud.measure?.let { Text(it, style = NumberStyle, color = colors.primary, maxLines = 1) }
                if (!stacked) StatusBadges(hud, wide = true)
            }
            if (stacked) StatusBadges(hud, wide = false)
        }
        HudAnnouncement(hud)
    }
}

@Composable
private fun Coordinate(axis: String, value: String?) {
    val mint = MaterialTheme.colorScheme.primary
    Text(
        buildAnnotatedString {
            withStyle(SpanStyle(color = mint)) { append(axis) }
            append(' ')
            append(value ?: "—")
        },
        style = NumberStyle,
        color = BarText,
        softWrap = false,
        maxLines = 1,
    )
}

/** 활성 스냅 하나, 선택한 객체 수, 배율. 보일 것이 없으면 자리를 차지하지 않는다. */
@Composable
private fun StatusBadges(hud: HudState, wide: Boolean) {
    val zoom = hud.zoomPxPerMm.zoomText()
    if (hud.snap == null && hud.selection.isEmpty() && zoom == null) return
    val colors = MaterialTheme.colorScheme
    FlowRow(
        horizontalArrangement = Arrangement.spacedBy(4.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
        itemVerticalAlignment = Alignment.CenterVertically,
    ) {
        hud.snap?.let { snap ->
            Row(
                Modifier.padding(horizontal = 7.dp, vertical = 3.dp),
                horizontalArrangement = Arrangement.spacedBy(5.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(Modifier.size(6.dp).background(Color(snap.color), CircleShape))
                BadgeText(stringResource(snap.badge), BarText)
            }
        }
        if (hud.selection.isNotEmpty()) {
            Box(Modifier.background(SelectionColor, BadgeShape).padding(horizontal = 7.dp, vertical = 3.dp)) {
                BadgeText(stringResource(R.string.hud_selected, hud.selection.size), colors.secondary)
            }
        }
        if (zoom != null) {
            // '1 mm = <0.1 px'처럼 읽히지 않게 아주 작은 배율은 짧은 형식으로 적는다.
            val format = if (wide && !zoom.startsWith('<')) R.string.hud_zoom_wide else R.string.hud_zoom
            Box(Modifier.padding(horizontal = 7.dp, vertical = 3.dp)) {
                BadgeText(stringResource(format, zoom), colors.onSurfaceVariant)
            }
        }
    }
}

@Composable
private fun BadgeText(text: String, color: Color) =
    Text(text, color = color, style = MaterialTheme.typography.labelMedium, softWrap = false, maxLines = 1)

/**
 * 단계와 선택 수가 바뀔 때만 읽는 보이지 않는 노드.
 *
 * 표시줄 버튼은 자식을 하나로 합쳐 읽으므로, 그 안에 두면 좌표가 변할 때마다 함께 읽힌다.
 */
@Composable
private fun HudAnnouncement(hud: HudState) {
    val count = hud.selection.size
    var selected by remember { mutableStateOf(false) }
    LaunchedEffect(count) { if (count > 0) selected = true }
    val selection = when {
        count > 0 -> stringResource(R.string.hud_selected, count)
        selected -> stringResource(R.string.hud_deselected)
        else -> null
    }
    val text = listOfNotNull(hud.guide?.let { stringResource(it) }, selection).joinToString(", ")
    if (text.isEmpty()) return
    Box(
        Modifier.size(1.dp).semantics {
            contentDescription = text
            liveRegion = LiveRegionMode.Polite
        },
    )
}

/**
 * 4열 치수 키패드. 값은 밖에서 관리해 접거나 탭을 바꿔도 초안이 남는다.
 *
 * @param onHardwareKey 값 표시줄에 초점이 있을 때 초점 이동보다 먼저 키를 받는다.
 */
@Composable
fun DimensionKeypad(
    state: KeypadState,
    invalid: Boolean,
    onKey: (Char) -> Unit,
    onField: (DimensionField) -> Unit,
    onHardwareKey: (KeyEvent) -> Boolean,
    modifier: Modifier = Modifier,
) {
    val colors = MaterialTheme.colorScheme
    val focus = remember { FocusRequester() }
    var focused by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { focus.requestFocus() }
    Column(modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (state.fields.size > 1) {
            Row(
                Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                for (field in state.fields) FieldTab(field, field == state.current) { onField(field) }
            }
        }
        Text(
            text = if (invalid) stringResource(R.string.input_check) else state.text.ifEmpty { "—" },
            modifier = Modifier
                .fillMaxWidth()
                .focusRequester(focus)
                .onFocusChanged { focused = it.isFocused }
                .onPreviewKeyEvent { onHardwareKey(it.nativeKeyEvent) }
                .focusable()
                .clip(KeyShape)
                .background(colors.surfaceContainerLowest)
                .border(1.dp, if (focused) colors.primary else Color.Transparent, KeyShape)
                .padding(12.dp)
                .semantics { liveRegion = LiveRegionMode.Polite },
            style = KeypadStyle,
            color = if (invalid) colors.error else colors.onSurface,
            maxLines = 1,
        )
        for (row in listOf("789⌫", "456⇥", "123-", "0.,↵")) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (key in row) {
                    val label = when (key) {
                        KeypadState.NEXT_FIELD -> "Tab"
                        KeypadState.ENTER -> "Enter"
                        '-' -> "−"
                        else -> key.toString()
                    }
                    val backspace = key == KeypadState.BACKSPACE
                    Key(
                        label,
                        Modifier.weight(1f),
                        description = if (backspace) stringResource(R.string.key_backspace) else label,
                        primary = key == KeypadState.ENTER,
                        repeat = backspace,
                    ) { onKey(key) }
                }
            }
        }
    }
}

@Composable
private fun FieldTab(field: DimensionField, selected: Boolean, onClick: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    Box(
        modifier = Modifier
            .clip(KeyShape)
            .background(if (selected) colors.primaryContainer else colors.surfaceContainer)
            .selectable(selected = selected, role = Role.Tab, onClick = onClick)
            .height(48.dp)
            .widthIn(min = 64.dp)
            .padding(horizontal = 12.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            stringResource(field.label),
            style = MaterialTheme.typography.labelMedium,
            color = if (selected) colors.onPrimaryContainer else colors.onSurfaceVariant,
        )
    }
}

@Composable
private fun Key(
    label: String,
    modifier: Modifier = Modifier,
    description: String = label,
    primary: Boolean = false,
    repeat: Boolean = false,
    onClick: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val interaction = remember { MutableInteractionSource() }
    val action by rememberUpdatedState(onClick)
    if (repeat) {
        val pressed by interaction.collectIsPressedAsState()
        LaunchedEffect(pressed) {
            if (!pressed) return@LaunchedEffect
            delay(REPEAT_DELAY_MS)
            while (true) {
                action()
                delay(REPEAT_INTERVAL_MS)
            }
        }
    }
    Box(
        modifier = modifier
            .height(48.dp)
            .clip(KeyShape)
            .background(if (primary) colors.primary else colors.surfaceContainerHigh)
            // 길게 눌러 반복한 뒤 손을 뗄 때 한 번 더 지워지지 않도록 길게 누르기를 따로 소비한다.
            .combinedClickable(
                interactionSource = interaction,
                indication = null,
                role = Role.Button,
                onLongClick = if (repeat) ({}) else null,
                onClick = onClick,
            )
            .semantics { contentDescription = description },
        contentAlignment = Alignment.Center,
    ) {
        Text(label, style = KeypadStyle, color = if (primary) colors.onPrimary else colors.onSurface, maxLines = 1)
    }
}

private const val REPEAT_DELAY_MS = 400L
private const val REPEAT_INTERVAL_MS = 60L
