package com.dodocad.app.ui.components

import androidx.annotation.StringRes
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.dodocad.app.R
import com.dodocad.app.bridge.SolidSummary
import com.dodocad.app.bridge.ViewPreset
import com.dodocad.app.ui.theme.KeyShape
import com.dodocad.app.ui.theme.PanelShape

private val SizeStyle =
    TextStyle(fontSize = 16.sp, lineHeight = 22.sp, fontWeight = FontWeight.SemiBold, fontFeatureSettings = "tnum")
private val DetailStyle = TextStyle(fontSize = 14.sp, lineHeight = 20.sp, fontFeatureSettings = "tnum")

@get:StringRes
private val ViewPreset.label: Int
    get() = when (this) {
        ViewPreset.Iso -> R.string.view_iso
        ViewPreset.Top -> R.string.view_top
        ViewPreset.Front -> R.string.view_front
        ViewPreset.Right -> R.string.view_right
    }

/** 3D 화면의 배치. 도면 영역을 실제로 잰 크기로만 정한다. */
enum class SolidLayout {
    /** 시점 칩을 하단 가운데, 높이 막대를 그 아래에 둔다. */
    Stacked,

    /** 낮고 넓은 화면. 시점 칩과 높이 막대를 하단 좌우로 나눈다. */
    Split,

    /** 더 낮은 화면. 시점 칩을 요약과 맞춤 사이로 올려 알림 자리를 남긴다. */
    TopRow,
    ;

    companion object {
        fun of(width: Dp, height: Dp): SolidLayout = when {
            width < 510.dp || height >= 350.dp -> Stacked
            height < 200.dp -> TopRow
            else -> Split
        }

        /** 카드를 요약 버튼으로 접을 만큼 낮은지. */
        fun collapses(height: Dp): Boolean = height < 240.dp
    }
}

/**
 * 3D 도면 위의 조작. 위·가운데·아래를 한 열로 쌓아 어떤 크기에서도 서로 겹치지 않는다.
 *
 * @param preset 강조할 시점. 자유롭게 돌린 뒤에는 `null`이다.
 * @param fit 오른쪽 위의 맞춤 버튼.
 * @param height 높이 막대. 하단 도구 막대에 이미 있는 배치에서는 `null`이다.
 * @param snackbar 카드 아래에 보일 알림.
 */
@Composable
fun SolidControls(
    summary: SolidSummary?,
    preset: ViewPreset?,
    onPreset: (ViewPreset) -> Unit,
    fit: @Composable () -> Unit,
    height: (@Composable () -> Unit)?,
    snackbar: @Composable () -> Unit,
    modifier: Modifier = Modifier,
) {
    BoxWithConstraints(modifier.fillMaxSize()) {
        val layout = SolidLayout.of(maxWidth, maxHeight)
        val views = @Composable { m: Modifier -> ViewPresetBar(preset, enabled = summary != null, onPreset, m) }
        val room = maxWidth - 56.dp - if (layout == SolidLayout.TopRow) VIEW_BAR_WIDTH else 0.dp
        val collapsed = SolidLayout.collapses(maxHeight)
        Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally) {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.Top) {
                Box(Modifier.weight(1f)) { SolidSummaryCard(summary, room, collapsed) }
                if (layout == SolidLayout.TopRow) views(Modifier)
                fit()
            }
            Box(Modifier.weight(1f).fillMaxWidth(), Alignment.TopCenter) { snackbar() }
            when (layout) {
                SolidLayout.Stacked -> {
                    views(Modifier)
                    height?.let { Box(Modifier.widthIn(max = HEIGHT_BAR_WIDTH)) { it() } }
                }

                SolidLayout.Split -> Row(
                    Modifier.fillMaxWidth(),
                    if (height == null) Arrangement.Center else Arrangement.SpaceBetween,
                    Alignment.CenterVertically,
                ) {
                    views(Modifier)
                    height?.let {
                        Box(Modifier.padding(start = 8.dp).weight(1f, fill = false).widthIn(max = HEIGHT_BAR_WIDTH)) { it() }
                    }
                }

                SolidLayout.TopRow -> height?.let { Box(Modifier.widthIn(max = HEIGHT_BAR_WIDTH)) { it() } }
            }
        }
    }
}

private val HEIGHT_BAR_WIDTH = 480.dp

