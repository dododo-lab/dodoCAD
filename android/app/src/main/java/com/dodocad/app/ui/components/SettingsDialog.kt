package com.dodocad.app.ui.components

import androidx.annotation.StringRes
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.dodocad.app.R
import com.dodocad.app.bridge.SnapKind
import com.dodocad.app.ui.theme.KeyShape
import com.dodocad.app.ui.theme.NumberStyle
import com.dodocad.app.ui.theme.PanelShape
import com.dodocad.app.viewmodel.AppSettings
import com.dodocad.app.viewmodel.PdfColorMode
import com.dodocad.app.viewmodel.PdfExportScope
import com.dodocad.app.viewmodel.PdfOrientation
import kotlinx.coroutines.launch

/** @property tab 좁은 화면의 가로 탭에 쓰는 이름. */
private enum class Section(
    @param:StringRes val title: Int,
    val icon: ImageVector,
    @param:StringRes val tab: Int = title,
) {
    Drawing(R.string.settings_drawing, CadIcons.Snap),
    Input(R.string.settings_input, CadIcons.Pen),
    Files(R.string.settings_files, CadIcons.Open),
    Links(R.string.settings_links, CadIcons.Fit),
    About(R.string.settings_about, CadIcons.Settings),
    Pdf(R.string.settings_pdf, CadIcons.Pdf, tab = R.string.settings_pdf_tab),
}

private val DividerColor = Color(0xFF40546A)
private val SheetShape = RoundedCornerShape(topStart = 18.dp, topEnd = 18.dp)
private val TitleStyle = TextStyle(fontSize = 20.sp, lineHeight = 28.sp, fontWeight = FontWeight.Bold)
private val SectionStyle = TextStyle(fontSize = 18.sp, lineHeight = 26.sp, fontWeight = FontWeight.SemiBold)
private val ItemStyle = TextStyle(fontSize = 15.sp, lineHeight = 22.sp, fontWeight = FontWeight.Medium)
private val HintStyle = TextStyle(fontSize = 13.sp, lineHeight = 19.sp)

/** 회전하거나 시스템 설정을 다녀와도 초안을 잃지 않게 한다. 새 값은 뒤에만 붙여 이전 버전의 초안도 읽는다. */
internal val DraftSaver = listSaver<AppSettings, Any>(
    save = {
        listOf(
            it.gridStepMm, it.snaps.map(SnapKind::id).joinToString(","), it.textHeightMm, it.extrusionHeightMm,
            it.coordinateDecimals, it.haptics, it.penOnly, it.launchMotion, it.autosaveEnabled,
            it.pdfScope.id, it.pdfOrientation.id, it.pdfShowFrame, it.pdfColorMode.id,
            it.showGrid,
        )
    },
    restore = { restoreSettings(it) },
)

/** 없거나 형식·범위가 잘못된 항목만 기본값으로 되돌린다. */
private fun restoreSettings(saved: List<*>): AppSettings {
    val default = AppSettings()
    fun choice(index: Int, allowed: List<Double>, fallback: Double): Double =
        (saved.getOrNull(index) as? Double)?.takeIf { it in allowed } ?: fallback

    fun flag(index: Int, fallback: Boolean): Boolean = saved.getOrNull(index) as? Boolean ?: fallback
    return AppSettings(
        gridStepMm = choice(0, AppSettings.GRID_STEPS_MM, default.gridStepMm),
        snaps = (saved.getOrNull(1) as? String)
            ?.let { ids -> AppSettings.snapsOf(ids.split(',').filter(String::isNotEmpty)) }
            ?: default.snaps,
        textHeightMm = choice(2, AppSettings.TEXT_HEIGHTS_MM, default.textHeightMm),
        extrusionHeightMm = choice(3, AppSettings.EXTRUSION_HEIGHTS_MM, default.extrusionHeightMm),
        coordinateDecimals =
            (saved.getOrNull(4) as? Int)?.takeIf { it in AppSettings.COORDINATE_DECIMALS } ?: default.coordinateDecimals,
        haptics = flag(5, default.haptics),
        penOnly = flag(6, default.penOnly),
        launchMotion = flag(7, default.launchMotion),
        autosaveEnabled = flag(8, default.autosaveEnabled),
        pdfScope = PdfExportScope.entries.firstOrNull { it.id == saved.getOrNull(9) } ?: default.pdfScope,
        pdfOrientation = PdfOrientation.entries.firstOrNull { it.id == saved.getOrNull(10) } ?: default.pdfOrientation,
        pdfShowFrame = flag(11, default.pdfShowFrame),
        pdfColorMode = PdfColorMode.entries.firstOrNull { it.id == saved.getOrNull(12) } ?: default.pdfColorMode,
        showGrid = flag(13, default.showGrid),
    )
}

