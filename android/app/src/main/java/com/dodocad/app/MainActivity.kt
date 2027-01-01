package com.dodocad.app

import android.content.ActivityNotFoundException
import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.provider.Settings
import android.view.KeyEvent
import android.view.MotionEvent
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.ManagedActivityResultLauncher
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Snackbar
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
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
import androidx.compose.ui.focus.focusTarget
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.isTraversalGroup
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.traversalIndex
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.core.content.IntentCompat
import androidx.core.net.toUri
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.dodocad.app.bridge.CadTool
import com.dodocad.app.ui.components.ArrayDialog
import com.dodocad.app.ui.components.BarButton
import com.dodocad.app.ui.components.BarColor
import com.dodocad.app.ui.components.BottomThumbToolbar
import com.dodocad.app.ui.components.CadIcons
import com.dodocad.app.ui.components.ConfirmDialog
import com.dodocad.app.ui.components.CrosshairLoupeOverlay
import com.dodocad.app.ui.components.DimensionKeypad
import com.dodocad.app.ui.components.FloatingSurface
import com.dodocad.app.ui.components.HeightSlider
import com.dodocad.app.ui.components.LayerActions
import com.dodocad.app.ui.components.LayerDialogs
import com.dodocad.app.ui.components.LaunchSplashOverlay
import com.dodocad.app.ui.components.LayerSheet
import com.dodocad.app.ui.components.PdfCaptureBar
import com.dodocad.app.ui.components.PdfOptionActions
import com.dodocad.app.ui.components.PrecisionHud
import com.dodocad.app.ui.components.PropertiesActions
import com.dodocad.app.ui.components.PropertiesSheet
import com.dodocad.app.ui.components.SettingsDialog
import com.dodocad.app.ui.components.SolidControls
import com.dodocad.app.ui.components.TabletToolRail
import com.dodocad.app.ui.components.TextInputDialog
import com.dodocad.app.ui.components.TopBarActions
import com.dodocad.app.ui.components.TopCadBar
import com.dodocad.app.ui.components.focusFrame
import com.dodocad.app.ui.input.CadShortcut
import com.dodocad.app.ui.input.onShortcutKey
import com.dodocad.app.ui.layout.WindowLayout
import com.dodocad.app.ui.theme.DodoCadTheme
import com.dodocad.app.ui.theme.KeyShape
import com.dodocad.app.ui.theme.PanelShape
import com.dodocad.app.ui.viewport.CadViewportSurface
import com.dodocad.app.viewmodel.CadPanel
import com.dodocad.app.viewmodel.CadUiState
import com.dodocad.app.viewmodel.CadViewModel
import com.dodocad.app.viewmodel.ExportKind
import kotlinx.coroutines.flow.collectLatest

class MainActivity : ComponentActivity() {
    private val viewModel: CadViewModel by viewModels()

