package com.dodocad.app.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconToggleButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.dodocad.app.R
import com.dodocad.app.bridge.CadError
import com.dodocad.app.bridge.CadTool
import com.dodocad.app.bridge.LayerInfo
import com.dodocad.app.bridge.LayerProperty
import com.dodocad.app.bridge.LayerState
import com.dodocad.app.ui.theme.KeyShape
import java.util.Locale

/** 새 레이어에 고를 수 있는 색과 이름. 디자인 시스템의 기본 레이어 8종과 같다. */
private val PALETTE = listOf(
    0xDCEAFA to R.string.color_outline,
    0x71CEFF to R.string.color_holes,
    0xF1B971 to R.string.color_center,
    0x50E4CF to R.string.color_dimension,
    0xACBBD0 to R.string.color_hidden,
    0xC19AFF to R.string.color_auxiliary,
    0xEB96CF to R.string.color_hatch,
    0xFFF28C to R.string.color_note,
)
private const val PALETTE_COLUMNS = 4

private fun hex(rgb: Int): String = String.format(Locale.ROOT, "#%06X", rgb)

/** 레이어 시트가 요청하는 동작. 추가는 실패 이유를 돌려받아 입력창에 보여 준다. */
class LayerActions(
    val change: (Long, LayerProperty, Boolean) -> Unit,
    val add: (name: String, colorHex: String, onResult: (CadError?) -> Unit) -> Unit,
    val delete: (Long) -> Unit,
)

/** 색상·이름·표시·잠금·삭제. 행을 누르면 그릴 레이어로 지정한다. */
@Composable
fun LayerSheet(state: LayerState, actions: LayerActions, modifier: Modifier = Modifier) {
    var adding by rememberSaveable { mutableStateOf(false) }
    var deleting by rememberSaveable { mutableStateOf<Long?>(null) }
    LazyColumn(modifier.fillMaxWidth().padding(horizontal = 8.dp)) {
        item {
            TextButton(onClick = { adding = true }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
                Icon(CadIcons.Add, contentDescription = null, modifier = Modifier.size(20.dp))
                Text(stringResource(R.string.layer_add), Modifier.padding(start = 8.dp))
            }
        }
        items(state.layers, key = LayerInfo::id) { layer ->
            LayerRow(
                layer,
                active = layer.id == state.activeId,
                last = state.layers.size == 1,
                onDelete = { deleting = layer.id },
            ) { property, value -> actions.change(layer.id, property, value) }
        }
    }
    if (adding) AddLayerDialog(actions.add) { adding = false }

    val layer = state.layers.firstOrNull { it.id == deleting }
    val target = layer?.let { state.deletionTarget(it.id) }
    if (layer != null && target != null) {
        AlertDialog(
            onDismissRequest = { deleting = null },
            title = { Text(stringResource(R.string.layer_delete, layer.name)) },
            text = { Text(stringResource(R.string.layer_delete_message, layer.name, target.name)) },
            confirmButton = {
                TextButton(
                    onClick = {
                        deleting = null
                        actions.delete(layer.id)
                    },
                ) { Text(stringResource(R.string.tool_delete), color = MaterialTheme.colorScheme.error) }
            },
            dismissButton = { TextButton(onClick = { deleting = null }) { Text(stringResource(R.string.cancel)) } },
        )
    }
}