/**
 * 앱 설정. 적용을 누르기 전까지 초안만 고친다.
 *
 * @param onApply 저장 결과를 돌려준다. 실패하면 초안을 유지한다.
 * @param onOpenSystemSettings Android의 앱 설정을 열고, 열 수 없으면 거짓을 돌려준다.
 */
@Composable
fun SettingsDialog(
    settings: AppSettings,
    versionName: String,
    onApply: (AppSettings, onResult: (Boolean) -> Unit) -> Unit,
    onClose: () -> Unit,
    onOpenSystemSettings: () -> Boolean,
) {
    var draft by rememberSaveable(stateSaver = DraftSaver) { mutableStateOf(settings) }
    var section by rememberSaveable { mutableStateOf(Section.Drawing) }
    var status by rememberSaveable { mutableIntStateOf(0) }
    var confirmingReset by rememberSaveable { mutableStateOf(false) }
    var saving by remember { mutableStateOf(false) }
    val scroll = rememberScrollState()
    val scope = rememberCoroutineScope()

    fun edit(next: AppSettings) {
        draft = next
        status = 0
    }

    fun select(next: Section) {
        section = next
        status = 0
        scope.launch { scroll.scrollTo(0) }
    }

    fun apply() {
        saving = true
        onApply(draft) { ok ->
            saving = false
            if (ok) onClose() else status = R.string.settings_save_failed
        }
    }

    Dialog(
        onDismissRequest = onClose,
        // 창 밖을 잘못 눌러 초안을 잃지 않도록 뒤로 가기와 버튼으로만 닫는다.
        properties = DialogProperties(
            dismissOnClickOutside = false,
            usePlatformDefaultWidth = false,
            decorFitsSystemWindows = false,
        ),
    ) {
        val insets = WindowInsets.safeDrawing
        BoxWithConstraints(
            Modifier
                .fillMaxSize()
                .windowInsetsPadding(insets.only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal))
                .onPreviewKeyEvent {
                    val escape = it.key == Key.Escape
                    // 위에 있던 확인 창을 닫은 글쇠를 계속 누르고 있어도 이 창까지 닫지 않는다.
                    if (escape && it.type == KeyEventType.KeyDown && it.nativeKeyEvent.repeatCount == 0) onClose()
                    escape
                },
        ) {
            val sheet = maxWidth < 600.dp
            val short = maxHeight < 480.dp
            val bottom = Modifier.windowInsetsPadding(insets.only(WindowInsetsSides.Bottom))
            val frame = if (sheet) {
                Modifier.align(Alignment.BottomCenter).fillMaxWidth().fillMaxHeight(if (short) 1f else 0.94f)
            } else {
                Modifier
                    .align(Alignment.Center)
                    .then(bottom)
                    .padding(horizontal = 16.dp, vertical = if (short) 0.dp else 16.dp)
                    .widthIn(max = 852.dp)
                    .fillMaxWidth()
                    .heightIn(max = if (short) maxHeight else 780.dp)
                    .fillMaxHeight()
            }
            Surface(
                frame,
                shape = if (sheet) SheetShape else PanelShape,
                color = MaterialTheme.colorScheme.surface,
                border = BorderStroke(1.dp, DividerColor),
            ) {
                Column(if (sheet) bottom else Modifier) {
                    Header(versionName, onClose)
                    HorizontalDivider(color = DividerColor)
                    val body: @Composable ColumnScope.() -> Unit = {
                        Text(stringResource(section.title), Modifier.semantics { heading() }, style = SectionStyle)
                        when (section) {
                            Section.Drawing -> DrawingSection(draft, ::edit)
                            Section.Input -> InputSection(draft, ::edit)
                            Section.Files -> SwitchRow(
                                R.string.setting_autosave,
                                R.string.setting_autosave_hint,
                                draft.autosaveEnabled,
                            ) { edit(draft.copy(autosaveEnabled = it)) }

                            Section.Links -> LinksSection(onOpenSystemSettings)
                            Section.About -> AboutSection(versionName) { confirmingReset = true }
                            Section.Pdf -> PdfSection(draft, stacked = sheet, ::edit)
                        }
                    }
                    if (sheet) {
                        SectionTabs(section, ::select)
                        HorizontalDivider(color = DividerColor)
                        SectionBody(Modifier.weight(1f).fillMaxWidth().verticalScroll(scroll), body)
                    } else {
                        Row(Modifier.weight(1f)) {
                            SectionList(section, ::select)
                            VerticalDivider(color = DividerColor)
                            SectionBody(Modifier.weight(1f).fillMaxHeight().verticalScroll(scroll), body)
                        }
                    }
                    HorizontalDivider(color = DividerColor)
                    Footer(status, saving, onClose, ::apply)
                }
            }
        }
    }

    if (confirmingReset) {
        ConfirmDialog(
            title = stringResource(R.string.settings_reset_title),
            message = stringResource(R.string.settings_reset_message),
            confirm = stringResource(R.string.settings_reset_confirm),
            onConfirm = {
                confirmingReset = false
                draft = AppSettings()
                status = R.string.settings_reset_done
            },
            onCancel = { confirmingReset = false },
        )
    }
}