    /** 실행 모션을 건너뛴 손짓이 끝날 때까지 도면에 닿지 않게 막는 중인지. */
    private var skipping = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val bars = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT)
        enableEdgeToEdge(statusBarStyle = bars, navigationBarStyle = bars)
        val animatorScale = Settings.Global.getFloat(contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f)
        // 프로세스가 다시 만들어지거나 최근 앱에서 돌아오면 시스템이 이미 처리한 Intent를 또 넘긴다.
        val replayed = savedInstanceState != null || intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0
        val file = if (replayed) null else fileToOpen(intent)
        viewModel.startLaunch(restored = savedInstanceState != null, animatorScale, external = file != null)
        openExternal(file)
        setContent {
            DodoCadTheme {
                Box(Modifier.fillMaxSize().onPreviewKeyEvent { onLaunchKey(it.nativeKeyEvent) }) {
                    // 작업 화면은 모션을 기다리지 않고 곧바로 표면을 만들고 그린다.
                    CadScreen(viewModel)
                    if (viewModel.launching) LaunchSplashOverlay(onFinish = viewModel::finishLaunch)
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        val file = fileToOpen(intent) ?: return
        viewModel.finishLaunch()
        openExternal(file)
    }

    /** 다른 앱이 열어 달라고 넘긴 파일(`ACTION_VIEW` 또는 `ACTION_SEND`). 지원하지 않는 요청은 `null`. */
    private fun fileToOpen(intent: Intent): Uri? {
        val uri = when (intent.action) {
            Intent.ACTION_VIEW -> intent.data
            Intent.ACTION_SEND -> IntentCompat.getParcelableExtra(intent, Intent.EXTRA_STREAM, Uri::class.java)
                ?: intent.clipData?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.uri
            else -> null
        }
        return uri?.takeIf {
            it.scheme == ContentResolver.SCHEME_CONTENT || it.scheme == ContentResolver.SCHEME_FILE
        }
    }

    /** 요청을 뷰모델에 넘기고, 화면을 다시 만들어도 되풀이하지 않도록 Intent에서 지운다. */
    private fun openExternal(file: Uri?) {
        if (file != null) viewModel.openFile(file)
        setIntent(Intent(Intent.ACTION_MAIN).setClass(this, MainActivity::class.java))
    }

    override fun dispatchTouchEvent(event: MotionEvent): Boolean {
        if (event.actionMasked == MotionEvent.ACTION_DOWN) {
            skipping = viewModel.launching
            viewModel.finishLaunch()
        }
        return skipping || super.dispatchTouchEvent(event)
    }

    override fun dispatchGenericMotionEvent(event: MotionEvent): Boolean =
        // 휠이 가려진 도면을 확대하지 않게 한다. hover는 화면 읽기 탐색에 필요해 그대로 보낸다.
        (viewModel.launching && event.actionMasked == MotionEvent.ACTION_SCROLL) ||
            super.dispatchGenericMotionEvent(event)

    /** 실행 모션 중에는 가려진 화면이 키를 받지 않게 한다. 음량이나 뒤로 가기 같은 시스템 키는 막지 않는다. */
    private fun onLaunchKey(event: KeyEvent): Boolean {
        if (!viewModel.launching || event.isSystem) return false
        if (event.action == KeyEvent.ACTION_DOWN && event.keyCode in SKIP_KEYS) viewModel.finishLaunch()
        return true
    }

    /** 초점이 있는 화면 요소가 쓰지 않은 키만 온다. 대화상자와 메뉴는 별도 창이라 여기에 오지 않는다. */
    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean =
        onLaunchKey(event) || viewModel.onShortcutKey(event) || super.onKeyDown(keyCode, event)

    override fun onStop() {
        super.onStop()
        viewModel.finishLaunch()
        viewModel.autosave()
    }

    private companion object {
        val SKIP_KEYS = setOf(
            KeyEvent.KEYCODE_ESCAPE,
            KeyEvent.KEYCODE_ENTER,
            KeyEvent.KEYCODE_NUMPAD_ENTER,
            KeyEvent.KEYCODE_DPAD_CENTER,
            KeyEvent.KEYCODE_SPACE,
        )
    }
}

@Composable
private fun CadScreen(viewModel: CadViewModel) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    if (state.failed) {
        Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background), Alignment.Center) {
            Text(stringResource(R.string.native_failed), color = MaterialTheme.colorScheme.error)
        }
        return
    }

    val snackbar = remember { SnackbarHostState() }
    val undoLabel = stringResource(R.string.undo)
    val detailsLabel = stringResource(R.string.details)
    LaunchedEffect(viewModel) {
        viewModel.messages.collectLatest { message ->
            // 새 소식이 오면 이전 알림은 바로 닫힌다. 표시 시간은 접근성 설정에 따라 늘어난다.
            val hasDetails = message.details.isNotEmpty()
            val result = snackbar.showSnackbar(
                message = message.text,
                actionLabel = if (message.offerUndo) undoLabel else detailsLabel.takeIf { hasDetails },
                withDismissAction = message.error || hasDetails,
                duration = if (message.error || hasDetails) SnackbarDuration.Long else SnackbarDuration.Short,
            )
            if (result == SnackbarResult.ActionPerformed) {
                if (message.offerUndo) viewModel.undo() else viewModel.showDetails(message.details)
            }
        }
    }

    val actions = rememberFileActions(viewModel)
    // 대화상자가 열려 있으면 뒤로 가기는 그 창만 닫는다.
    BackHandler(enabled = state.canGoBack && !state.modalOpen) { viewModel.back() }

    val inspectorFocus = remember { FocusRequester() }
    val workspaceFocus = remember { FocusRequester() }
    var focusInside by remember { mutableStateOf(false) }
    val keypadOpen = state.panel == CadPanel.Keypad
    // 키패드가 사라지며 초점을 잃으면 다음 Enter가 엉뚱한 버튼을 누르므로 작업 화면이 돌려받는다.
    LaunchedEffect(keypadOpen) {
        if (!keypadOpen && !focusInside) workspaceFocus.requestFocus()
    }
    BoxWithConstraints(
        Modifier
            .fillMaxSize()
            .onFocusChanged { focusInside = it.hasFocus }
            .focusRequester(workspaceFocus)
            .focusTarget()
            .background(MaterialTheme.colorScheme.background)
            // 초점이 있는 버튼이 Esc를 초점 이동으로 쓰기 전에 먼저 받는다.
            .onPreviewKeyEvent { key -> viewModel.onShortcutKey(key.nativeKeyEvent) { it == CadShortcut.Back } },
    ) {
        val layout = WindowLayout.of(maxWidth, maxHeight)
        SideEffect { viewModel.setLayout(layout) }
        CadWorkspace(
            // 창 유형이 바뀐 첫 프레임부터 도크 너비를 반영해 표면 크기가 두 번 바뀌지 않게 한다.
            state = state.on(layout),
            viewModel = viewModel,
            layout = layout,
            narrow = maxWidth < 420.dp,
            windowHeight = maxHeight,
            actions = actions,
            snackbar = snackbar,
            inspectorFocus = inspectorFocus,
        )
    }

    state.hud.textPrompt?.let { prompt ->
        TextInputDialog(
            prompt = prompt,
            defaultHeightMm = state.settings.textHeightMm,
            layerName = state.layers.run { layers.firstOrNull { it.id == activeId }?.name.orEmpty() },
            error = state.textError,
            busy = state.placingText,
            onSubmit = viewModel::submitText,
            onCancel = viewModel::cancelText,
        )
    }

    LayerDialogs(state, rememberLayerActions(viewModel))

    state.hud.selectionSummary?.takeIf { state.arrayOpen }?.let { summary ->
        ArrayDialog(
            summary = summary,
            busy = state.acting,
            error = state.arrayError,
            onApply = viewModel::applyArray,
            onEdit = viewModel::clearArrayError,
            onClose = viewModel::closeArray,
        )
    }

    if (state.confirmingDraft) {
        ConfirmDialog(
            title = stringResource(R.string.draft_title),
            message = stringResource(R.string.draft_message),
            confirm = stringResource(R.string.draft_discard),
            cancel = stringResource(R.string.draft_keep),
            onConfirm = viewModel::discardDraft,
            onCancel = viewModel::keepDraft,
        )
    }

    if (state.opening) OpeningOverlay()

    if (state.settingsOpen) {
        val context = LocalContext.current
        SettingsDialog(
            settings = state.settings,
            versionName = remember(context) { context.versionName() },
            onApply = viewModel::saveSettings,
            onClose = viewModel::closeSettings,
            onOpenSystemSettings = context::openAppSettings,
        )
    }

    if (state.detailsOpen) {
        AlertDialog(
            onDismissRequest = viewModel::closeDetails,
            title = { Text(stringResource(R.string.details_title)) },
            text = {
                Column(Modifier.verticalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
                    for (line in state.details) Text(line)
                }
            },
            confirmButton = {
                TextButton(onClick = viewModel::closeDetails, modifier = Modifier.heightIn(min = 48.dp)) {
                    Text(stringResource(R.string.close))
                }
            },
        )
    }

    if (state.confirmingDiscard) {
        ConfirmDialog(
            title = stringResource(R.string.discard_title),
            message = stringResource(R.string.discard_message),
            confirm = stringResource(R.string.discard_confirm),
            onConfirm = viewModel::confirmDiscard,
            onCancel = viewModel::cancelDiscard,
        )
    }
}

