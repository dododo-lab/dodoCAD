package com.dodocad.app.ui.components

import androidx.annotation.StringRes
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.selection.triStateToggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TriStateCheckbox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.dodocad.app.R
import com.dodocad.app.bridge.EntityDetails
import com.dodocad.app.bridge.LayerInfo
import com.dodocad.app.bridge.SelectionSummary
import com.dodocad.app.ui.theme.KeyShape
import com.dodocad.app.viewmodel.CadUiState
import com.dodocad.app.viewmodel.PropertyDraft
import com.dodocad.app.viewmodel.PropertyField

private val HeadingStyle = TextStyle(fontSize = 17.sp, lineHeight = 24.sp, fontWeight = FontWeight.SemiBold)
private val ValueStyle =
    TextStyle(fontSize = 16.sp, lineHeight = 22.sp, fontWeight = FontWeight.SemiBold, fontFeatureSettings = "tnum")
private val CaptionStyle = TextStyle(fontSize = 13.sp, lineHeight = 18.sp)
private val MixedColor = Color(0xFF8896A4)

/** 속성 시트가 요청하는 동작. 대상은 언제나 네이티브의 현재 선택이다. */
class PropertiesActions(
    val selectAll: () -> Unit,
    val clearSelection: () -> Unit,
    val setLayer: (Long) -> Unit,
    val setConstruction: (Boolean) -> Unit,
    val edit: (PropertyField, String) -> Unit,
    val apply: () -> Unit,
    val join: () -> Unit,
    val explode: () -> Unit,
    val setClosed: (id: Long, closed: Boolean) -> Unit,
    val openArray: () -> Unit,
    /** 입력란에 글자를 넣는 중인지. 그동안 도면 단축키를 막는다. */
    val typing: (Boolean) -> Unit,
)

/** 키보드 초점을 2dp 테두리로 보인다. */
internal fun Modifier.focusFrame(shape: Shape): Modifier = composed {
    var focused by remember { mutableStateOf(false) }
    onFocusChanged { focused = it.isFocused }
        .border(2.dp, if (focused) MaterialTheme.colorScheme.secondary else Color.Transparent, shape)
}

/** 선택한 객체의 속성. 하나면 치수를 고치고, 여러 개면 공통 속성을 한 번에 바꾼다. */
@Composable
fun PropertiesSheet(state: CadUiState, actions: PropertiesActions, modifier: Modifier = Modifier) {
    val arrayFocus = remember { FocusRequester() }
    var arrayWasOpen by remember { mutableStateOf(false) }
    val summary = state.hud.selectionSummary
    LaunchedEffect(state.arrayOpen) {
        if (arrayWasOpen && !state.arrayOpen && summary != null) arrayFocus.requestFocus()
        arrayWasOpen = state.arrayOpen
    }
    val scroll = rememberScrollState()
    // 결합하거나 분해하면 새로 고른 결과의 종류와 개수부터 보인다.
    LaunchedEffect(state.hud.selection) { scroll.scrollTo(0) }
    Column(
        modifier.fillMaxWidth().verticalScroll(scroll).padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        if (summary == null) {
            Text(stringResource(R.string.properties_empty), color = BarText, style = HeadingStyle)
            Button(actions.selectAll, WideButton.focusFrame(CircleShape), enabled = !state.acting) {
                Text(stringResource(R.string.select_all))
            }
            return@Column
        }
        // 고친 치수가 있으면 먼저 적용하거나 취소하게 한다.
        val idle = !state.acting && !state.draftDirty
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Header(summary)
            Caption(stringResource(R.string.properties_bounds))
            val (width, height) = summary.bounds.run { widthMm.mm() to heightMm.mm() }
            Text(stringResource(R.string.properties_size, width, height), color = BarText, style = ValueStyle)
        }
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Caption(stringResource(R.string.properties_layer))
            LayerPicker(state.layers.layers, summary.layerId, idle, actions.setLayer)
            ConstructionRow(summary.construction, idle, actions.setConstruction)
            Caption(stringResource(R.string.properties_construction_hint))
        }
        summary.entity?.let { entity -> key(entity.id, entity.kind) { Dimensions(state, entity, actions) } }
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            RebuildButtons(state, summary, actions)
            OutlinedButton(
                actions.openArray,
                WideButton.focusRequester(arrayFocus).focusFrame(CircleShape),
                enabled = idle,
                border = BorderStroke(1.dp, if (idle) MaterialTheme.colorScheme.primary else BarOutline),
            ) { Text(stringResource(R.string.array_open)) }
            TextButton(actions.clearSelection, WideButton.focusFrame(CircleShape), enabled = !state.acting) {
                Text(stringResource(R.string.clear_selection))
            }
        }
    }
}