/** 되돌릴 수 없는 동작을 묻는다. 키보드 초점은 취소에서 시작하고, 뒤로 가기와 창 밖 누르기도 취소다. */
@Composable
fun ConfirmDialog(
    title: String,
    message: String,
    confirm: String,
    onConfirm: () -> Unit,
    onCancel: () -> Unit,
    cancel: String = stringResource(R.string.cancel),
) {
    val focus = remember { FocusRequester() }
    AlertDialog(
        onDismissRequest = onCancel,
        title = { Text(title) },
        text = { Text(message) },
        confirmButton = {
            TextButton(onClick = onConfirm, modifier = Modifier.heightIn(min = 48.dp)) { Text(confirm) }
        },
        dismissButton = {
            TextButton(onClick = onCancel, modifier = Modifier.heightIn(min = 48.dp).focusRequester(focus)) {
                Text(cancel)
            }
            LaunchedEffect(Unit) { focus.requestFocus() }
        },
    )
}

@Composable
private fun Header(versionName: String, onClose: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().padding(start = 16.dp, end = 4.dp, top = 4.dp, bottom = 4.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(stringResource(R.string.settings), Modifier.weight(1f).semantics { heading() }, style = TitleStyle)
        Text("v$versionName", style = NumberStyle, color = MaterialTheme.colorScheme.onSurfaceVariant)
        BarButton(CadIcons.Close, R.string.close, onClick = onClose)
    }
}

@Composable
private fun Footer(status: Int, saving: Boolean, onCancel: () -> Unit, onApply: () -> Unit) {
    FlowRow(
        Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
        verticalArrangement = Arrangement.spacedBy(6.dp),
        itemVerticalAlignment = Alignment.CenterVertically,
    ) {
        if (status != 0) {
            Text(
                stringResource(status),
                Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                style = HintStyle,
                color = if (status == R.string.settings_save_failed) {
                    MaterialTheme.colorScheme.error
                } else {
                    MaterialTheme.colorScheme.primary
                },
            )
        }
        OutlinedButton(onCancel, Modifier.heightIn(min = 48.dp)) { Text(stringResource(R.string.cancel)) }
        Button(onApply, Modifier.heightIn(min = 48.dp), enabled = !saving) {
            Text(stringResource(R.string.settings_apply))
        }
    }
}