@Composable
private fun rememberLayerActions(viewModel: CadViewModel): LayerActions = remember(viewModel) {
    LayerActions(
        change = viewModel::setLayer,
        open = viewModel::openLayerDialog,
        close = viewModel::closeLayerDialog,
        add = viewModel::addLayer,
        update = viewModel::updateLayer,
        delete = viewModel::deleteLayer,
        edited = viewModel::clearLayerError,
    )
}

/** 도면을 읽는 동안 조작을 막는다. 키보드 단축키는 `CadKeyboardShortcuts.allowed`가 막는다. */
@Composable
private fun OpeningOverlay() {
    Box(
        Modifier
            .fillMaxSize()
            .background(MaterialTheme.colorScheme.background.copy(alpha = 0.6f))
            .consumePointers(),
        contentAlignment = Alignment.Center,
    ) {
        Surface(shape = PanelShape, color = MaterialTheme.colorScheme.surfaceContainer) {
            Column(Modifier.width(240.dp).padding(16.dp), Arrangement.spacedBy(12.dp)) {
                Text(
                    stringResource(R.string.opening),
                    Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                    style = MaterialTheme.typography.titleMedium,
                )
                LinearProgressIndicator(Modifier.fillMaxWidth())
            }
        }
    }
}

/** 아래 화면으로 터치가 새지 않게 막는다. */
private fun Modifier.consumePointers(): Modifier = pointerInput(Unit) {
    awaitPointerEventScope {
        while (true) awaitPointerEvent().changes.forEach { it.consume() }
    }
}

