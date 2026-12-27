package com.dodocad.app.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.dodocad.app.R
import com.dodocad.app.bridge.CadTool
import com.dodocad.app.ui.theme.KeyShape
import com.dodocad.app.ui.theme.NumberStyle
import com.dodocad.app.viewmodel.CadUiState
import com.dodocad.app.viewmodel.ToolTab
import kotlin.math.max
import kotlin.math.roundToInt

private const val MAX_SLIDER_MM = 100f

/**
 * @param compact 높이가 480dp보다 낮은 가로 화면. 라벨을 아이콘 옆에 둔다.
 * @param showHeight 거짓이면 높이 슬라이더를 도면 위에 따로 띄운다.
 */
@Composable
fun BottomThumbToolbar(
    state: CadUiState,
    compact: Boolean,
    showHeight: Boolean,
    onTab: (ToolTab) -> Unit,
    onTool: (CadTool) -> Unit,
    onHeight: (Double) -> Unit,
    onHeightInput: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
        if (state.tab == ToolTab.Solid && showHeight && !compact) {
            HeightSlider(state.hud.heightMm, onHeight, onHeightInput, Modifier.widthIn(max = 560.dp).fillMaxWidth())
        }
        Row(
            modifier = Modifier.height(if (compact) 48.dp else 68.dp).horizontalScroll(rememberScrollState()),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            for (tool in state.tab.tools) {
                ToolButton(
                    icon = CadIcons.of(tool),
                    label = stringResource(tool.label),
                    selected = tool == state.hud.tool,
                    compact = compact,
                    role = Role.Button,
                    onClick = { onTool(tool) },
                )
            }
            if (state.tab == ToolTab.Solid && showHeight && compact) {
                HeightSlider(state.hud.heightMm, onHeight, onHeightInput, Modifier.width(280.dp))
            }
        }
        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
        Row(
            modifier = Modifier.widthIn(max = 560.dp).fillMaxWidth().height(if (compact) 48.dp else 56.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            for (tab in ToolTab.entries) {
                Box(Modifier.weight(1f).fillMaxHeight(), contentAlignment = Alignment.Center) {
                    ToolButton(
                        icon = CadIcons.of(tab),
                        label = stringResource(tab.label),
                        selected = tab == state.tab,
                        compact = compact,
                        role = Role.Tab,
                        onClick = { onTab(tab) },
                    )
                }
            }
        }
    }
}

@Composable
private fun ToolButton(
    icon: ImageVector,
    label: String,
    selected: Boolean,
    compact: Boolean,
    role: Role,
    onClick: () -> Unit,
) {
    val color = if (selected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant
    val view = remember { BringIntoViewRequester() }
    LaunchedEffect(selected) { if (selected) view.bringIntoView() }
    val modifier = Modifier
        .bringIntoViewRequester(view)
        .clip(KeyShape)
        .background(if (selected) MaterialTheme.colorScheme.primaryContainer else Color.Transparent)
        .selectable(selected = selected, role = role, onClick = onClick)
        .widthIn(min = 56.dp)
        .height(48.dp)
        .padding(horizontal = 6.dp)
    if (compact) {
        Row(modifier, Arrangement.spacedBy(6.dp, Alignment.CenterHorizontally), Alignment.CenterVertically) {
            Icon(icon, contentDescription = null, modifier = Modifier.size(20.dp), tint = color)
            Text(label, color = color, style = MaterialTheme.typography.labelMedium, maxLines = 1)
        }
    } else {
        Column(modifier, Arrangement.Center, Alignment.CenterHorizontally) {
            Icon(icon, contentDescription = null, modifier = Modifier.size(22.dp), tint = color)
            Text(label, color = color, style = MaterialTheme.typography.labelMedium, maxLines = 1)
        }
    }
}

// 네이티브 높이가 단일 원본이라 값을 직접 넘기는 오버로드가 맞다. SliderState로 옮기면 상태가 둘이 된다.
@Suppress("DEPRECATION")
@Composable
internal fun HeightSlider(
    heightMm: Double,
    onChange: (Double) -> Unit,
    onInput: () -> Unit,
    modifier: Modifier = Modifier,
) {
    // 드래그 중에는 네이티브 응답을 기다리지 않고 손가락 위치를 따른다.
    var dragging by remember { mutableStateOf<Float?>(null) }
    val shown = dragging?.toDouble() ?: heightMm
    val label = stringResource(R.string.height_value, shown.mm())
    Row(modifier.height(48.dp).padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically) {
        Slider(
            value = shown.toFloat(),
            onValueChange = {
                val mm = max(1, it.roundToInt()).toFloat()
                if (mm != dragging) {
                    dragging = mm
                    onChange(mm.toDouble())
                }
            },
            onValueChangeFinished = { dragging = null },
            modifier = Modifier.weight(1f).semantics { contentDescription = label },
            valueRange = 1f..max(MAX_SLIDER_MM, heightMm.toFloat()),
        )
        Box(
            modifier = Modifier.height(48.dp).clip(KeyShape).clickable(onClick = onInput).padding(horizontal = 12.dp),
            contentAlignment = Alignment.Center,
        ) {
            Text(label, style = NumberStyle, color = MaterialTheme.colorScheme.onSurface)
        }
    }
}