@Composable
private fun AddLayerDialog(onAdd: (String, String, (CadError?) -> Unit) -> Unit, onClose: () -> Unit) {
    var name by rememberSaveable { mutableStateOf("") }
    var color by rememberSaveable { mutableIntStateOf(PALETTE.first().first) }
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    val focus = remember { FocusRequester() }
    CadDialog(
        title = stringResource(R.string.layer_add),
        confirm = stringResource(R.string.add),
        confirmEnabled = !busy,
        onConfirm = {
            busy = true
            onAdd(name, hex(color)) {
                busy = false
                error = it?.message
                if (it == null) onClose()
            }
        },
        onCancel = onClose,
    ) {
        DialogField(
            value = name,
            onValueChange = {
                name = it
                error = null
            },
            label = stringResource(R.string.layer_name),
            error = error,
            modifier = Modifier.focusRequester(focus),
        )
        Text(stringResource(R.string.layer_color), style = MaterialTheme.typography.labelMedium)
        Column(Modifier.selectableGroup(), Arrangement.spacedBy(8.dp)) {
            for (row in PALETTE.chunked(PALETTE_COLUMNS)) {
                Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
                    for ((rgb, label) in row) Swatch(rgb, stringResource(label), rgb == color) { color = rgb }
                }
            }
        }
    }
    LaunchedEffect(Unit) { focus.requestFocus() }
}

@Composable
private fun Swatch(rgb: Int, name: String, selected: Boolean, onClick: () -> Unit) {
    val description = "$name ${hex(rgb)}"
    Box(
        modifier = Modifier
            .size(48.dp)
            .clip(KeyShape)
            .border(2.dp, if (selected) MaterialTheme.colorScheme.onSurface else Color.Transparent, KeyShape)
            .selectable(selected = selected, role = Role.RadioButton, onClick = onClick)
            .semantics { contentDescription = description }
            .padding(6.dp)
            .background(Color(0xFF000000 or rgb.toLong()), CircleShape),
        contentAlignment = Alignment.Center,
    ) {
        if (selected) {
            Icon(
                CadIcons.Check,
                contentDescription = null,
                modifier = Modifier.size(22.dp),
                tint = MaterialTheme.colorScheme.onPrimary,
            )
        }
    }
}

@Composable
private fun LayerRow(
    layer: LayerInfo,
    active: Boolean,
    last: Boolean,
    onDelete: () -> Unit,
    onChange: (LayerProperty, Boolean) -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val activate = stringResource(R.string.layer_activate, layer.name)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .clip(KeyShape)
            .background(if (active) colors.primaryContainer else Color.Transparent)
            .padding(start = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Row(
            modifier = Modifier
                .weight(1f)
                .heightIn(min = 48.dp)
                .selectable(selected = active, role = Role.RadioButton) { onChange(LayerProperty.Active, true) }
                .semantics { contentDescription = activate },
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Box(Modifier.size(14.dp).clip(CircleShape).background(Color(layer.color)))
            Text(
                layer.name,
                style = MaterialTheme.typography.bodyMedium,
                color = if (layer.visible) colors.onSurface else colors.outline,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        IconToggleButton(
            checked = layer.visible,
            onCheckedChange = { onChange(LayerProperty.Visible, it) },
            modifier = Modifier.size(48.dp),
        ) {
            Icon(
                if (layer.visible) CadIcons.Visible else CadIcons.Hidden,
                contentDescription = stringResource(R.string.layer_show, layer.name),
                modifier = Modifier.size(22.dp),
                tint = if (layer.visible) colors.primary else colors.outline,
            )
        }
        IconToggleButton(
            checked = layer.locked,
            onCheckedChange = { onChange(LayerProperty.Locked, it) },
            modifier = Modifier.size(48.dp),
        ) {
            Icon(
                if (layer.locked) CadIcons.Locked else CadIcons.Unlocked,
                contentDescription = stringResource(R.string.layer_lock, layer.name),
                modifier = Modifier.size(22.dp),
                tint = if (layer.locked) colors.tertiary else colors.outline,
            )
        }
        IconButton(onClick = onDelete, modifier = Modifier.size(48.dp), enabled = !last) {
            Icon(
                CadIcons.of(CadTool.Delete),
                contentDescription = if (last) {
                    stringResource(R.string.layer_delete_last)
                } else {
                    stringResource(R.string.layer_delete, layer.name)
                },
                modifier = Modifier.size(22.dp),
                tint = if (last) colors.outlineVariant else colors.error,
            )
        }
    }
}
