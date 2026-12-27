package com.dodocad.app.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.dodocad.app.R
import com.dodocad.app.bridge.CadError
import com.dodocad.app.bridge.SelectionSummary
import com.dodocad.app.ui.theme.KeyShape
import com.dodocad.app.viewmodel.ArrayCheck
import com.dodocad.app.viewmodel.ArrayDraft
import com.dodocad.app.viewmodel.ArrayField
import com.dodocad.app.viewmodel.ArrayRequest

private val ArrayDraftSaver = listSaver<ArrayDraft, String>(save = { it.save() }, restore = ArrayDraft::restore)

/**
 * 현재 선택을 한 세트로 보고 행·열 또는 원 위에 복사한다.
 *
 * @param error 네이티브가 거부한 이유. 입력은 그대로 둔다.
 */
@Composable
fun ArrayDialog(
    summary: SelectionSummary,
    busy: Boolean,
    error: CadError?,
    onApply: (ArrayRequest) -> Unit,
    onEdit: () -> Unit,
    onClose: () -> Unit,
) {
    var draft by rememberSaveable(stateSaver = ArrayDraftSaver) { mutableStateOf(ArrayDraft()) }
    val check = draft.check(summary.count, summary.bounds)
    val invalid = check as? ArrayCheck.Invalid
    fun change(next: ArrayDraft) {
        if (busy) return
        draft = next
        onEdit()
    }
    CadDialog(
        title = stringResource(R.string.array_title),
        confirm = stringResource(R.string.settings_apply),
        confirmEnabled = !busy && check is ArrayCheck.Ready,
        maxWidth = 480.dp,
        container = BarColor,
        onConfirm = { if (check is ArrayCheck.Ready) onApply(check.request) },
        onCancel = onClose,
    ) {
        Row(Modifier.fillMaxWidth().selectableGroup(), Arrangement.spacedBy(4.dp)) {
            for ((polar, label) in listOf(false to R.string.array_rectangular, true to R.string.array_polar)) {
                ArrayTab(stringResource(label), draft.polar == polar, Modifier.weight(1f)) {
                    change(draft.copy(polar = polar))
                }
            }
        }
        for (field in draft.fields) {
            DialogField(
                value = draft.text(field, summary.bounds),
                onValueChange = { change(draft.type(field, it)) },
                label = stringResource(field.label),
                error = invalid?.takeIf { it.field == field }?.let { stringResource(it.reason) },
                keyboard = when (field) {
                    ArrayField.Rows, ArrayField.Cols, ArrayField.Count -> KeyboardType.Number
                    // 숫자 키보드에는 음수 부호가 없는 경우가 많다.
                    else -> KeyboardType.Text
                },
            )
        }
        if (draft.polar) {
            Row(
                Modifier
                    .fillMaxWidth()
                    .focusFrame(KeyShape)
                    .clip(KeyShape)
                    .toggleable(draft.rotateItems, role = Role.Switch) { change(draft.copy(rotateItems = it)) }
                    .heightIn(min = 48.dp)
                    .padding(horizontal = 4.dp),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    stringResource(R.string.array_rotate_items),
                    Modifier.weight(1f),
                    color = BarText,
                    style = MaterialTheme.typography.bodyMedium,
                )
                Switch(checked = draft.rotateItems, onCheckedChange = null)
            }
        }
        if (check is ArrayCheck.Ready) {
            val sets = when (val request = check.request) {
                is ArrayRequest.Rectangular -> "${request.rows} × ${request.cols}"
                is ArrayRequest.Polar -> request.count.toString()
            }
            Text(
                stringResource(R.string.array_summary, sets, check.total, check.added),
                Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                color = MaterialTheme.colorScheme.secondary,
                style = MaterialTheme.typography.bodyMedium,
            )
        }
        DialogError(invalid?.takeIf { it.field == null }?.let { stringResource(it.reason) } ?: error?.message)
    }
}

@Composable
private fun ArrayTab(label: String, selected: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    Box(
        modifier
            .focusFrame(KeyShape)
            .clip(KeyShape)
            .background(if (selected) colors.primaryContainer else Color.Transparent)
            .selectable(selected = selected, role = Role.Tab, onClick = onClick)
            .heightIn(min = 48.dp)
            .padding(horizontal = 8.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            label,
            color = if (selected) colors.onPrimaryContainer else BarText,
            style = MaterialTheme.typography.bodyMedium,
            textAlign = TextAlign.Center,
        )
    }
}
