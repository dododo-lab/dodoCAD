package com.dodocad.app.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Checkbox
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.dodocad.app.R
import com.dodocad.app.bridge.SnapKind
import com.dodocad.app.ui.layout.WindowLayout
import com.dodocad.app.ui.theme.KeyShape
import com.dodocad.app.ui.theme.NumberStyle
import com.dodocad.app.viewmodel.AppSettings
import com.dodocad.app.viewmodel.CadPanel
import com.dodocad.app.viewmodel.CadUiState
import com.dodocad.app.viewmodel.ExportKind

/** 상단 막대와 파일 메뉴의 동작 모음. */
class TopBarActions(
    val newDocument: () -> Unit,
    val openSample: () -> Unit,
    val open: () -> Unit,
    val importDrawing: () -> Unit,
    val export: (ExportKind) -> Unit,
    /** 설정한 기본 범위의 PDF. */
    val exportPdf: () -> Unit,
    /** 설정과 관계없이 영역을 지정하는 PDF. */
    val exportPdfArea: () -> Unit,
    /** 캡처 막대의 'PDF 저장'. */
    val savePdfArea: () -> Unit,
    val setSolid: (Boolean) -> Unit,
    val undo: () -> Unit,
    val redo: () -> Unit,
    val setSnap: (SnapKind, Boolean) -> Unit,
    val setGridStep: (Double) -> Unit,
    val setGridVisible: (Boolean) -> Unit,
    val toggleLayers: () -> Unit,
    val toggleInspector: () -> Unit,
    val setHaptics: (Boolean) -> Unit,
    val setPenOnly: (Boolean) -> Unit,
    val openSettings: () -> Unit,
)

/**
 * @param narrow 참이면 실행 취소·다시 실행을 파일 메뉴로 옮긴다.
 * @param inspectorFocus 인스펙터를 접은 뒤 키보드 초점이 돌아올 곳.
 * @param menuFocus PDF 영역 지정을 마친 뒤 키보드 초점이 돌아올 곳.
 */
