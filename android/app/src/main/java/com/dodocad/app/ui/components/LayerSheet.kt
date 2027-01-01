package com.dodocad.app.ui.components

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconToggleButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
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
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.dodocad.app.R
import com.dodocad.app.bridge.CadError
import com.dodocad.app.bridge.CadTool
import com.dodocad.app.bridge.LayerInfo
import com.dodocad.app.bridge.LayerLineType
import com.dodocad.app.bridge.LayerProperty
import com.dodocad.app.bridge.LayerState
import com.dodocad.app.ui.theme.KeyShape
import com.dodocad.app.ui.theme.NumberStyle
import com.dodocad.app.viewmodel.CadUiState
import com.dodocad.app.viewmodel.LayerDialog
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

/** 레이어 시트와 창이 요청하는 동작. 창의 대상과 거부된 이유는 화면 상태가 갖는다. */
class LayerActions(
    val change: (Long, LayerProperty, Boolean) -> Unit,
    val open: (LayerDialog) -> Unit,
    val close: () -> Unit,
    val add: (name: String, colorHex: String) -> Unit,
    val update: (id: Long, name: String, colorHex: String, lineType: LayerLineType, extrudable: Boolean) -> Unit,
    val delete: (Long) -> Unit,
    /** 이름이나 색을 고쳐 이전 거부 이유가 맞지 않게 됐을 때. */
    val edited: () -> Unit,
)

/** 색상·이름·개수·선종과 표시·잠금·편집·삭제. 행을 누르면 그릴 레이어로 지정한다. */
@Composable
fun LayerSheet(state: LayerState, dialog: LayerDialog, actions: LayerActions, modifier: Modifier = Modifier) {
    // 창을 닫으면 그 창을 연 버튼으로 초점을 돌려준다.
    var shown by remember { mutableStateOf(dialog) }
    val list = rememberLazyListState()
    var returning by remember { mutableStateOf<LayerDialog>(LayerDialog.None) }
    val consumeFocus = remember { { returning = LayerDialog.None } }
    LaunchedEffect(dialog) {
        val previous = shown
        shown = dialog
        returning = LayerDialog.None
        if (dialog == LayerDialog.None && previous != LayerDialog.None) {
            val target = if (previous.fits(state)) previous else LayerDialog.Add
            val id = when (target) {
                is LayerDialog.Edit -> target.layerId
                is LayerDialog.Delete -> target.layerId
                else -> null
            }
            val index = state.layers.indexOfFirst { it.id == id } + 1
            if (list.layoutInfo.visibleItemsInfo.none { it.index == index }) list.scrollToItem(index)
            returning = target
        }
    }
    BoxWithConstraints(modifier.fillMaxWidth()) {
        // 이름에 남는 폭이 좁으면 버튼을 둘째 줄로 내린다.
        val stacked = maxWidth < STACKED_WIDTH * maxOf(1f, LocalDensity.current.fontScale)
        LazyColumn(Modifier.fillMaxWidth().padding(horizontal = 8.dp), state = list) {
            item {
                TextButton(
                    onClick = { actions.open(LayerDialog.Add) },
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).returnFocus(returning == LayerDialog.Add, consumeFocus),
                ) {
                    Icon(CadIcons.Add, contentDescription = null, modifier = Modifier.size(20.dp))
                    Text(stringResource(R.string.layer_add), Modifier.padding(start = 8.dp))
                }
            }
            items(state.layers, key = LayerInfo::id) { layer ->
                LayerRow(
                    layer,
                    active = layer.id == state.activeId,
                    last = state.layers.size == 1,
                    stacked = stacked,
                    returning = returning,
                    consumeFocus = consumeFocus,
                    onOpen = actions.open,
                ) { property, value -> actions.change(layer.id, property, value) }
            }
        }
    }
}

private val STACKED_WIDTH = 400.dp

@Composable
private fun Modifier.returnFocus(active: Boolean, consume: () -> Unit): Modifier {
    val focus = remember { FocusRequester() }
    LaunchedEffect(active) {
        if (active) {
            focus.requestFocus()
            consume()
        }
    }
    return focusRequester(focus).focusFrame(CircleShape)
}