/** 결합과 분해. 나란히 놓을 자리가 있으면 두 열이고, 누를 수 없으면 이유를 한 줄로 알린다. */
@Composable
private fun RebuildButtons(state: CadUiState, summary: SelectionSummary, actions: PropertiesActions) {
    @Composable
    fun button(label: Int, enabled: Boolean, modifier: Modifier, onClick: () -> Unit) = OutlinedButton(
        onClick,
        modifier.heightIn(min = 48.dp).focusFrame(CircleShape),
        enabled = enabled,
        border = BorderStroke(1.dp, if (enabled) MaterialTheme.colorScheme.primary else BarOutline),
        contentPadding = PaddingValues(horizontal = 8.dp),
    ) { Text(stringResource(label), maxLines = 1) }

    BoxWithConstraints {
        if (maxWidth >= 256.dp * maxOf(1f, LocalDensity.current.fontScale)) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                button(R.string.join, state.canJoin, Modifier.weight(1f), actions.join)
                button(R.string.explode, state.canExplode, Modifier.weight(1f), actions.explode)
            }
        } else {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                button(R.string.join, state.canJoin, Modifier.fillMaxWidth(), actions.join)
                button(R.string.explode, state.canExplode, Modifier.fillMaxWidth(), actions.explode)
            }
        }
    }
    val hint = when {
        state.acting -> R.string.rebuild_busy_hint
        state.draftDirty -> R.string.rebuild_draft_hint
        !summary.canJoin && !summary.canExplode -> R.string.rebuild_none_hint
        !summary.canJoin -> R.string.join_hint
        !summary.canExplode -> R.string.explode_hint
        else -> null
    }
    hint?.let { Caption(stringResource(it)) }
    if (state.canJoin) summary.joinCount?.let {
        Caption(stringResource(R.string.join_count_hint, it, summary.count - it))
    }
    if (state.canExplode) summary.explodeCount?.let {
        Caption(stringResource(R.string.explode_count_hint, it, summary.count - it))
    }
    if (state.canJoin && (summary.layerId == null || summary.construction == null)) {
        val base = summary.joinBase
        Caption(
            if (base == null) stringResource(R.string.join_mixed_hint)
            else stringResource(
                R.string.join_base_hint,
                base.layerName,
                stringResource(if (base.construction) R.string.toggle_on else R.string.toggle_off),
            ),
        )
    }
}

private val WideButton = Modifier.fillMaxWidth().heightIn(min = 48.dp)

@Composable
private fun Caption(text: String) =
    Text(text, color = MaterialTheme.colorScheme.onSurfaceVariant, style = CaptionStyle)

@Composable
private fun Header(summary: SelectionSummary) {
    val single = summary.entity
    if (single != null) {
        Chip(stringResource(single.kind.label), heading = true)
        return
    }
    Text(
        stringResource(R.string.hud_selected, summary.count),
        Modifier.semantics { heading() },
        color = BarText,
        style = HeadingStyle,
    )
    FlowRow(
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        for ((kind, count) in summary.counts) Chip(stringResource(R.string.kind_count, stringResource(kind.label), count))
    }
}

@Composable
private fun Chip(text: String, heading: Boolean = false) = Text(
    text,
    Modifier
        .background(MaterialTheme.colorScheme.primaryContainer, KeyShape)
        .padding(horizontal = 12.dp, vertical = 6.dp)
        .semantics { if (heading) heading() },
    color = MaterialTheme.colorScheme.onPrimaryContainer,
    style = if (heading) HeadingStyle else CaptionStyle,
)

