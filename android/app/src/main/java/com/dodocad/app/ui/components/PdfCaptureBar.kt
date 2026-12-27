package com.dodocad.app.ui.components

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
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
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.isTraversalGroup
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.dodocad.app.R
import com.dodocad.app.bridge.HudState
import com.dodocad.app.ui.theme.KeyShape

private val BarColor = Color(0xFF162630)
private val BarOutline = Color(0xFF386063)
private val BarText = Color(0xFFE8F6FF)
private val OnMint = Color(0xFF092126)
private val BarShape = RoundedCornerShape(14.dp)

/**
 * PDF 영역을 지정하는 동안 도면 위쪽에 띄우는 막대.
 *
 * 좁은 도면에서는 치수와 버튼을 두 줄로 나누고, 글씨가 커서 넘치면 버튼 단위로 줄을 바꾼다.
 *
 * @param busy 파일을 쓰는 중이면 참. 버튼을 잠근다.
 */
@Composable
fun PdfCaptureBar(
    hud: HudState,
    busy: Boolean,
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
        val twoLines = maxWidth <= 550.dp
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
                maxItemsInEachRow = if (twoLines) 1 else Int.MAX_VALUE,
            ) {
                Text(
                    status,
                    Modifier
                        .padding(horizontal = 8.dp, vertical = 6.dp)
                        // 끄는 동안 계속 변하는 치수는 읽지 않는다.
                        .semantics { if (draft == null) liveRegion = LiveRegionMode.Polite },
                    style = MaterialTheme.typography.bodyMedium,
                )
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
                            ButtonDefaults.buttonColors(MaterialTheme.colorScheme.surfaceContainerHigh, BarText),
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
