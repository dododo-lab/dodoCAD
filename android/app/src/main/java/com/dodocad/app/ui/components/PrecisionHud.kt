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
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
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
import androidx.compose.ui.unit.dp
import com.dodocad.app.R
import com.dodocad.app.bridge.DimensionField
import com.dodocad.app.bridge.HudState
import com.dodocad.app.ui.theme.KeyShape
import com.dodocad.app.ui.theme.KeypadStyle
import com.dodocad.app.ui.theme.NumberStyle
import kotlinx.coroutines.delay

/** 좌표·스냅·측정값 표시줄. 누르면 치수 키패드를 연다. */
@Composable
fun PrecisionHud(hud: HudState, decimals: Int, onInput: () -> Unit, modifier: Modifier = Modifier) {
    val colors = MaterialTheme.colorScheme
    val hint = stringResource(if (hud.awaitingScale) R.string.scale_input else R.string.keypad)
    Row(
        modifier = modifier
            .clip(KeyShape)
            .background(colors.surface.copy(alpha = 0.92f))
            .border(1.dp, colors.outlineVariant, KeyShape)
            .clickable(onClickLabel = hint, onClick = onInput)
            .heightIn(min = 48.dp)
            .padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Column(verticalArrangement = Arrangement.Center) {
            // 단계가 바뀔 때만 읽히도록 계속 변하는 좌표와 노드를 나눈다.
            hud.guide?.let {
                Text(
                    stringResource(it),
                    modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                    style = MaterialTheme.typography.labelMedium,
                    color = colors.primary,
                    maxLines = 1,
                )
            }
            val cursor = hud.cursor
            Text(
                text = if (cursor == null) "X —  Y —" else "X ${cursor.x.mm(decimals)}  Y ${cursor.y.mm(decimals)} mm",
                style = NumberStyle,
                color = colors.onSurface,
                maxLines = 2,
            )
        }
        hud.measure?.let { Text(it, style = NumberStyle, color = colors.primary, maxLines = 1) }
    }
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