private fun Context.versionName(): String = packageManager.getPackageInfo(packageName, 0).versionName.orEmpty()

/** 이 앱의 정보 화면을 열고, 없으면 기본 앱 목록을 연다. 제조사에 따라 둘 다 없을 수 있다. */
private fun Context.openAppSettings(): Boolean = listOf(
    Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, "package:$packageName".toUri()),
    Intent(Settings.ACTION_MANAGE_DEFAULT_APPS_SETTINGS),
).any { intent ->
    try {
        startActivity(intent)
        true
    } catch (_: ActivityNotFoundException) {
        false
    } catch (_: SecurityException) {
        false
    }
}

/**
 * 창 유형에 맞춘 작업 화면.
 *
 * 도면 표면은 유형이 바뀌어도 같은 자리에 두어 다시 만들지 않는다. 넓은 태블릿은 레일·도면·도크를 나란히 두고,
 * 나머지는 화면을 채운 도면 위에 막대와 패널을 겹친다.
 */
@Composable
private fun CadWorkspace(
    state: CadUiState,
    viewModel: CadViewModel,
    layout: WindowLayout,
    narrow: Boolean,
    windowHeight: Dp,
    actions: TopBarActions,
    snackbar: SnackbarHostState,
    inspectorFocus: FocusRequester,
) {
    val compact = layout == WindowLayout.CompactLandscape
    val expanded = layout == WindowLayout.ExpandedTablet
    val open = state.panel != CadPanel.None
    val barInsets = WindowInsets.safeDrawing
    // 영역을 지정하는 동안에는 배치를 그대로 두고 도면 밖의 조작만 막는다.
    val capturing = state.hud.capturingPdf
    val menuFocus = remember { FocusRequester() }
    var captured by remember { mutableStateOf(false) }
    LaunchedEffect(capturing) {
        if (captured && !capturing) menuFocus.requestFocus()
        captured = capturing
    }
    val density = LocalDensity.current
    val keyboard = with(density) { WindowInsets.ime.getBottom(this).toDp() }
    // 속성을 입력하는 동안에는 도구 막대를 접어 낮은 화면에서도 입력란과 적용 버튼에 자리를 준다.
    val typing = state.panel == CadPanel.Properties && keyboard > 0.dp
    val propertiesFocus = remember { FocusRequester() }
    var shownPanel by remember { mutableStateOf(state.panel) }
    LaunchedEffect(state.panel) {
        // 닫은 속성 시트의 초점은 시트를 열었던 버튼이 돌려받는다. 넓은 태블릿과 3D에는 그 버튼이 없다.
        val closed = shownPanel == CadPanel.Properties && state.panel == CadPanel.None
        if (closed && !expanded && !state.hud.solid && !capturing) propertiesFocus.requestFocus()
        shownPanel = state.panel
    }
    val colors = MaterialTheme.colorScheme
    val panelColor = if (state.panel == CadPanel.Properties) BarColor else colors.surfaceContainer
    val belowTopBar = if (expanded) {
        Modifier.windowInsetsPadding(barInsets.only(WindowInsetsSides.Top)).padding(top = layout.topBar)
    } else {
        Modifier
    }

    Row(Modifier.fillMaxSize().then(belowTopBar)) {
        if (expanded) {
            TabletToolRail(
                state,
                onTab = viewModel::selectTab,
                onTool = viewModel::selectTool,
                modifier = Modifier
                    .background(colors.surface)
                    .windowInsetsPadding(barInsets.only(WindowInsetsSides.Start + WindowInsetsSides.Bottom))
                    .locked(capturing),
            )
        }
        Box(Modifier.weight(1f).fillMaxHeight()) {
            // 영역은 펜 전용 설정과 관계없이 손가락으로도 지정한다.
            CadViewportSurface(viewModel, state.settings.penOnly && !capturing, Modifier.fillMaxSize())
            CrosshairLoupeOverlay(
                state.hud,
                state.settings.coordinateDecimals,
                onBadge = viewModel::openKeypad,
                modifier = Modifier.fillMaxSize(),
            )
            if (expanded) {
                val sides = if (open) WindowInsetsSides.Bottom else WindowInsetsSides.Bottom + WindowInsetsSides.End
                CanvasControls(
                    state,
                    viewModel,
                    tablet = true,
                    actions.savePdfArea,
                    snackbar,
                    propertiesFocus = null,
                    Modifier.windowInsetsPadding(barInsets.only(sides)),
                )
            }
        }
        layout.panelWidth?.takeIf { expanded && open }?.let { width ->
            Panel(
                state,
                viewModel,
                layout,
                inspectorFocus,
                Modifier
                    .background(panelColor)
                    .windowInsetsPadding(barInsets.only(WindowInsetsSides.End + WindowInsetsSides.Bottom))
                    .width(width)
                    .fillMaxHeight()
                    .locked(capturing),
            )
        }
    }

    Column(Modifier.fillMaxSize()) {
        Surface(
            Modifier.fillMaxWidth().semantics {
                isTraversalGroup = true
                traversalIndex = -1f
            },
            color = colors.surface,
        ) {
            Column(Modifier.windowInsetsPadding(barInsets.only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal))) {
                TopCadBar(state, layout, narrow, actions, inspectorFocus, menuFocus, Modifier.locked(capturing))
                if (state.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
            }
        }
        if (expanded) return@Column
        Box(Modifier.weight(1f).fillMaxWidth()) {
            val inside = Modifier.windowInsetsPadding(barInsets.only(WindowInsetsSides.Horizontal))
            CanvasControls(state, viewModel, layout.isTablet, actions.savePdfArea, snackbar, propertiesFocus, inside)
            layout.panelWidth?.takeIf { open }?.let { width ->
                if (layout.isTablet) {
                    // 패널 밖을 누르면 닫기만 하고 도면에는 전달하지 않는다.
                    Box(
                        Modifier.fillMaxSize().clickable(
                            interactionSource = null,
                            indication = null,
                            onClickLabel = stringResource(R.string.close),
                            onClick = viewModel::closePanel,
                        ),
                    )
                }
                Panel(
                    state,
                    viewModel,
                    layout,
                    inspectorFocus,
                    Modifier
                        .align(Alignment.TopEnd)
                        .then(inside)
                        .padding(12.dp)
                        .width(width)
                        .fillMaxHeight()
                        .panelFrame(panelColor),
                )
            }
        }
        if (open && layout.panelWidth == null) {
            val aboveKeyboard = windowHeight - with(density) { barInsets.getTop(this).toDp() } - layout.topBar - keyboard
            val sheetHeight = if (typing) minOf(windowHeight * SHEET_FRACTION, aboveKeyboard) else windowHeight * SHEET_FRACTION
            Panel(
                state,
                viewModel,
                layout,
                inspectorFocus,
                Modifier.fillMaxWidth().heightIn(max = sheetHeight).panelFrame(panelColor),
            )
        }
        if (typing) {
            Spacer(Modifier.windowInsetsPadding(barInsets.only(WindowInsetsSides.Bottom)))
            return@Column
        }
        Surface(Modifier.fillMaxWidth(), color = colors.surface) {
            BottomThumbToolbar(
                state = state,
                compact = compact,
                showHeight = !layout.isTablet,
                onTab = viewModel::selectTab,
                onTool = viewModel::selectTool,
                onHeight = viewModel::setHeight,
                onHeightInput = viewModel::openKeypad,
                modifier = Modifier
                    .windowInsetsPadding(barInsets.only(WindowInsetsSides.Bottom + WindowInsetsSides.Horizontal))
                    .locked(capturing),
            )
        }
    }
}