@Composable
private fun LayerPicker(layers: List<LayerInfo>, layerId: Long?, enabled: Boolean, onSelect: (Long) -> Unit) {
    var open by remember { mutableStateOf(false) }
    val current = layers.firstOrNull { it.id == layerId }
    val name = current?.name ?: stringResource(R.string.mixed)
    val description = stringResource(R.string.properties_layer_value, name)
    Box {
        Row(
            Modifier
                .fillMaxWidth()
                .alpha(if (enabled) 1f else DISABLED)
                .focusFrame(KeyShape)
                .clip(KeyShape)
                .background(MaterialTheme.colorScheme.background)
                .clickable(enabled = enabled, role = Role.DropdownList) { open = true }
                .semantics(mergeDescendants = true) { contentDescription = description }
                .heightIn(min = 48.dp)
                .padding(horizontal = 12.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Dot(current?.let { Color(it.color) } ?: MixedColor)
            LayerName(name, Modifier.weight(1f), BarText)
            Text("▾", color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        DropdownMenu(open && enabled, onDismissRequest = { open = false }) {
            for (layer in layers) {
                val reason = when {
                    layer.locked -> R.string.layer_locked
                    !layer.visible -> R.string.layer_hidden
                    else -> null
                }
                DropdownMenuItem(
                    text = {
                        LayerName(
                            if (reason == null) layer.name else stringResource(reason, layer.name),
                            Modifier.semantics { if (layer.id == layerId) stateDescription = description },
                        )
                    },
                    onClick = {
                        open = false
                        if (layer.id != layerId) onSelect(layer.id)
                    },
                    modifier = Modifier.heightIn(min = 48.dp),
                    leadingIcon = { Dot(Color(layer.color)) },
                    enabled = reason == null,
                )
            }
        }
    }
}

@Composable
private fun Dot(color: Color) = Box(Modifier.size(14.dp).background(color, CircleShape))

@Composable
private fun LayerName(text: String, modifier: Modifier = Modifier, color: Color = Color.Unspecified) = Text(
    text,
    modifier,
    color = color,
    style = MaterialTheme.typography.bodyMedium,
    maxLines = 1,
    overflow = TextOverflow.Ellipsis,
)

/** 혼합이면 가운데 막대를 보이고, 누르면 모두 켠다. */
@Composable
private fun ConstructionRow(construction: Boolean?, enabled: Boolean, onChange: (Boolean) -> Unit) {
    val toggle = if (construction == null) ToggleableState.Indeterminate else ToggleableState(construction)
    val status = stringResource(
        when (construction) {
            null -> R.string.mixed
            true -> R.string.toggle_on
            false -> R.string.toggle_off
        },
    )
    Row(
        Modifier
            .fillMaxWidth()
            .alpha(if (enabled) 1f else DISABLED)
            .focusFrame(KeyShape)
            .clip(KeyShape)
            .triStateToggleable(toggle, enabled, Role.Checkbox) { onChange(construction != true) }
            .semantics { stateDescription = status }
            .heightIn(min = 48.dp)
            .padding(horizontal = 4.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        TriStateCheckbox(toggle, onClick = null, enabled = enabled)
        Text(
            stringResource(R.string.properties_construction),
            Modifier.weight(1f),
            color = BarText,
            style = MaterialTheme.typography.bodyMedium,
        )
        Caption(status)
    }
}

/** 하나만 골랐을 때의 치수. 고칠 수 없는 값은 입력란이 아니라 글로 보인다. */
@Composable
private fun Dimensions(state: CadUiState, entity: EntityDetails, actions: PropertiesActions) {
    val draft = state.propertyDraft ?: PropertyDraft(entity)
    val fields = draft.fields
    val firstError = fields.firstOrNull { draft.invalid(it) || it.key == state.propertyError?.field }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Column(
            Modifier.onFocusChanged { actions.typing(it.hasFocus) },
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            for (field in fields) {
                // 조합 중인 글자가 끊기지 않게 입력란이 자기 글자를 갖고, 초안을 비우면 도면 값으로 돌아간다.
                var text by remember(entity) { mutableStateOf(draft.text(field)) }
                LaunchedEffect(entity, state.propertyDraft == null) {
                    if (state.propertyDraft == null) text = PropertyDraft(entity).text(field)
                }
                val refused = state.propertyError?.takeIf { it.field == field.key }?.message
                val focus = remember { FocusRequester() }
                LaunchedEffect(entity, firstError, state.propertyError) {
                    if (firstError == field) focus.requestFocus()
                }
                DialogField(
                    value = text,
                    onValueChange = {
                        if (!state.acting) {
                            text = it
                            actions.edit(field, it)
                        }
                    },
                    label = stringResource(field.labelFor(entity)),
                    error = if (draft.invalid(field)) stringResource(field.problem) else refused,
                    modifier = Modifier.focusRequester(focus),
                    singleLine = field != PropertyField.Content,
                    // 숫자 키보드에는 음수 부호가 없는 경우가 많다.
                    keyboard = if (field.positive) KeyboardType.Decimal else KeyboardType.Text,
                )
                if (field == PropertyField.SweepAngle) Caption(stringResource(R.string.property_sweep_hint))
            }
        }
        DisposableEffect(Unit) { onDispose { actions.typing(false) } }
        for ((label, value) in entity.readings()) {
            Row(Modifier.fillMaxWidth().semantics(mergeDescendants = true) {}, Arrangement.SpaceBetween) {
                Caption(stringResource(label))
                Text(value, color = BarText, style = ValueStyle)
            }
        }
        if (entity is EntityDetails.Polyline) {
            ClosedRow(entity, enabled = !state.acting && !state.draftDirty) { actions.setClosed(entity.id, it) }
        }
        if (entity is EntityDetails.Arc && fields.isNotEmpty()) {
            Caption(stringResource(R.string.property_center_fixed))
        }
        if (entity is EntityDetails.Line) Caption(stringResource(R.string.property_start_fixed))
        if (entity is EntityDetails.Text) Caption(stringResource(R.string.property_anchor_fixed))
        DialogError(state.propertyError?.takeIf { error -> fields.none { it.key == error.field } }?.message)
        if (fields.isNotEmpty()) {
            Button(
                actions.apply,
                WideButton.focusFrame(CircleShape),
                enabled = draft.dirty && draft.valid && !state.acting,
            ) { Text(stringResource(R.string.settings_apply)) }
        }
    }
}

/** 스위치는 언제나 도면의 값을 보이므로 거부되면 저절로 제자리로 돌아간다. */
@Composable
private fun ClosedRow(entity: EntityDetails.Polyline, enabled: Boolean, onChange: (Boolean) -> Unit) {
    val possible = entity.closed || entity.canClose
    val usable = enabled && possible
    val status = stringResource(
        when {
            entity.closed -> R.string.property_closed_state
            !possible -> R.string.property_open_unavailable
            else -> R.string.property_open_state
        },
    )
    Row(
        Modifier
            .fillMaxWidth()
            .alpha(if (usable) 1f else DISABLED)
            .focusFrame(KeyShape)
            .clip(KeyShape)
            .toggleable(entity.closed, usable, Role.Switch, onValueChange = onChange)
            .semantics { stateDescription = status }
            .heightIn(min = 48.dp)
            .padding(horizontal = 4.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            stringResource(R.string.property_closed),
            Modifier.weight(1f),
            color = BarText,
            style = MaterialTheme.typography.bodyMedium,
        )
        Switch(checked = entity.closed, onCheckedChange = null, enabled = usable)
    }
    if (!possible) Caption(stringResource(R.string.property_closed_hint))
}

@StringRes
private fun PropertyField.labelFor(entity: EntityDetails): Int =
    if (this == PropertyField.Height && entity is EntityDetails.Rectangle) R.string.property_depth else label

/** 읽기 전용 값의 이름과 표시. */
@Composable
private fun EntityDetails.readings(): List<Pair<Int, String>> = when (this) {
    is EntityDetails.Line, is EntityDetails.Text -> emptyList()
    is EntityDetails.Circle ->
        listOf(R.string.reading_circumference to circumferenceMm.mm(), R.string.reading_area to areaMm2.mm())

    is EntityDetails.Rectangle -> listOf(R.string.reading_area to areaMm2.mm())
    is EntityDetails.Arc -> buildList {
        // 시작각을 모르는 응답에서는 입력란 대신 글로 보인다.
        if (startDeg == null) {
            add(R.string.property_radius to radiusMm.mm())
            add(R.string.property_sweep_angle to sweepDeg.mm())
        }
        add(R.string.reading_arc_length to arcLengthMm.mm())
    }

    is EntityDetails.Polyline -> buildList {
        add(R.string.reading_vertices to vertexCount.toString())
        add(R.string.property_length to lengthMm.mm())
        if (areaMm2 != null) add(R.string.reading_area to areaMm2.mm())
    }

    is EntityDetails.Dimension -> listOf(
        R.string.reading_dimension_kind to stringResource(
            when (dimensionKind) {
                "linear" -> R.string.dimension_linear
                "radius" -> R.string.dimension_radius
                "angular" -> R.string.dimension_angular
                "leader" -> R.string.dimension_leader
                else -> R.string.kind_dimension
            },
        ),
        R.string.reading_dimension_value to displayValue.ifEmpty { "—" },
    )
}

private const val DISABLED = 0.45f