/** 칩 네 개와 체크 표시가 차지하는 너비에 간격을 더한 값. */
private val VIEW_BAR_WIDTH = 296.dp

/** 도면 위에 뜨는 판. 시점 칩, 요약 카드와 높이 막대가 함께 쓴다. */
@Composable
fun FloatingSurface(modifier: Modifier = Modifier, content: @Composable () -> Unit) = Surface(
    modifier,
    shape = PanelShape,
    color = MaterialTheme.colorScheme.surface.copy(alpha = 0.92f),
    border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
    content = content,
)

/** 치수와 체적. 한 줄에 다 들어가지 않거나 화면이 낮으면 버튼으로 접고 팝업에서 모두 보인다. */
@Composable
private fun SolidSummaryCard(summary: SolidSummary?, room: Dp, collapsed: Boolean) {
    val lines = summary?.lines()
    val measurer = rememberTextMeasurer()
    val fits = lines == null || with(LocalDensity.current) {
        val widest = maxOf(
            measurer.measure(lines.first, SizeStyle, softWrap = false).size.width,
            measurer.measure(lines.second, DetailStyle, softWrap = false).size.width,
        )
        widest.toDp() + 26.dp <= room
    }
    if (lines == null) {
        FloatingSurface {
            Text(
                stringResource(R.string.solid_empty),
                Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                style = DetailStyle,
            )
        }
    } else if (fits && !collapsed) {
        FloatingSurface { SummaryLines(lines) }
    } else {
        var open by remember { mutableStateOf(false) }
        Box {
            FloatingSurface {
                Row(
                    Modifier
                        .focusFrame(PanelShape)
                        .clickable(role = Role.DropdownList) { open = true }
                        .heightIn(min = 48.dp)
                        .padding(horizontal = 12.dp),
                    Arrangement.spacedBy(4.dp),
                    Alignment.CenterVertically,
                ) {
                    Text(stringResource(R.string.solid_summary), style = DetailStyle)
                    Text("▾", color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
            }
            DropdownMenu(open, onDismissRequest = { open = false }) { SummaryLines(lines) }
        }
    }
}

@Composable
private fun SolidSummary.lines(): Pair<String, String> =
    stringResource(R.string.solid_size, widthMm.areaMm(), depthMm.areaMm(), heightMm.areaMm()) to
        stringResource(R.string.solid_volume, volumeText(), triangleCount)

@Composable
private fun SummaryLines(lines: Pair<String, String>) =
    Column(Modifier.semantics(mergeDescendants = true) {}.padding(horizontal = 12.dp, vertical = 8.dp)) {
        Text(lines.first, color = MaterialTheme.colorScheme.onSurface, style = SizeStyle)
        Text(lines.second, color = MaterialTheme.colorScheme.onSurfaceVariant, style = DetailStyle)
    }

/** 표준 시점. 좁으면 가로로 밀어 보고, 모델이 없으면 누를 수 없다. */
@Composable
private fun ViewPresetBar(current: ViewPreset?, enabled: Boolean, onSelect: (ViewPreset) -> Unit, modifier: Modifier) {
    val colors = MaterialTheme.colorScheme
    FloatingSurface(modifier) {
        Row(
            Modifier
                .horizontalScroll(rememberScrollState())
                .selectableGroup()
                .alpha(if (enabled) 1f else 0.45f),
        ) {
            for (preset in ViewPreset.entries) {
                val selected = enabled && preset == current
                val content = if (selected) colors.onPrimaryContainer else colors.onSurface
                val description = stringResource(R.string.view_preset, stringResource(preset.label))
                Row(
                    Modifier
                        .focusFrame(KeyShape)
                        .clip(KeyShape)
                        .background(if (selected) colors.primaryContainer else Color.Transparent)
                        .selectable(selected, enabled = enabled, role = Role.RadioButton) { onSelect(preset) }
                        .semantics { contentDescription = description }
                        .heightIn(min = 48.dp)
                        .widthIn(min = 56.dp)
                        .padding(horizontal = 12.dp),
                    Arrangement.spacedBy(4.dp, Alignment.CenterHorizontally),
                    Alignment.CenterVertically,
                ) {
                    if (selected) Icon(CadIcons.Check, contentDescription = null, Modifier.size(16.dp), tint = content)
                    Text(stringResource(preset.label), color = content, style = DetailStyle, maxLines = 1)
                }
            }
        }
    }
}