/** 열려 있는 레이어 창 하나. 패널이 닫히거나 배치가 바뀌어도 남도록 시트 밖에서 그린다. */
@Composable
fun LayerDialogs(state: CadUiState, actions: LayerActions) {
    val layers = state.layers
    when (val dialog = state.layerDialog) {
        LayerDialog.None -> Unit
        LayerDialog.Add -> AddLayerDialog(state.acting, state.layerError, actions)
        is LayerDialog.Edit -> layers.layers.firstOrNull { it.id == dialog.layerId }?.let {
            key(it.id) { EditLayerDialog(it, state.acting, state.layerError, actions) }
        }

        is LayerDialog.Delete -> {
            val layer = layers.layers.firstOrNull { it.id == dialog.layerId } ?: return
            val target = layers.deletionTarget(layer.id) ?: return
            AlertDialog(
                onDismissRequest = actions.close,
                modifier = Modifier.dismissOnEscape(actions.close),
                title = { Text(stringResource(R.string.layer_delete, layer.name)) },
                text = {
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(stringResource(R.string.layer_delete_message, layer.name, target.name))
                        DialogError(state.layerError?.message)
                    }
                },
                confirmButton = {
                    TextButton(
                        onClick = { actions.delete(layer.id) },
                        modifier = Modifier.heightIn(min = 48.dp),
                        enabled = !state.acting,
                    ) { Text(stringResource(R.string.tool_delete), color = MaterialTheme.colorScheme.error) }
                },
                dismissButton = {
                    TextButton(onClick = actions.close, modifier = Modifier.heightIn(min = 48.dp)) {
                        Text(stringResource(R.string.cancel))
                    }
                },
            )
        }
    }
}

@Composable
private fun AddLayerDialog(busy: Boolean, error: CadError?, actions: LayerActions) {
    var name by rememberSaveable { mutableStateOf("") }
    var color by rememberSaveable { mutableIntStateOf(PALETTE.first().first) }
    val focus = remember { FocusRequester() }
    CadDialog(
        title = stringResource(R.string.layer_add),
        confirm = stringResource(R.string.add),
        confirmEnabled = !busy,
        onConfirm = { actions.add(name, hex(color)) },
        onCancel = actions.close,
    ) {
        DialogField(
            value = name,
            onValueChange = {
                name = it
                actions.edited()
            },
            label = stringResource(R.string.layer_name),
            error = error?.message,
            modifier = Modifier.focusRequester(focus),
        )
        Palette(color, custom = null) { color = it }
    }
    LaunchedEffect(Unit) { focus.requestFocus() }
}