/** 흐리게 보이며 터치·키보드 실행·화면 읽기를 받지 않게 한다. 자식이 처리하기 전에 가로챈다. */
private fun Modifier.locked(locked: Boolean): Modifier = if (!locked) this else this
    .alpha(0.45f)
    .clearAndSetSemantics {}
    .onPreviewKeyEvent { it.key == Key.Enter || it.key == Key.NumPadEnter || it.key == Key.Spacebar || it.key == Key.DirectionCenter }
    .pointerInput(Unit) {
        awaitPointerEventScope {
            while (true) awaitPointerEvent(PointerEventPass.Initial).changes.forEach { it.consume() }
        }
    }

/**
 * PDF 캡처 막대, 도면 가장자리의 좌표 표시줄, 맞춤·입력 버튼과 알림. 3D에서는 모델 요약과 표준 시점, 태블릿의 높이 막대.
 *
 * @param propertiesFocus 속성 버튼의 초점. 속성을 도크의 탭으로 여는 배치에서는 `null`이며 버튼도 없다.
 */
@Composable
private fun CanvasControls(
    state: CadUiState,
    viewModel: CadViewModel,
    tablet: Boolean,
    onSavePdf: () -> Unit,
    snackbar: SnackbarHostState,
    propertiesFocus: FocusRequester?,
    modifier: Modifier,
) {
    val capturing = state.hud.capturingPdf
    if (state.hud.solid) {
        SolidControls(
            state.hud.solidSummary,
            state.hud.viewPreset,
            onPreset = viewModel::setView3D,
            fit = { BarButton(CadIcons.Fit, R.string.tool_fit) { viewModel.selectTool(CadTool.Fit) } },
            // 휴대전화에서는 하단 도구 막대에 높이가 있다.
            height = if (!tablet) {
                null
            } else {
                { FloatingSurface { HeightSlider(state.hud.heightMm, viewModel::setHeight, viewModel::openKeypad) } }
            },
            snackbar = { CanvasSnackbar(snackbar) },
            modifier = modifier.padding(12.dp),
        )
        return
    }
    Box(modifier.fillMaxSize().padding(12.dp)) {
        if (!capturing) {
            PrecisionHud(
                state.hud,
                state.settings.coordinateDecimals,
                onInput = viewModel::openKeypad,
                // 상태 줄이 길거나 도크를 열어 좁아진 도면에서도 오른쪽 버튼과 겹치지 않게 한다.
                modifier = Modifier.align(Alignment.BottomStart).padding(end = 60.dp),
            )
        }
        Column(Modifier.align(Alignment.BottomEnd)) {
            BarButton(CadIcons.Fit, R.string.tool_fit) { viewModel.selectTool(CadTool.Fit) }
            if (!capturing) {
                BarButton(CadIcons.Keypad, R.string.keypad, active = state.panel == CadPanel.Keypad) {
                    viewModel.togglePanel(CadPanel.Keypad)
                }
                if (propertiesFocus != null) {
                    PropertiesButton(
                        state.hud.selection.size,
                        active = state.panel == CadPanel.Properties,
                        Modifier.focusRequester(propertiesFocus),
                    ) { viewModel.togglePanel(CadPanel.Properties) }
                }
            }
        }
        Column(Modifier.align(Alignment.TopCenter), horizontalAlignment = Alignment.CenterHorizontally) {
            if (capturing) {
                val pdfOptions = remember(viewModel) {
                    PdfOptionActions(viewModel::nextPdfOrientation, viewModel::togglePdfFrame, viewModel::togglePdfColor)
                }
                PdfCaptureBar(
                    state.hud,
                    state.pdfOptions,
                    state.busy,
                    onOption = pdfOptions,
                    onSave = onSavePdf,
                    onRetry = viewModel::retryPdfArea,
                    onCancel = viewModel::cancelPdfArea,
                )
            }
            CanvasSnackbar(snackbar)
        }
    }
}