/** 좁은 화면의 가로 탭. 선택한 탭이 잘리지 않게 끌어온다. */
@Composable
private fun SectionTabs(current: Section, onSelect: (Section) -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .horizontalScroll(rememberScrollState())
            .selectableGroup()
            .padding(horizontal = 12.dp, vertical = 6.dp),
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        for (section in Section.entries) {
            val view = remember { BringIntoViewRequester() }
            val selected = section == current
            LaunchedEffect(selected) { if (selected) view.bringIntoView() }
            SectionButton(section, section.tab, selected, Modifier.bringIntoViewRequester(view)) { onSelect(section) }
        }
    }
}

@Composable
private fun SectionList(current: Section, onSelect: (Section) -> Unit) {
    Column(
        Modifier
            .width(216.dp)
            .fillMaxHeight()
            .verticalScroll(rememberScrollState())
            .selectableGroup()
            .padding(8.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        for (section in Section.entries) {
            val view = remember { BringIntoViewRequester() }
            val selected = section == current
            LaunchedEffect(selected) { if (selected) view.bringIntoView() }
            SectionButton(section, section.title, selected, Modifier.fillMaxWidth().bringIntoViewRequester(view)) {
                onSelect(section)
            }
        }
    }
}

@Composable
private fun SectionButton(
    section: Section,
    @StringRes label: Int,
    selected: Boolean,
    modifier: Modifier,
    onClick: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val content = if (selected) colors.onPrimaryContainer else colors.onSurface
    Row(
        modifier
            .choiceFrame(selected, if (selected) colors.primaryContainer else Color.Transparent)
            .selectable(selected = selected, role = Role.Tab, onClick = onClick)
            .heightIn(min = 48.dp)
            .padding(horizontal = 12.dp, vertical = 6.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(section.icon, contentDescription = null, modifier = Modifier.size(20.dp), tint = content)
        Text(stringResource(label), style = ItemStyle, color = content)
    }
}

/** 선택은 테두리로, 키보드 초점은 더 굵은 밝은 테두리로 구별한다. */
@Composable
private fun Modifier.choiceFrame(selected: Boolean, background: Color): Modifier {
    val colors = MaterialTheme.colorScheme
    var focused by remember { mutableStateOf(false) }
    val line = if (focused) colors.onSurface else if (selected) colors.primary else DividerColor
    return this
        .onFocusChanged { focused = it.isFocused }
        .clip(KeyShape)
        .background(background)
        .border(if (focused) 2.dp else 1.dp, line, KeyShape)
}

@Composable
private fun SectionBody(modifier: Modifier, content: @Composable ColumnScope.() -> Unit) {
    Column(
        Modifier.background(MaterialTheme.colorScheme.surfaceContainer).then(modifier).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
        content = content,
    )
}

@Composable
private fun Hint(text: String, modifier: Modifier = Modifier) =
    Text(text, modifier, style = HintStyle, color = MaterialTheme.colorScheme.onSurfaceVariant)

@Composable
private fun DrawingSection(draft: AppSettings, onChange: (AppSettings) -> Unit) {
    SwitchRow(R.string.grid_visible, R.string.setting_grid_visible_hint, draft.showGrid) {
        onChange(draft.copy(showGrid = it))
    }
    Hint(stringResource(R.string.settings_drawing_hint))
    NumberChoices(R.string.setting_grid, AppSettings.GRID_STEPS_MM, draft.gridStepMm) {
        onChange(draft.copy(gridStepMm = it))
    }
    ChoiceGroup(stringResource(R.string.setting_snaps)) { group ->
        // 기본으로 켜는 여섯 개를 앞에 둔다.
        for (kind in AppSettings.DEFAULT_SNAPS + SnapKind.entries) {
            val on = kind in draft.snaps
            Chip(stringResource(kind.label), "$group, ${stringResource(kind.label)}", on, multiple = true) {
                onChange(draft.withSnap(kind, !on))
            }
        }
    }
    NumberChoices(R.string.setting_text_height, AppSettings.TEXT_HEIGHTS_MM, draft.textHeightMm) {
        onChange(draft.copy(textHeightMm = it))
    }
    NumberChoices(R.string.setting_extrusion, AppSettings.EXTRUSION_HEIGHTS_MM, draft.extrusionHeightMm) {
        onChange(draft.copy(extrusionHeightMm = it))
    }
    ChoiceGroup(stringResource(R.string.setting_decimals)) { group ->
        for (n in AppSettings.COORDINATE_DECIMALS) {
            val description = "$group, ${stringResource(R.string.setting_decimals_value, n)}"
            Chip(n.toString(), description, n == draft.coordinateDecimals) { onChange(draft.copy(coordinateDecimals = n)) }
        }
    }
    Text(
        "X ${DECIMALS_EXAMPLE.mm(draft.coordinateDecimals)} mm",
        style = NumberStyle,
        color = MaterialTheme.colorScheme.primary,
    )
}

private const val DECIMALS_EXAMPLE = 12.345

@Composable
private fun InputSection(draft: AppSettings, onChange: (AppSettings) -> Unit) {
    SwitchRow(R.string.setting_haptics, R.string.setting_haptics_hint, draft.haptics) {
        onChange(draft.copy(haptics = it))
    }
    SwitchRow(R.string.setting_pen_only, R.string.setting_pen_only_hint, draft.penOnly) {
        onChange(draft.copy(penOnly = it))
    }
    SwitchRow(R.string.setting_launch_motion, R.string.setting_launch_motion_hint, draft.launchMotion) {
        onChange(draft.copy(launchMotion = it))
    }
}

@Composable
private fun LinksSection(onOpenSystemSettings: () -> Boolean) {
    var failed by rememberSaveable { mutableStateOf(false) }
    Hint(stringResource(R.string.links_intro))
    FlowRow(
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        for (extension in listOf(".dwg", ".dxf", ".dodo.json")) {
            Text(
                extension,
                Modifier
                    .background(MaterialTheme.colorScheme.surfaceContainerHigh, KeyShape)
                    .padding(horizontal = 12.dp, vertical = 6.dp),
                style = NumberStyle,
                color = MaterialTheme.colorScheme.primary,
            )
        }
    }
    OutlinedButton(onClick = { failed = !onOpenSystemSettings() }, modifier = Modifier.heightIn(min = 48.dp)) {
        Text(stringResource(R.string.links_open))
    }
    Hint(stringResource(R.string.links_guide))
    if (failed) {
        Text(
            stringResource(R.string.links_failed),
            Modifier.semantics { liveRegion = LiveRegionMode.Polite },
            style = HintStyle,
            color = MaterialTheme.colorScheme.tertiary,
        )
    }
}

@Composable
private fun AboutSection(versionName: String, onReset: () -> Unit) {
    Text(stringResource(R.string.about_version, versionName), style = ItemStyle)
    for (line in listOf(R.string.about_open, R.string.about_save, R.string.about_export)) Hint(stringResource(line))
    OutlinedButton(onClick = onReset, modifier = Modifier.heightIn(min = 48.dp)) {
        Text(stringResource(R.string.settings_reset))
    }
}

/** @param stacked 참이면 긴 선택지를 세로로 쌓는다. */
@Composable
private fun PdfSection(draft: AppSettings, stacked: Boolean, onChange: (AppSettings) -> Unit) {
    PdfSummary(draft)
    LabelChoices(R.string.setting_pdf_scope, PdfExportScope.entries, draft.pdfScope, { it.label }, stacked) {
        onChange(draft.copy(pdfScope = it))
    }
    Hint(stringResource(R.string.setting_pdf_scope_hint))
    LabelChoices(R.string.setting_pdf_orientation, PdfOrientation.entries, draft.pdfOrientation, { it.label }) {
        onChange(draft.copy(pdfOrientation = it))
    }
    Hint(stringResource(R.string.setting_pdf_orientation_hint))
    SwitchRow(R.string.setting_pdf_frame, R.string.setting_pdf_frame_hint, draft.pdfShowFrame) {
        onChange(draft.copy(pdfShowFrame = it))
    }
    LabelChoices(R.string.setting_pdf_color, PdfColorMode.entries, draft.pdfColorMode, { it.label }) {
        onChange(draft.copy(pdfColorMode = it))
    }
    Hint(stringResource(R.string.setting_pdf_color_hint))
}

/** 초안대로 내보낸 결과를 한 줄로 요약한다. 좁으면 항목 사이에서만 줄을 바꾼다. */
@Composable
private fun PdfSummary(draft: AppSettings) {
    val orientation = when (draft.pdfOrientation) {
        PdfOrientation.Auto -> R.string.pdf_summary_auto
        PdfOrientation.Landscape -> R.string.pdf_summary_landscape
        PdfOrientation.Portrait -> R.string.pdf_summary_portrait
    }
    val items = listOf(
        draft.pdfScope.label,
        orientation,
        if (draft.pdfShowFrame) R.string.pdf_summary_frame else R.string.pdf_summary_no_frame,
        draft.pdfColorMode.label,
    )
    FlowRow(
        Modifier
            .fillMaxWidth()
            .background(MaterialTheme.colorScheme.primaryContainer, KeyShape)
            .semantics(mergeDescendants = true) {}
            .padding(horizontal = 12.dp, vertical = 10.dp),
    ) {
        items.forEachIndexed { i, item ->
            Text(
                stringResource(item) + if (i < items.lastIndex) " · " else "",
                style = ItemStyle,
                color = MaterialTheme.colorScheme.onPrimaryContainer,
            )
        }
    }
}

/** 이름이 있는 값 가운데 하나를 고른다. */
@Composable
private fun <T> LabelChoices(
    @StringRes title: Int,
    values: List<T>,
    current: T,
    label: (T) -> Int,
    stacked: Boolean = false,
    onSelect: (T) -> Unit,
) {
    ChoiceGroup(stringResource(title)) { group ->
        for (value in values) {
            val name = stringResource(label(value))
            Chip(
                name,
                "$group, $name",
                value == current,
                modifier = if (stacked) Modifier.fillMaxWidth() else Modifier,
                style = ItemStyle,
            ) { onSelect(value) }
        }
    }
}

@Composable
private fun ChoiceGroup(title: String, content: @Composable (title: String) -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(title, style = ItemStyle)
        FlowRow(
            Modifier.selectableGroup(),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) { content(title) }
    }
}

@Composable
private fun NumberChoices(@StringRes title: Int, values: List<Double>, current: Double, onSelect: (Double) -> Unit) {
    ChoiceGroup(stringResource(title)) { group ->
        for (value in values) Chip(value.short(), "$group, ${value.short()}", value == current) { onSelect(value) }
    }
}

/** 고른 항목은 테두리와 체크로 함께 표시해 색만으로 구분하지 않는다. */
@Composable
private fun Chip(
    label: String,
    description: String,
    selected: Boolean,
    modifier: Modifier = Modifier,
    multiple: Boolean = false,
    style: TextStyle = if (multiple) ItemStyle else NumberStyle.copy(fontSize = 15.sp),
    onClick: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val content = if (selected) colors.onPrimaryContainer else colors.onSurface
    val action = if (multiple) {
        Modifier.toggleable(value = selected, role = Role.Checkbox) { onClick() }
    } else {
        Modifier.selectable(selected = selected, role = Role.RadioButton, onClick = onClick)
    }
    Row(
        modifier
            .choiceFrame(selected, if (selected) colors.primaryContainer else colors.surfaceContainerHigh)
            .then(action)
            .semantics { contentDescription = description }
            .heightIn(min = 48.dp)
            .widthIn(min = 56.dp)
            .padding(horizontal = 12.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp, Alignment.CenterHorizontally),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (selected) Icon(CadIcons.Check, contentDescription = null, modifier = Modifier.size(16.dp), tint = content)
        Text(label, style = style, color = content)
    }
}

@Composable
private fun SwitchRow(@StringRes label: Int, @StringRes hint: Int, checked: Boolean, onChange: (Boolean) -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .choiceFrame(selected = false, background = MaterialTheme.colorScheme.surfaceContainerHigh)
            .toggleable(value = checked, role = Role.Switch, onValueChange = onChange)
            .heightIn(min = 48.dp)
            .padding(horizontal = 12.dp, vertical = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(stringResource(label), style = ItemStyle)
            Hint(stringResource(hint))
        }
        Box { Switch(checked = checked, onCheckedChange = null) }
    }
}