/** 이름·색·선종·돌출 포함을 한 번에 고친다. 팔레트에 없는 색은 한 칸을 더해 그대로 지킬 수 있게 한다. */
@Composable
private fun EditLayerDialog(layer: LayerInfo, busy: Boolean, error: CadError?, actions: LayerActions) {
    val original = (layer.color and 0xFFFFFF).toInt()
    var name by rememberSaveable { mutableStateOf(layer.name) }
    var color by rememberSaveable { mutableIntStateOf(original) }
    var lineType by rememberSaveable { mutableStateOf(layer.lineType) }
    var extrudable by rememberSaveable { mutableStateOf(layer.extrudable) }
    val focus = remember { FocusRequester() }
    CadDialog(
        title = stringResource(R.string.layer_edit_title),
        confirm = stringResource(R.string.settings_apply),
        confirmEnabled = !busy,
        onConfirm = { actions.update(layer.id, name, hex(color), lineType, extrudable) },
        onCancel = actions.close,
    ) {
        DialogField(
            value = name,
            onValueChange = {
                name = it
                actions.edited()
            },
            label = stringResource(R.string.layer_name),
            error = error?.takeIf { it.field == "name" }?.message,
            modifier = Modifier.focusRequester(focus),
        )
        Palette(color, custom = original.takeIf { rgb -> PALETTE.none { it.first == rgb } }) {
            color = it
            actions.edited()
        }
        Text(stringResource(R.string.layer_line_type), style = MaterialTheme.typography.labelMedium)
        FlowRow(
            Modifier.selectableGroup(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            for (type in LayerLineType.entries) LineTypeChip(type, type == lineType) { lineType = type }
        }
        Row(
            Modifier
                .fillMaxWidth()
                .focusFrame(KeyShape)
                .clip(KeyShape)
                .toggleable(extrudable, role = Role.Switch) { extrudable = it }
                .heightIn(min = 48.dp)
                .padding(horizontal = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                stringResource(R.string.layer_extrudable),
                Modifier.weight(1f),
                style = MaterialTheme.typography.bodyMedium,
            )
            Switch(checked = extrudable, onCheckedChange = null)
        }
        DialogError(error?.takeIf { it.field != "name" }?.message)
    }
    LaunchedEffect(Unit) { focus.requestFocus() }
}

/** 선의 무늬와 이름을 함께 보인다. */
@Composable
private fun LineTypeChip(type: LayerLineType, selected: Boolean, onClick: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val content = if (selected) colors.onPrimaryContainer else colors.onSurface
    val label = stringResource(type.label)
    val description = stringResource(R.string.layer_line_type_choice, label)
    Row(
        Modifier
            .focusFrame(KeyShape)
            .clip(KeyShape)
            .background(if (selected) colors.primaryContainer else colors.surfaceContainerHigh)
            .selectable(selected, role = Role.RadioButton, onClick = onClick)
            .semantics { contentDescription = description }
            .heightIn(min = 48.dp)
            .padding(horizontal = 12.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (selected) Icon(CadIcons.Check, contentDescription = null, Modifier.size(16.dp), tint = content)
        Canvas(Modifier.size(width = 32.dp, height = 2.dp)) {
            val dashes = when (type) {
                LayerLineType.Continuous -> null
                LayerLineType.Center -> floatArrayOf(12f, 4f, 2f, 4f)
                LayerLineType.Hidden -> floatArrayOf(6f, 4f)
            }?.map { it * density }?.toFloatArray()
            val y = size.height / 2
            drawLine(
                content,
                Offset(0f, y),
                Offset(size.width, y),
                strokeWidth = size.height,
                pathEffect = dashes?.let { PathEffect.dashPathEffect(it) },
            )
        }
        Text(label, Modifier.clearAndSetSemantics {}, color = content, style = MaterialTheme.typography.bodyMedium)
    }
}

/** @param custom 팔레트 밖의 현재 색. 있으면 마지막 칸으로 더한다. */
@Composable
private fun Palette(color: Int, custom: Int?, onSelect: (Int) -> Unit) {
    val choices = PALETTE + listOfNotNull(custom?.let { it to R.string.color_custom })
    Text(stringResource(R.string.layer_color), style = MaterialTheme.typography.labelMedium)
    Column(Modifier.selectableGroup(), Arrangement.spacedBy(8.dp)) {
        for (row in choices.chunked(PALETTE_COLUMNS)) {
            Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
                for ((rgb, label) in row) Swatch(rgb, stringResource(label), rgb == color) { onSelect(rgb) }
            }
        }
    }
    choices.firstOrNull { it.first == color }?.let { (rgb, label) ->
        Text("${stringResource(label)} ${hex(rgb)}", style = NumberStyle, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
private fun Swatch(rgb: Int, name: String, selected: Boolean, onClick: () -> Unit) {
    val description = "$name ${hex(rgb)}"
    val fill = Color(0xFF000000 or rgb.toLong())
    Box(
        modifier = Modifier
            .size(48.dp)
            .focusFrame(KeyShape)
            .clip(KeyShape)
            .border(2.dp, if (selected) MaterialTheme.colorScheme.onSurface else Color.Transparent, KeyShape)
            .selectable(selected = selected, role = Role.RadioButton, onClick = onClick)
            .semantics { contentDescription = description }
            .padding(6.dp)
            .border(1.dp, MaterialTheme.colorScheme.outline, CircleShape)
            .background(fill, CircleShape),
        contentAlignment = Alignment.Center,
    ) {
        if (selected) {
            Icon(
                CadIcons.Check,
                contentDescription = null,
                modifier = Modifier.size(22.dp),
                // 외부에서 가져온 어두운 색 위에서도 체크가 보이게 한다.
                tint = if (fill.luminance() > 0.179f) Color.Black else Color.White,
            )
        }
    }
}

/** 개수와, 실선이 아니면 선종. 개수를 모르는 응답이면 빈 글이다. */
@Composable
private fun LayerInfo.note(): String {
    val count = entityCount?.let { stringResource(R.string.layer_count, it) } ?: return ""
    return if (lineType == LayerLineType.Continuous) count else "$count · ${stringResource(lineType.label)}"
}

@Composable
private fun LayerRow(
    layer: LayerInfo,
    active: Boolean,
    last: Boolean,
    stacked: Boolean,
    returning: LayerDialog,
    consumeFocus: () -> Unit,
    onOpen: (LayerDialog) -> Unit,
    onChange: (LayerProperty, Boolean) -> Unit,
) {
    val frame = Modifier
        .fillMaxWidth()
        .clip(KeyShape)
        .background(if (active) MaterialTheme.colorScheme.primaryContainer else Color.Transparent)
        .padding(start = 12.dp)
    val label = @Composable { modifier: Modifier -> LayerLabel(layer, active, modifier) { onChange(LayerProperty.Active, true) } }
    val buttons = @Composable { LayerButtons(layer, last, returning, consumeFocus, onOpen, onChange) }
    if (stacked) {
        Column(frame) {
            label(Modifier.fillMaxWidth())
            Row(Modifier.align(Alignment.End)) { buttons() }
        }
    } else {
        Row(frame, verticalAlignment = Alignment.CenterVertically) {
            label(Modifier.weight(1f))
            buttons()
        }
    }
}

@Composable
private fun LayerLabel(layer: LayerInfo, active: Boolean, modifier: Modifier, onActivate: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val note = layer.note()
    val activate = stringResource(R.string.layer_activate, layer.name)
    Row(
        modifier = modifier
            .heightIn(min = 48.dp)
            .selectable(selected = active, role = Role.RadioButton, onClick = onActivate)
            .semantics { contentDescription = if (note.isEmpty()) activate else "$activate, $note" },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Box(Modifier.size(14.dp).clip(CircleShape).background(Color(layer.color)))
        // 행의 이름이 이미 개수까지 읽는다.
        Column(Modifier.clearAndSetSemantics {}.padding(vertical = 4.dp)) {
            Text(
                layer.name,
                style = MaterialTheme.typography.bodyMedium,
                color = if (layer.visible) colors.onSurface else colors.outline,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            if (note.isNotEmpty()) {
                Text(note, style = MaterialTheme.typography.labelMedium, color = colors.onSurfaceVariant)
            }
        }
    }
}

@Composable
private fun LayerButtons(
    layer: LayerInfo,
    last: Boolean,
    returning: LayerDialog,
    consumeFocus: () -> Unit,
    onOpen: (LayerDialog) -> Unit,
    onChange: (LayerProperty, Boolean) -> Unit,
) {
    val colors = MaterialTheme.colorScheme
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
    val edit = LayerDialog.Edit(layer.id)
    IconButton(
        onClick = { onOpen(edit) },
        modifier = Modifier.size(48.dp).returnFocus(returning == edit, consumeFocus),
        enabled = layer.editable,
    ) {
        Icon(
            CadIcons.Edit,
            contentDescription = stringResource(R.string.layer_edit, layer.name),
            modifier = Modifier.size(22.dp),
        )
    }
    val delete = LayerDialog.Delete(layer.id)
    IconButton(
        onClick = { onOpen(delete) },
        modifier = Modifier.size(48.dp).returnFocus(returning == delete, consumeFocus),
        enabled = !last,
    ) {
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