@Composable
private fun CanvasSnackbar(state: SnackbarHostState) {
    val colors = MaterialTheme.colorScheme
    SnackbarHost(state) { data ->
        Snackbar(
            snackbarData = data,
            containerColor = colors.surfaceContainerHigh,
            contentColor = colors.onSurface,
            actionColor = colors.primary,
            dismissActionContentColor = colors.onSurfaceVariant,
        )
    }
}

@Composable
private fun propertiesLabel(selected: Int): String =
    if (selected > 0) stringResource(R.string.properties_selected, selected) else stringResource(R.string.properties)

/** 선택이 있음을 알리는 점. 개수는 접근성 이름이 읽는다. */
@Composable
private fun SelectionDot(modifier: Modifier = Modifier) =
    Box(modifier.size(6.dp).background(MaterialTheme.colorScheme.primary, CircleShape))

@Composable
private fun PropertiesButton(selected: Int, active: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val description = propertiesLabel(selected)
    IconButton(
        onClick = onClick,
        modifier = modifier.size(48.dp),
        colors = IconButtonDefaults.iconButtonColors(contentColor = if (active) colors.primary else colors.onSurface),
    ) {
        Box(Modifier.size(28.dp), Alignment.Center) {
            Icon(CadIcons.Properties, contentDescription = description, modifier = Modifier.size(22.dp))
            if (selected > 0) SelectionDot(Modifier.align(Alignment.TopEnd))
        }
    }
}