@Composable
fun TopCadBar(
    state: CadUiState,
    layout: WindowLayout,
    narrow: Boolean,
    actions: TopBarActions,
    inspectorFocus: FocusRequester,
    menuFocus: FocusRequester,
    modifier: Modifier = Modifier,
) {
    Row(
        modifier = modifier.fillMaxWidth().height(layout.topBar).padding(horizontal = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        FileMenu(state, narrow, actions, menuFocus)
        Row(
            modifier = Modifier.weight(1f).padding(horizontal = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text(
                text = state.title,
                modifier = Modifier.weight(1f, fill = false),
                style = MaterialTheme.typography.titleMedium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (state.dirty) {
                val unsaved = stringResource(R.string.unsaved)
                Box(
                    Modifier
                        .size(8.dp)
                        .clip(CircleShape)
                        .background(MaterialTheme.colorScheme.tertiary)
                        .semantics { contentDescription = unsaved },
                )
            }
        }
        ModeSwitch(state.hud.solid, actions.setSolid)
        if (!narrow) {
            BarButton(CadIcons.Undo, R.string.undo, enabled = state.hud.canUndo, onClick = actions.undo)
            BarButton(CadIcons.Redo, R.string.redo, enabled = state.hud.canRedo, onClick = actions.redo)
        }
        if (layout.isTablet) PenOnlyToggle(state.settings.penOnly, actions.setPenOnly)
        SnapMenu(state, actions)
        if (layout.isTablet) {
            val open = state.panel != CadPanel.None
            val status = stringResource(if (open) R.string.state_expanded else R.string.state_collapsed)
            BarButton(
                CadIcons.Inspector,
                R.string.inspector,
                modifier = Modifier.focusRequester(inspectorFocus).semantics { stateDescription = status },
                active = open,
                onClick = actions.toggleInspector,
            )
        } else {
            BarButton(
                CadIcons.Layers,
                R.string.layers,
                active = state.panel == CadPanel.Layers,
                onClick = actions.toggleLayers,
            )
        }
    }
}

/** 파일 메뉴의 '펜으로만 그리기'와 같은 설정. 색만으로 구분하지 않도록 켜면 체크를 보인다. */
@Composable
private fun PenOnlyToggle(checked: Boolean, onChange: (Boolean) -> Unit) {
    val colors = MaterialTheme.colorScheme
    val color = if (checked) colors.onPrimaryContainer else colors.onSurfaceVariant
    Row(
        modifier = Modifier
            .padding(horizontal = 4.dp)
            .height(48.dp)
            .clip(KeyShape)
            .background(if (checked) colors.primaryContainer else Color.Transparent)
            .border(1.dp, if (checked) colors.primary else colors.outlineVariant, KeyShape)
            .toggleable(value = checked, role = Role.Switch, onValueChange = onChange)
            .padding(horizontal = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Icon(
            if (checked) CadIcons.Check else CadIcons.Pen,
            contentDescription = null,
            modifier = Modifier.size(20.dp),
            tint = color,
        )
        Text(stringResource(R.string.pen_only), color = color, style = MaterialTheme.typography.labelMedium, maxLines = 1)
    }
}

@Composable
fun BarButton(
    icon: ImageVector,
    label: Int,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    active: Boolean = false,
    onClick: () -> Unit,
) {
    IconButton(
        onClick = onClick,
        modifier = modifier.size(48.dp),
        enabled = enabled,
        colors = IconButtonDefaults.iconButtonColors(
            contentColor = if (active) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
        ),
    ) {
        Icon(icon, contentDescription = stringResource(label), modifier = Modifier.size(22.dp))
    }
}

@Composable
private fun ModeSwitch(solid: Boolean, onChange: (Boolean) -> Unit) {
    Row(Modifier.clip(KeyShape).background(MaterialTheme.colorScheme.surfaceContainer)) {
        for ((label, value) in listOf("2D" to false, "3D" to true)) {
            val selected = solid == value
            Box(
                modifier = Modifier
                    .size(48.dp)
                    .background(if (selected) MaterialTheme.colorScheme.primaryContainer else Color.Transparent)
                    .selectable(selected = selected, role = Role.Tab) { onChange(value) },
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = label,
                    style = MaterialTheme.typography.labelMedium,
                    color = if (selected) {
                        MaterialTheme.colorScheme.onPrimaryContainer
                    } else {
                        MaterialTheme.colorScheme.onSurfaceVariant
                    },
                )
            }
        }
    }
}

@Composable
private fun FileMenu(state: CadUiState, narrow: Boolean, actions: TopBarActions, focus: FocusRequester) {
    var open by remember { mutableStateOf(false) }

    @Composable
    fun item(label: Int, enabled: Boolean = !state.busy, icon: ImageVector? = null, action: () -> Unit) = DropdownMenuItem(
        text = { Text(stringResource(label)) },
        leadingIcon = icon?.let { { Icon(it, contentDescription = null, modifier = Modifier.size(20.dp)) } },
        enabled = enabled,
        onClick = {
            open = false
            action()
        },
    )
    Box {
        BarButton(CadIcons.Menu, R.string.menu, Modifier.focusRequester(focus)) { open = true }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            if (narrow) {
                item(R.string.undo, state.hud.canUndo, action = actions.undo)
                item(R.string.redo, state.hud.canRedo, action = actions.redo)
                HorizontalDivider()
            }
            item(R.string.file_new, action = actions.newDocument)
            item(R.string.file_sample, action = actions.openSample)
            item(R.string.file_open, icon = CadIcons.Open, action = actions.open)
            item(R.string.file_import, icon = CadIcons.Open, action = actions.importDrawing)
            item(R.string.file_save) { actions.export(ExportKind.Document) }
            HorizontalDivider()
            item(R.string.file_export_dxf) { actions.export(ExportKind.Dxf) }
            item(R.string.file_export_pdf, icon = CadIcons.Pdf, action = actions.exportPdf)
            item(R.string.file_export_pdf_area, icon = CadIcons.Pdf, action = actions.exportPdfArea)
            item(R.string.file_export_stl) { actions.export(ExportKind.Stl) }
            HorizontalDivider()
            item(R.string.settings, icon = CadIcons.Settings, action = actions.openSettings)
            CheckRow(stringResource(R.string.setting_haptics), state.settings.haptics, onChange = actions.setHaptics)
            CheckRow(stringResource(R.string.setting_pen_only), state.settings.penOnly, onChange = actions.setPenOnly)
        }
    }
}

/** 격자 표시와 간격은 두 모드가 함께 쓰고, 객체 스냅은 2D에서만 고른다. */
@Composable
private fun SnapMenu(state: CadUiState, actions: TopBarActions) {
    var open by remember { mutableStateOf(false) }
    val solid = state.hud.solid
    Box {
        BarButton(
            CadIcons.Snap,
            if (solid) R.string.grid_settings else R.string.snap_settings,
            active = state.hud.enabledSnaps.isNotEmpty() && !solid,
        ) { open = true }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            GridVisibleRow(state.hud.showGrid, actions.setGridVisible)
            GridStepChips(state.hud.gridStepMm, actions.setGridStep)
            if (!solid) {
                HorizontalDivider()
                for (kind in SnapKind.entries) {
                    CheckRow(stringResource(kind.label), kind in state.hud.enabledSnaps, Color(kind.color)) {
                        actions.setSnap(kind, it)
                    }
                }
            }
        }
    }
}

/** 숨겨도 간격과 그리드 스냅은 그대로다. */
@Composable
private fun GridVisibleRow(visible: Boolean, onChange: (Boolean) -> Unit) = Row(
    modifier = Modifier
        .widthIn(min = 200.dp)
        .fillMaxWidth()
        .height(48.dp)
        .toggleable(value = visible, role = Role.Switch, onValueChange = onChange)
        .padding(horizontal = 12.dp),
    verticalAlignment = Alignment.CenterVertically,
) {
    Text(stringResource(R.string.grid_visible), Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium)
    Switch(checked = visible, onCheckedChange = null)
}

/** 스냅과 2D·3D 격자가 함께 쓰는 간격. 그리드 스냅을 켜고 끄는 것과는 독립이다. */
@Composable
private fun GridStepChips(current: Double, onChange: (Double) -> Unit) {
    val colors = MaterialTheme.colorScheme
    Column(Modifier.padding(horizontal = 12.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(
            stringResource(R.string.grid_step),
            style = MaterialTheme.typography.labelMedium,
            color = colors.onSurfaceVariant,
        )
        FlowRow(
            modifier = Modifier.widthIn(max = 256.dp).selectableGroup(),
            horizontalArrangement = Arrangement.spacedBy(4.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            for (step in AppSettings.GRID_STEPS_MM) {
                val selected = step == current
                val description = stringResource(R.string.grid_step_value, step.short())
                Box(
                    modifier = Modifier
                        .size(48.dp)
                        .clip(KeyShape)
                        .background(if (selected) colors.primaryContainer else colors.surfaceContainerHigh)
                        .border(1.dp, if (selected) colors.primary else Color.Transparent, KeyShape)
                        .selectable(selected = selected, role = Role.RadioButton) { onChange(step) }
                        .semantics { contentDescription = description },
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        step.short(),
                        style = NumberStyle,
                        color = if (selected) colors.onPrimaryContainer else colors.onSurface,
                    )
                }
            }
        }
    }
}

@Composable
private fun CheckRow(
    label: String,
    checked: Boolean,
    color: Color = MaterialTheme.colorScheme.onSurface,
    onChange: (Boolean) -> Unit,
) {
    Row(
        modifier = Modifier
            .widthIn(min = 200.dp)
            .fillMaxWidth()
            .height(48.dp)
            .toggleable(value = checked, role = Role.Checkbox, onValueChange = onChange)
            .padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(label, Modifier.weight(1f), color = color, style = MaterialTheme.typography.bodyMedium)
        Checkbox(checked = checked, onCheckedChange = null)
    }
}
