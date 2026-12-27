package com.dodocad.app.ui.components

import androidx.annotation.StringRes
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonColors
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.isTraversalGroup
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.dodocad.app.R
import com.dodocad.app.bridge.HudState
import com.dodocad.app.ui.theme.KeyShape
import com.dodocad.app.viewmodel.PdfColorMode
import com.dodocad.app.viewmodel.PdfQuickOptions

/** 도면 위에 띄우는 캡처 막대와 정밀 HUD가 함께 쓰는 색. */
internal val BarColor = Color(0xFF162630)
internal val BarOutline = Color(0xFF386063)
internal val BarText = Color(0xFFE8F6FF)
private val OnMint = Color(0xFF092126)
private val RetryColor = Color(0xFF2A4050)
private val ChipColor = Color(0xFF102029)
private val ChipOutline = Color(0xFF416267)
private val BarShape = RoundedCornerShape(14.dp)

/** 이번 출력 옵션을 한 단계씩 바꾸는 동작. */
class PdfOptionActions(val orientation: () -> Unit, val frame: () -> Unit, val color: () -> Unit)

/**
 * PDF 영역을 지정하는 동안 도면 위쪽에 띄우는 막대.
 *
 * 좁은 도면에서는 치수·옵션·버튼을 세 줄로 나누고, 글씨가 커서 넘치면 칩과 버튼 단위로 줄을 바꾼다.
 *
 * @param options 이번 출력에만 쓰는 옵션. 영역을 확정한 뒤에만 보인다.
 * @param busy 파일을 쓰는 중이면 참. 버튼을 잠근다.
 */
@Composable
fun PdfCaptureBar(
    hud: HudState,
    options: PdfQuickOptions?,
    busy: Boolean,
    onOption: PdfOptionActions,
    onSave: () -> Unit,
    onRetry: () -> Unit,
    onCancel: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val region = hud.pdfRegion
    val draft = hud.pdfDraftSize
    val title = stringResource(R.string.tool_pdf_area)
    val status = when {
        region != null -> stringResource(R.string.pdf_area_size, region.widthMm.areaMm(), region.heightMm.areaMm())
        draft != null -> stringResource(R.string.pdf_area_size, draft.widthMm.areaMm(), draft.heightMm.areaMm())
        hud.pending -> stringResource(R.string.pdf_area_second)
        else -> stringResource(R.string.pdf_area_first)
    }
    val saveFocus = remember { FocusRequester() }
    val confirmed = region != null
    LaunchedEffect(confirmed) { if (confirmed) saveFocus.requestFocus() }

    BoxWithConstraints(modifier.fillMaxWidth(), contentAlignment = Alignment.TopCenter) {
        val stacked = maxWidth <= 550.dp
        Surface(
            Modifier.semantics {
                paneTitle = title
                isTraversalGroup = true
            },
            shape = BarShape,
            color = BarColor,
            contentColor = BarText,
            border = BorderStroke(1.dp, BarOutline),
        ) {
            FlowRow(
                Modifier.padding(horizontal = 8.dp, vertical = 4.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
                itemVerticalAlignment = Alignment.CenterVertically,
                maxItemsInEachRow = if (stacked) 1 else Int.MAX_VALUE,
            ) {
                Text(
                    status,
                    Modifier
                        .padding(horizontal = 8.dp, vertical = 6.dp)
                        // 끄는 동안 계속 변하는 치수는 읽지 않는다.
                        .semantics { if (draft == null) liveRegion = LiveRegionMode.Polite },
                    style = MaterialTheme.typography.bodyMedium,
                )
                if (confirmed && options != null) OptionChips(options, !busy, onOption)
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                    itemVerticalAlignment = Alignment.CenterVertically,
                ) {
                    if (confirmed) {
                        BarAction(
                            stringResource(R.string.pdf_area_save),
                            ButtonDefaults.buttonColors(MaterialTheme.colorScheme.primary, OnMint),
                            !busy,
                            onSave,
                            Modifier.focusRequester(saveFocus),
                        )
                        BarAction(
                            stringResource(R.string.pdf_area_retry),
                            ButtonDefaults.buttonColors(RetryColor, BarText),
                            !busy,
                            onRetry,
                        )
                    }
                    BarAction(
                        stringResource(R.string.cancel),
                        ButtonDefaults.textButtonColors(contentColor = BarText),
                        !busy,
                        onCancel,
                    )
                }
            }
        }
    }
}

@Composable
private fun OptionChips(options: PdfQuickOptions, enabled: Boolean, onOption: PdfOptionActions) {
    val group = stringResource(R.string.pdf_options_group)
    FlowRow(
        Modifier.semantics {
            contentDescription = group
            isTraversalGroup = true
        },
        horizontalArrangement = Arrangement.spacedBy(4.dp, Alignment.CenterHorizontally),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        OptionChip(
            R.string.pdf_option_orientation,
            options.orientation.chip,
            options.orientation.state,
            enabled,
            onOption.orientation,
        )
        OptionChip(
            R.string.pdf_option_frame,
            if (options.showFrame) R.string.pdf_chip_frame else R.string.pdf_chip_no_frame,
            if (options.showFrame) R.string.pdf_state_frame else R.string.pdf_state_no_frame,
            enabled,
            onOption.frame,
        )
        val color =
            if (options.colorMode == PdfColorMode.Color) R.string.pdf_chip_color else R.string.pdf_chip_monochrome
        OptionChip(R.string.pdf_option_color, color, color, enabled, onOption.color)
    }
}

/** 누를 때마다 다음 값으로 넘어가는 48dp 칩. 화면 읽기는 문구 대신 항목 이름과 상태를 읽는다. */
@Composable
private fun OptionChip(
    @StringRes name: Int,
    @StringRes label: Int,
    @StringRes state: Int,
    enabled: Boolean,
    onClick: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val description = stringResource(name)
    val current = stringResource(state)
    var focused by remember { mutableStateOf(false) }
    Row(
        Modifier
            .alpha(if (enabled) 1f else 0.45f)
            .onFocusChanged { focused = it.isFocused }
            .clip(KeyShape)
            .background(ChipColor)
            .border(if (focused) 2.dp else 1.dp, if (focused) colors.secondary else ChipOutline, KeyShape)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .semantics {
                contentDescription = description
                stateDescription = current
            }
            .heightIn(min = 48.dp)
            .widthIn(min = 48.dp)
            .padding(horizontal = 10.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp, Alignment.CenterHorizontally),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        val style = MaterialTheme.typography.bodyMedium.copy(fontSize = 13.sp)
        Text(stringResource(label), Modifier.clearAndSetSemantics {}, BarText, style = style, softWrap = false, maxLines = 1)
        Text("›", Modifier.clearAndSetSemantics {}, colors.primary, style = style, softWrap = false, maxLines = 1)
    }
}

/** 문구를 나누지 않는 48dp 버튼. 키보드 초점은 굵은 시안 테두리로 보인다. */
@Composable
private fun BarAction(
    label: String,
    colors: ButtonColors,
    enabled: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    var focused by remember { mutableStateOf(false) }
    Button(
        onClick = onClick,
        modifier = modifier
            .onFocusChanged { focused = it.isFocused }
            .then(if (focused) Modifier.border(2.dp, MaterialTheme.colorScheme.secondary, KeyShape) else Modifier)
            .heightIn(min = 48.dp)
            .widthIn(min = 48.dp),
        enabled = enabled,
        shape = KeyShape,
        colors = colors,
        contentPadding = PaddingValues(horizontal = 12.dp),
    ) {
        Text(label, softWrap = false, maxLines = 1)
    }
}