@Composable
private fun Modifier.panelFrame(color: Color): Modifier = this
    .background(color, PanelShape)
    .border(1.dp, MaterialTheme.colorScheme.outlineVariant, PanelShape)

/** 레이어, 속성 또는 키패드 패널. 아래 도면으로 터치가 새지 않게 막는다. */
@Composable
private fun Panel(
    state: CadUiState,
    viewModel: CadViewModel,
    layout: WindowLayout,
    inspectorFocus: FocusRequester,
    modifier: Modifier,
) {
    Column(
        modifier.consumePointers(),
    ) {
        val keypadTitle = if (state.hud.awaitingScale) R.string.scale_input else R.string.keypad
        val collapse = @Composable {
            BarButton(CadIcons.Collapse, R.string.inspector_collapse) {
                // 사라질 버튼 대신 인스펙터를 다시 열 버튼으로 초점을 옮긴다.
                viewModel.guardDraft {
                    inspectorFocus.requestFocus()
                    viewModel.closePanel()
                }
            }
        }
        // 큰 글꼴에서는 세 탭이 한 줄을 모두 쓰도록 접기를 위로 올린다.
        val largeText = layout.isTablet && LocalDensity.current.fontScale >= LARGE_FONT_SCALE
        if (largeText) Box(Modifier.align(Alignment.End).padding(end = 12.dp)) { collapse() }
        Row(
            Modifier.fillMaxWidth().padding(start = if (layout.isTablet) 12.dp else 16.dp, end = if (layout.isTablet) 12.dp else 0.dp),
            horizontalArrangement = if (layout.isTablet) Arrangement.spacedBy(4.dp) else Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (layout.isTablet) {
                InspectorTabs(state, viewModel::showPanel, Modifier.weight(1f))
                if (!largeText) collapse()
            } else {
                Text(
                    stringResource(
                        when (state.panel) {
                            CadPanel.Layers -> R.string.layers
                            CadPanel.Properties -> R.string.properties
                            CadPanel.Keypad, CadPanel.None -> keypadTitle
                        },
                    ),
                    style = MaterialTheme.typography.titleMedium,
                    color = MaterialTheme.colorScheme.onSurface,
                )
                BarButton(CadIcons.Close, R.string.close, onClick = viewModel::closePanel)
            }
        }
        when (state.panel) {
            CadPanel.Layers -> LayerSheet(
                state.layers,
                state.layerDialog,
                rememberLayerActions(viewModel),
                Modifier.weight(1f, fill = false),
            )

            CadPanel.Properties -> {
                val actions = remember(viewModel) {
                    PropertiesActions(
                        selectAll = viewModel::selectAll,
                        clearSelection = viewModel::clearSelection,
                        setLayer = viewModel::setEntityLayer,
                        setConstruction = viewModel::setEntityConstruction,
                        edit = viewModel::editProperty,
                        apply = viewModel::updateEntity,
                        join = viewModel::joinSelection,
                        explode = viewModel::explodeSelection,
                        setClosed = viewModel::setPolylineClosed,
                        openArray = viewModel::openArray,
                        typing = viewModel::setTyping,
                    )
                }
                PropertiesSheet(state, actions, Modifier.weight(1f, fill = false))
            }

            CadPanel.Keypad, CadPanel.None -> DimensionKeypad(
                state.keypad,
                state.keypadInvalid,
                onKey = viewModel::pressKeypad,
                onField = viewModel::selectKeypadField,
                onHardwareKey = { key -> viewModel.onShortcutKey(key) { it is CadShortcut.Keypad } },
                modifier = Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()),
            )
        }
    }
}

/** 하단 시트가 차지할 수 있는 창 높이의 비율. */
private const val SHEET_FRACTION = 0.55f
private const val LARGE_FONT_SCALE = 1.3f
private val TABS = listOf(
    CadPanel.Layers to R.string.layers,
    CadPanel.Properties to R.string.properties,
    CadPanel.Keypad to R.string.inspector_keypad,
)

/** 태블릿 인스펙터의 레이어 | 속성 | 키패드 전환. 3D에서는 속성을 쓰지 않는다. */
@Composable
private fun InspectorTabs(state: CadUiState, onSelect: (CadPanel) -> Unit, modifier: Modifier) {
    val colors = MaterialTheme.colorScheme
    Row(modifier.selectableGroup().padding(vertical = 4.dp), Arrangement.spacedBy(4.dp)) {
        for ((tab, label) in TABS) {
            val selected = tab == state.panel
            val properties = tab == CadPanel.Properties
            val enabled = !properties || !state.hud.solid
            val count = if (properties) state.hud.selection.size else 0
            val description = if (properties) propertiesLabel(count) else stringResource(label)
            Row(
                modifier = Modifier
                    .weight(1f)
                    .alpha(if (enabled) 1f else 0.45f)
                    .heightIn(min = 48.dp)
                    .focusFrame(KeyShape)
                    .clip(KeyShape)
                    .background(if (selected) colors.primaryContainer else Color.Transparent)
                    .selectable(selected = selected, enabled = enabled, role = Role.Tab) { onSelect(tab) }
                    .semantics { contentDescription = description },
                horizontalArrangement = Arrangement.spacedBy(4.dp, Alignment.CenterHorizontally),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    stringResource(label),
                    // 보이는 글자 대신 선택 수까지 담은 이름을 읽는다.
                    Modifier.weight(1f, fill = false).clearAndSetSemantics {},
                    style = MaterialTheme.typography.titleMedium,
                    color = if (selected) colors.onPrimaryContainer else colors.onSurface,
                    textAlign = TextAlign.Center,
                )
                if (count > 0) SelectionDot()
            }
        }
    }
}

@Composable
private fun rememberFileActions(viewModel: CadViewModel): TopBarActions {
    // 형식은 내용으로 정하므로 '열기'와 '가져오기'가 같은 선택기를 쓴다.
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri: Uri? ->
        uri?.let(viewModel::openFile)
    }
    val exporters: Map<ExportKind, ManagedActivityResultLauncher<String, Uri?>> =
        ExportKind.entries.associateWith { kind ->
            rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument(kind.mime)) { uri: Uri? ->
                // PDF는 저장창을 취소해도 기다리던 요청을 거둬야 한다.
                if (kind == ExportKind.Pdf) viewModel.finishPdfExport(uri) else uri?.let { viewModel.exportTo(it, kind) }
            }
        }
    // 도면 파일의 MIME은 파일 앱마다 달라 확장자로 거를 수 없으므로 모든 형식을 허용한다.
    val pick = { picker.launch(arrayOf("*/*")) }
    val export = { kind: ExportKind -> exporters.getValue(kind).launch(viewModel.suggestedName(kind)) }
    val savePdf = {
        try {
            export(ExportKind.Pdf)
        } catch (_: ActivityNotFoundException) {
            viewModel.failPdfExport()
        }
    }
    return TopBarActions(
        newDocument = viewModel::newDocument,
        openSample = viewModel::openSample,
        open = pick,
        importDrawing = pick,
        export = export,
        exportPdf = { if (viewModel.startPdfExport()) savePdf() },
        exportPdfArea = viewModel::startPdfArea,
        savePdfArea = { if (viewModel.savePdfArea()) savePdf() },
        setSolid = viewModel::setSolid,
        undo = viewModel::undo,
        redo = viewModel::redo,
        setSnap = viewModel::setSnap,
        setGridStep = viewModel::setGridStep,
        setGridVisible = viewModel::setGridVisible,
        toggleLayers = { viewModel.togglePanel(CadPanel.Layers) },
        toggleInspector = viewModel::toggleInspector,
        setHaptics = viewModel::setHaptics,
        setPenOnly = viewModel::setPenOnly,
        openSettings = viewModel::openSettings,
    )
}
