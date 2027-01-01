package com.dodocad.app.viewmodel

import android.annotation.SuppressLint
import android.app.Application
import android.content.ContentResolver
import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import android.util.AtomicFile
import android.view.Surface
import androidx.annotation.StringRes
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.viewModelScope
import com.dodocad.app.R
import com.dodocad.app.bridge.CadError
import com.dodocad.app.bridge.CadJson
import com.dodocad.app.bridge.CadNativeBridge
import com.dodocad.app.bridge.CadResponse
import com.dodocad.app.bridge.CadTool
import com.dodocad.app.bridge.CadTouchEvent
import com.dodocad.app.bridge.DimensionField
import com.dodocad.app.bridge.HudState
import com.dodocad.app.bridge.LayerLineType
import com.dodocad.app.bridge.LayerProperty
import com.dodocad.app.bridge.LayerState
import com.dodocad.app.bridge.SnapKind
import com.dodocad.app.bridge.ViewPreset
import com.dodocad.app.ui.components.KeypadState
import com.dodocad.app.ui.layout.WindowLayout
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileNotFoundException
import java.io.IOException
import java.io.InputStream
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.concurrent.thread
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

enum class ToolTab(@param:StringRes val label: Int, val tools: List<CadTool>) {
    Draw(
        R.string.tab_draw,
        listOf(
            CadTool.Select, CadTool.Line, CadTool.Polyline, CadTool.Circle, CadTool.Arc, CadTool.Rectangle,
            CadTool.Text,
        ),
    ),
    Edit(
        R.string.tab_edit,
        listOf(
            CadTool.Move, CadTool.Copy, CadTool.Rotate, CadTool.Scale, CadTool.Mirror, CadTool.Offset, CadTool.Trim,
            CadTool.Extend, CadTool.Fillet, CadTool.Chamfer, CadTool.Delete,
        ),
    ),
    Measure(R.string.tab_measure, listOf(CadTool.Distance, CadTool.Angle, CadTool.Radius, CadTool.Area)),
    Solid(R.string.tab_solid, listOf(CadTool.Extrude, CadTool.Orbit, CadTool.Fit)),
}

enum class CadPanel { None, Layers, Properties, Keypad }

enum class ExportKind(val mime: String, val extension: String) {
    Document("application/json", ".dodo.json"),
    Dxf("application/dxf", ".dxf"),
    Stl("model/stl", ".stl"),
    Pdf("application/pdf", ".pdf"),
    ;

    /** 저장 창에 제안할 이름. 제목에 이미 확장자가 있으면 겹쳐 붙이지 않는다. */
    fun fileName(title: String): String =
        if (title.endsWith(extension, ignoreCase = true)) title else title + extension
}

/** 열려 있는 레이어 창. 회전하거나 패널이 닫혀도 대상과 단축키 차단이 함께 남도록 상태로 둔다. */
sealed interface LayerDialog {
    data object None : LayerDialog
    data object Add : LayerDialog
    data class Edit(val layerId: Long) : LayerDialog
    data class Delete(val layerId: Long) : LayerDialog

    /** 대상이 아직 있어 창을 보일 수 있는지. */
    fun fits(layers: LayerState): Boolean = when (this) {
        None, Add -> true
        is Edit -> layers.layers.any { it.id == layerId && it.editable }
        is Delete -> layers.layers.any { it.id == layerId } && layers.deletionTarget(layerId) != null
    }

    fun save(): String? = when (this) {
        None -> null
        Add -> "add"
        is Edit -> "edit:$layerId"
        is Delete -> "delete:$layerId"
    }

    companion object {
        /** 읽을 수 없으면 닫힌 상태다. */
        fun restore(saved: String?): LayerDialog {
            if (saved == "add") return Add
            val id = saved?.substringAfter(':', "")?.toLongOrNull() ?: return None
            return when (saved.substringBefore(':')) {
                "edit" -> Edit(id)
                "delete" -> Delete(id)
                else -> None
            }
        }
    }
}

/**
 * 결합이나 분해의 결과. 네이티브는 바뀌었는지만 알리므로 앞뒤 HUD의 개수로 센다.
 *
 * @property sources 새 객체로 바뀐 원본 수.
 * @property results 새로 생겨 선택된 수.
 * @property skipped 선택했지만 그대로 남은 수.
 */
data class RebuildResult(val sources: Int, val results: Int, val skipped: Int) {
    companion object {
        fun of(before: HudState, after: HudState): RebuildResult {
            val results = after.selection.size
            val sources = (before.entityCount - after.entityCount + results).coerceIn(0, before.selection.size)
            return RebuildResult(sources, results, before.selection.size - sources)
        }
    }
}

/** 현재 도면을 바꾸는 요청. 메뉴·파일 선택기·외부 앱이 같은 확인 절차를 거친다. */
private sealed interface Replacement {
    data object New : Replacement
    data object Sample : Replacement
    data class File(val uri: Uri) : Replacement
}

/** 사용자에게 그대로 보여 줄 수 있는 읽기 실패. */
private class UnreadableFile(@param:StringRes val reason: Int) : IOException()

data class CadUiState(
    val hud: HudState = HudState(),
    val layers: LayerState = LayerState(),
    val tab: ToolTab = ToolTab.Draw,
    val panel: CadPanel = CadPanel.None,
    /** 접은 인스펙터를 다시 열 때 보일 탭. */
    val lastPanel: CadPanel = CadPanel.Layers,
    /** 창 크기를 아직 모르면 `null`. */
    val layout: WindowLayout? = null,
    /** 확정하지 않은 키패드 입력과 마지막 확정이 거부됐는지. */
    val keypadDraft: KeypadState? = null,
    val keypadInvalid: Boolean = false,
    val title: String = "",
    val savedRevision: String = "",
    val busy: Boolean = false,
    /** 새 도면을 읽는 중이라 조작을 막는지. */
    val opening: Boolean = false,
    /** 저장하지 않은 변경을 버릴지 묻는 중인지. */
    val confirmingDiscard: Boolean = false,
    /** 문자 배치의 응답을 기다리는 중인지와 마지막으로 거부된 이유. */
    val placingText: Boolean = false,
    val textError: CadError? = null,
    val settings: AppSettings = AppSettings(),
    val settingsOpen: Boolean = false,
    /** 영역 출력에만 쓰는 임시 옵션. 캡처를 시작할 때 설정에서 복사하고 끝나면 버린다. */
    val pdfOptions: PdfQuickOptions? = null,
    /** 선택·속성·배열 요청의 응답을 기다리는 중이라 다시 누를 수 없는지. */
    val acting: Boolean = false,
    /** 속성 입력란에 초점이 있는지. */
    val typing: Boolean = false,
    /** 고치는 중인 치수와 마지막으로 거부된 이유. */
    val propertyDraft: PropertyDraft? = null,
    val propertyError: CadError? = null,
    /** 적용하지 않은 치수를 버릴지 묻는 중인지. */
    val confirmingDraft: Boolean = false,
    val arrayOpen: Boolean = false,
    val arrayError: CadError? = null,
    val layerDialog: LayerDialog = LayerDialog.None,
    val layerError: CadError? = null,
    /** '자세히'로 연 경고 목록. 비어 있으면 닫힌 상태다. */
    val details: List<String> = emptyList(),
    val failed: Boolean = false,
) {
    val detailsOpen: Boolean get() = details.isNotEmpty()

    /** 도면을 가리는 대화상자가 하나라도 열려 있는지. 열린 동안에는 키와 뒤로 가기를 도면에 전달하지 않는다. */
    val modalOpen: Boolean
        get() = settingsOpen || confirmingDiscard || confirmingDraft || arrayOpen || hud.textPrompt != null ||
            detailsOpen || layerDialog != LayerDialog.None

    /** 적용하지 않은 치수가 있는지. 있는 동안에는 속성 패널을 떠나기 전에 확인을 받는다. */
    val draftDirty: Boolean get() = propertyDraft?.dirty == true

    /** 버튼과 단축키가 함께 쓰는 결합·분해의 조건. 적용하지 않은 치수가 있으면 먼저 처리하게 한다. */
    val canJoin: Boolean get() = canRebuild && hud.selectionSummary?.canJoin == true
    val canExplode: Boolean get() = canRebuild && hud.selectionSummary?.canExplode == true
    private val canRebuild: Boolean get() = !hud.solid && !acting && !draftDirty

    val dirty: Boolean get() = savedRevision.isNotEmpty() && hud.docRevision != savedRevision

    /** 인스펙터가 도면을 가리지 않는 고정 열인지. 도구를 바꾸거나 뒤로 가도 닫지 않는다. */
    val docked: Boolean get() = layout == WindowLayout.ExpandedTablet

    val canGoBack: Boolean
        get() = draftDirty || (panel != CadPanel.None && !docked) || hud.solid || hud.pending ||
            hud.tool != CadTool.Select || hud.selection.isNotEmpty()

    /** 키패드에 보일 값. 도크는 고치기 전까지 도면을 따르고, 오버레이는 연 순간의 값을 유지한다. */
    val keypad: KeypadState
        get() {
            val latest = KeypadState.of(hud)
            val draft = keypadDraft ?: return latest
            return if (docked || draft.fields != latest.fields) draft.resume(latest) else draft
        }

    /**
     * 네이티브의 새 상태를 받는다. 바뀌지 않은 쪽은 `null`이며 그대로 둔다.
     *
     * 네이티브가 영역 지정을 끝냈으면(저장, 다른 도면 열기) 임시 출력 옵션도 버린다.
     */
    fun receive(change: NativeStateReader.Change): CadUiState {
        val next = change.hud ?: hud
        val entity = next.selectionSummary?.entity
        // 고른 객체나 그 치수가 바뀌었으면 이전 값에서 시작한 초안은 쓸 수 없다.
        val draft = propertyDraft?.takeIf { it.entity == entity }
        // 대상이 사라진 레이어 창은 닫고 목록으로 돌아간다. 목록을 아직 받지 못했으면 기다린다.
        val dialog = if (change.layers == null || layerDialog.fits(change.layers)) layerDialog else LayerDialog.None
        val updated = copy(
            hud = next,
            layers = change.layers ?: layers,
            layerDialog = dialog,
            layerError = layerError.takeIf { dialog == layerDialog },
            // 자리가 바뀌거나 사라지면 이전 문자의 오류를 남기지 않는다.
            textError = textError.takeIf { next.textPrompt == hud.textPrompt },
            pdfOptions = pdfOptions.takeUnless { hud.capturingPdf && !next.capturingPdf },
            propertyDraft = draft,
            propertyError = propertyError.takeIf { draft != null },
            arrayOpen = arrayOpen && next.selectionSummary != null,
        )
        // 속성은 2D 전용이다.
        return if (next.solid && updated.panel == CadPanel.Properties) updated.leaveProperties() else updated
    }

    private fun leaveProperties(): CadUiState =
        if (docked) show(CadPanel.Layers) else hidePanel().copy(lastPanel = CadPanel.Layers)

    /** 고른 객체의 치수 하나를 고친 상태. 고칠 객체가 없으면 그대로다. */
    fun editProperty(field: PropertyField, text: String): CadUiState {
        val entity = hud.selectionSummary?.entity ?: return this
        return copy(propertyDraft = (propertyDraft ?: PropertyDraft(entity)).type(field, text), propertyError = null)
    }

    fun discardDraft(): CadUiState = copy(propertyDraft = null, propertyError = null, confirmingDraft = false)

    /** 창을 바꾸면 이전 창에서 거부된 이유는 남기지 않는다. */
    fun withLayerDialog(next: LayerDialog): CadUiState = copy(layerDialog = next, layerError = null)

    fun beginPdfArea(): CadUiState = copy(pdfOptions = PdfQuickOptions.of(settings))

    fun endPdfArea(): CadUiState = copy(pdfOptions = null)

    /** 지금 상태로 고정한 출력 요청. 임시 옵션은 영역 출력에만 쓴다. */
    fun pdfRequest(scope: PdfExportScope): PdfExportRequest? {
        val options = pdfOptions.takeIf { scope == PdfExportScope.Region }
        return PdfExportRequest.of(scope, options?.applyTo(settings) ?: settings, hud)
    }

    /** 창 유형을 반영한 상태. 넓은 태블릿에서 시작하면 레이어 도크를 펼쳐 둔다. */
    fun on(next: WindowLayout): CadUiState = when {
        next == layout -> this
        layout == null && next == WindowLayout.ExpandedTablet -> copy(layout = next).show(CadPanel.Layers)
        else -> copy(layout = next)
    }

    fun show(next: CadPanel): CadUiState = copy(
        panel = next,
        lastPanel = next,
        keypadDraft = if (next == CadPanel.Keypad && !docked) keypadDraft ?: KeypadState.of(hud) else keypadDraft,
    )

    /** 도크는 초안을 남겨 다시 열 때 이어 가고, 오버레이는 버린다. */
    fun hidePanel(): CadUiState =
        if (docked) copy(panel = CadPanel.None) else copy(panel = CadPanel.None, keypadDraft = null, keypadInvalid = false)

    /** 도면을 가리는 패널만 닫는다. */
    fun hideOverlay(): CadUiState = if (docked) this else hidePanel()
}

/** 실행 모션을 프로세스마다 한 번만 허용한다. 생략하는 경우에도 기회를 써 버려 나중에 재생되지 않는다. */
class LaunchGate {
    private val consumed = AtomicBoolean(false)

    fun open(restored: Boolean, animatorScale: Float, failed: Boolean, enabled: Boolean = true): Boolean =
        consumed.compareAndSet(false, true) && enabled && !restored && !failed && animatorScale != 0f
}

/**
 * @property details 요약한 경고의 전체 목록. 있으면 '자세히'로 연다.
 * @property error 참이면 닫기 버튼을 함께 보인다.
 */
data class CadMessage(
    val text: String,
    val offerUndo: Boolean = false,
    val details: List<String> = emptyList(),
    val error: Boolean = false,
)

/** 화면 회전에도 네이티브 세션과 도면을 유지하는 소유자. */
class CadViewModel(application: Application, private val saved: SavedStateHandle) : AndroidViewModel(application) {
    private val preferences = application.getSharedPreferences("settings", Context.MODE_PRIVATE)
    private val settingsStore = AppSettingsStore(preferences)
    private val density = application.resources.displayMetrics.density
    private val bridge: CadNativeBridge? = CadNativeBridge.create(density)

    /** 응답을 기다리는 호출을 순서대로 처리해 UI 스레드가 렌더 스레드를 기다리지 않게 한다. */
    @OptIn(ExperimentalCoroutinesApi::class)
    private val commands = Dispatchers.IO.limitedParallelism(1)

    private val mutableState = MutableStateFlow(
        CadUiState(
            settings = settingsStore.load(),
            settingsOpen = saved[KEY_SETTINGS_OPEN] ?: false,
            details = saved.get<ArrayList<String>>(KEY_DETAILS).orEmpty(),
            layerDialog = LayerDialog.restore(saved[KEY_LAYER_DIALOG]),
            failed = bridge == null,
        ),
    )
    val state: StateFlow<CadUiState> = mutableState.asStateFlow()

    /** 화면보다 먼저 외부 파일을 열 수 있으므로 받는 곳이 생길 때까지 남겨 둔다. */
    private val pendingMessages = Channel<CadMessage>(capacity = 8, onBufferOverflow = BufferOverflow.DROP_OLDEST)
    val messages: Flow<CadMessage> = pendingMessages.receiveAsFlow()

    private val mutableHaptics = MutableSharedFlow<String>(extraBufferCapacity = 4, onBufferOverflow = BufferOverflow.DROP_OLDEST)
    val haptics: SharedFlow<String> = mutableHaptics.asSharedFlow()

    private val mutableFrameRequests = MutableSharedFlow<Unit>(extraBufferCapacity = 1, onBufferOverflow = BufferOverflow.DROP_OLDEST)

    /** 뷰포트가 Choreographer 프레임을 예약하도록 알린다. */
    val frameRequests: SharedFlow<Unit> = mutableFrameRequests.asSharedFlow()

    /** 슬라이더 값은 최신 하나만 남긴다. 도면이 바뀌면 이전 도면의 값은 버린다. */
    private val heights = Channel<Pair<Int, Double>>(Channel.CONFLATED)

    @Volatile
    private var documentSerial = 0

    private val replacements = ReplacementQueue<Replacement>()

    /** 복구가 끝나 도면을 바꾸거나 자동 저장해도 되는지. */
    @Volatile
    private var ready = false
    private var busyJobs = 0

    private var generation = 0L
    private val nativeState = NativeStateReader()
    private var seenHaptic = 0L
    private var seenError = 0L
    private var tabBeforeSelection: ToolTab? = null

    /** 입력창이 직접 오류를 보여 주는 요청의 수. 그동안의 오류는 알림으로 한 번 더 띄우지 않는다. */
    private var dialogRequests = 0
    private var submittingKeypad = false

    /** 치수 초안을 버리기로 하면 이어서 할 일. */
    private var afterDraft: () -> Unit = {}

    /** 지금 누른 획이 화면 탐색이라 선택을 바꾸지 않는지. */
    private var navigating = false

    /** 읽지 못한 복구 파일을 덮어쓰지 않도록 이번 세션의 자동 저장을 멈췄는지. */
    @Volatile
    private var autosaveBlocked = false

    /** PDF 영역 지정을 시작하기 직전의 도구. 지정하는 중에만 있다. */
    private var toolBeforeCapture: CadTool? = null

    /** 시스템 저장창의 결과를 기다리는 PDF 출력. */
    private var pdfRequest: PdfExportRequest? = null

    private val autosave = AtomicFile(File(application.filesDir, "autosave.dodo.json"))
    private val autosaveWriter = bridge?.let { native ->
        AutosaveWriter(
            export = native::exportDocument,
            revision = { CadJson.hud(native.hudJson())?.docRevision },
            state = { mutableState.value },
            blocked = { !ready || autosaveBlocked },
            write = ::writeAutosave,
            remember = ::rememberAutosave,
        )
    }

    init {
        viewModelScope.launch {
            restore()
            ready = true
            requestFrames()
            startReplacement()
        }
        viewModelScope.launch(commands) {
            for ((serial, mm) in heights) {
                if (serial != documentSerial) continue
                bridge?.submitDimension(DimensionField.Height, mm.toString())
                requestFrames()
            }
        }
    }

    // ── 실행 모션 ───────────────────────────────────────────────

    /** 실행 모션을 보일지. 시작과 끝에서만 바뀌고 매 프레임의 진행은 오버레이가 갖는다. */
    var launching by mutableStateOf(false)
        private set

    /**
     * Activity를 만들 때마다 부른다. 프로세스의 첫 화면이 새로 시작할 때만 모션을 켠다.
     *
     * @param external 다른 앱이 파일을 열려고 시작했는지.
     */
    fun startLaunch(restored: Boolean, animatorScale: Float, external: Boolean) {
        val enabled = mutableState.value.settings.launchMotion && !external
        launching = LAUNCH_GATE.open(restored, animatorScale, failed = bridge == null, enabled)
    }

    fun finishLaunch() {
        launching = false
    }

    // ── 표면과 프레임 ───────────────────────────────────────────

    fun surfaceCreated(surface: Surface): Long {
        generation += 1
        bridge?.surfaceCreated(surface, generation)
        return generation
    }

    fun surfaceChanged(generation: Long, widthPx: Int, heightPx: Int, density: Float) {
        bridge?.surfaceChanged(generation, widthPx, heightPx, density)
    }

    /** 반환하면 네이티브가 창을 더 이상 쓰지 않는다. */
    fun surfaceDestroyed(generation: Long) {
        bridge?.surfaceDestroyed(generation)
    }

    /** 한 프레임을 예약하고 HUD를 읽는다. 상태가 바뀌었으면 참을 돌려 다음 프레임도 이어 가게 한다. */
    fun onFrame(generation: Long, frameTimeNs: Long): Boolean {
        bridge?.renderFrame(generation, frameTimeNs)
        return refresh()
    }

    /** 치수를 고치는 동안에는 탐색만 넘기고, 선택을 바꿀 획은 확정하기 직전에 취소해 초안을 버릴지 묻는다. */
    fun touch(event: CadTouchEvent) {
        if (event.action == "down") navigating = false
        if (event.navigates) navigating = true
        val commits = !navigating && (event.action == "up" || event.action == "pointerUp")
        if (commits && mutableState.value.draftDirty) {
            bridge?.touch(event.copy(action = "cancel", changedId = -1))
            guardDraft {}
        } else {
            bridge?.touch(event)
        }
    }

    private fun requestFrames() {
        mutableFrameRequests.tryEmit(Unit)
    }

    private fun refresh(): Boolean {
        val native = bridge ?: return false
        val change = nativeState.read(native.hudJson(), native.layersJson()) ?: return false
        val previous = mutableState.value
        mutableState.update { it.receive(change).copy(tab = change.hud?.let { hud -> nextTab(it, hud) } ?: it.tab) }
        if (previous.layerDialog != mutableState.value.layerDialog) saved[KEY_LAYER_DIALOG] = null
        // 레이어만 바뀌었으면 HUD의 알림은 이미 처리했다.
        val hud = change.hud ?: return true

        // 다른 도면을 여는 등 네이티브가 먼저 지정을 끝냈으면 되돌릴 도구도 잊는다.
        if (previous.hud.capturingPdf && !hud.capturingPdf) toolBeforeCapture = null

        hud.haptic?.takeIf { it.id > seenHaptic }?.let {
            seenHaptic = it.id
            if (previous.settings.haptics) mutableHaptics.tryEmit(it.kind)
            if (it.kind == "delete") {
                pendingMessages.trySend(CadMessage(text(R.string.deleted), offerUndo = true))
            }
        }
        hud.lastError?.takeIf { it.id > seenError }?.let {
            seenError = it.id
            if (dialogRequests == 0) pendingMessages.trySend(CadMessage(it.message, error = true))
        }
        return true
    }

    /** 선택이 생기면 이전 탭을 기억하고 Edit로, 사라지면 원래 탭으로 돌아간다. */
    private fun nextTab(state: CadUiState, hud: HudState): ToolTab {
        val had = state.hud.selection.isNotEmpty()
        val has = hud.selection.isNotEmpty()
        return when {
            // 명령은 비동기라 이전 HUD가 한 번 더 올 수 있으므로 모드가 실제로 바뀐 순간에만 탭을 맞춘다.
            hud.solid && !state.hud.solid -> ToolTab.Solid
            !hud.solid && state.hud.solid && state.tab == ToolTab.Solid ->
                // 영역 지정은 어느 탭에도 없다.
                ToolTab.entries.firstOrNull { hud.tool in it.tools } ?: ToolTab.Draw
            !had && has && hud.tool == CadTool.Select && state.tab != ToolTab.Edit -> {
                tabBeforeSelection = state.tab
                ToolTab.Edit
            }
            had && !has && hud.tool == CadTool.Select -> (tabBeforeSelection ?: state.tab).also { tabBeforeSelection = null }
            else -> state.tab
        }
    }

    // ── 배치와 패널 ─────────────────────────────────────────────

    /** 표면 크기보다 먼저 알려야 첫 맞춤이 올바른 가시 영역을 쓴다. */
    fun setLayout(layout: WindowLayout) {
        val previous = mutableState.value
        if (previous.layout == layout) return
        mutableState.update { it.on(layout) }
        val docked = mutableState.value.docked
        if (previous.layout == null || previous.docked != docked) send { setBarsOverlay(!docked) }
    }

    fun togglePanel(panel: CadPanel) =
        guardDraft { mutableState.update { if (it.panel == panel) it.hidePanel() else it.show(panel) } }

    fun showPanel(panel: CadPanel) {
        if (panel != mutableState.value.panel) guardDraft { mutableState.update { it.show(panel) } }
    }

    fun toggleInspector() =
        guardDraft { mutableState.update { if (it.panel == CadPanel.None) it.show(it.lastPanel) else it.hidePanel() } }

    /** 치수 배지와 좌표 표시줄. 고정된 도크에서는 이미 열린 키패드를 닫지 않는다. */
    fun openKeypad() = if (mutableState.value.docked) showPanel(CadPanel.Keypad) else togglePanel(CadPanel.Keypad)

    fun closePanel() = guardDraft { mutableState.update(CadUiState::hidePanel) }

    private fun closeOverlay() = mutableState.update(CadUiState::hideOverlay)

    fun selectKeypadField(field: DimensionField) =
        mutableState.update { it.copy(keypadDraft = it.keypad.select(field), keypadInvalid = false) }

    fun pressKeypad(key: Char) {
        if (key == KeypadState.ENTER) {
            submitKeypad()
        } else {
            mutableState.update { it.copy(keypadDraft = it.keypad.press(key), keypadInvalid = false) }
        }
    }

    /** 키패드 값을 순서대로 확정한다. 모두 성공하면 초안을 비우고, 실패하면 고칠 수 있게 남긴다. */
    private fun submitKeypad() {
        val native = bridge ?: return
        if (submittingKeypad) return
        val values = mutableState.value.run { keypad.submission(anyLength = hud.tool == CadTool.Chamfer || hud.tool == CadTool.Fillet) }
        if (values == null) {
            mutableState.update { it.copy(keypadInvalid = true) }
            return
        }
        submittingKeypad = true
        viewModelScope.launch {
            val ok = withContext(commands) { values.all { (field, value) -> native.submitDimension(field, value).ok } }
            submittingKeypad = false
            refresh()
            requestFrames()
            if (ok) mutableState.update { it.copy(keypadDraft = null, keypadInvalid = false).hideOverlay() }
        }
    }

    // ── 도구 ────────────────────────────────────────────────────

    private inline fun send(action: CadNativeBridge.() -> Unit) {
        bridge?.action()
        requestFrames()
    }

    /** PDF 영역을 지정하는 동안에는 화면 맞춤만 받는다. */
    fun selectTool(tool: CadTool) {
        if (tool != CadTool.Fit && mutableState.value.hud.capturingPdf) return
        // 맞춤은 시점만 바꾸므로 고치던 치수와 무관하다.
        if (tool == CadTool.Fit) return send { setTool(tool) }
        guardDraft {
            closeOverlay()
            send { setTool(tool) }
        }
    }

    fun selectTab(tab: ToolTab) = guardDraft { changeTab(tab) }

    private fun changeTab(tab: ToolTab) {
        val current = mutableState.value
        if (tab == current.tab) return
        tabBeforeSelection = null
        closeOverlay()
        if (tab == ToolTab.Solid || current.tab == ToolTab.Solid) send { setSolidMode(tab == ToolTab.Solid) }
        mutableState.update { it.copy(tab = tab) }
    }

    fun setSolid(solid: Boolean) {
        if (solid != mutableState.value.hud.solid) guardDraft { send { setSolidMode(solid) } }
    }

    fun undo() = guardDraft { send { undo() } }

    fun redo() = guardDraft { send { redo() } }

    fun setSnap(kind: SnapKind, enabled: Boolean) = send { setSnap(kind, enabled) }

    fun setHeight(mm: Double) {
        heights.trySend(documentSerial to mm)
    }

    /** 뒤로 가기: PDF 영역 지정 → 오버레이 패널 → 임시 작도 → 선택 해제 → 선택 도구 순서. 더 닫을 것이 없으면 거짓. */
    fun back(): Boolean {
        val s = mutableState.value
        when {
            s.draftDirty -> guardDraft { back() }
            s.hud.capturingPdf -> cancelPdfArea()
            s.panel != CadPanel.None && !s.docked -> closeOverlay()
            s.hud.solid -> setSolid(false)
            s.hud.pending -> send { setTool(s.hud.tool) }
            s.hud.tool != CadTool.Select || s.hud.selection.isNotEmpty() -> send { setTool(CadTool.Select) }
            else -> return false
        }
        return true
    }

    fun setLayer(layerId: Long, property: LayerProperty, enabled: Boolean) {
        val native = bridge ?: return
        viewModelScope.launch {
            // 실패 메시지는 HUD의 lastError로 한 번만 알린다.
            withContext(commands) { native.setLayer(layerId, property, enabled) }
            requestFrames()
        }
    }

    fun openLayerDialog(dialog: LayerDialog) {
        val s = mutableState.value
        if (!s.opening && dialog.fits(s.layers)) showLayerDialog(dialog)
    }

    fun closeLayerDialog() = showLayerDialog(LayerDialog.None)

    fun clearLayerError() = mutableState.update { it.copy(layerError = null) }

    private fun showLayerDialog(dialog: LayerDialog) {
        saved[KEY_LAYER_DIALOG] = dialog.save()
        mutableState.update { it.withLayerDialog(dialog) }
    }

    fun addLayer(name: String, colorHex: String) = layerRequest { addLayer(name, colorHex) }

    fun deleteLayer(layerId: Long) = layerRequest { deleteLayer(layerId) }

    /** 네 속성을 한 번에 바꾼다. 표시·잠금·순서와 그릴 레이어는 그대로다. */
    fun updateLayer(layerId: Long, name: String, colorHex: String, lineType: LayerLineType, extrudable: Boolean) =
        layerRequest { executeAction(CadActions.updateLayer(layerId, name, colorHex, lineType, extrudable)) }

    /** 성공하면 창을 닫고, 실패하면 이유와 함께 입력을 남긴다. 다른 도면을 읽는 중에는 받지 않는다. */
    private fun layerRequest(request: CadNativeBridge.() -> CadResponse) {
        if (mutableState.value.opening) return
        exclusively({ error ->
            if (error == null) closeLayerDialog() else mutableState.update { it.copy(layerError = error) }
        }, request)
    }

    fun setGridStep(stepMm: Double) {
        val native = bridge ?: return
        viewModelScope.launch {
            withContext(commands) { native.setGridStep(stepMm) }
            requestFrames()
        }
    }

    /** 지정해 둔 자리에 문자를 놓는다. 성공하면 네이티브가 자리를 비워 입력창이 닫힌다. */
    fun submitText(content: String, heightMm: Double, rotationDeg: Double) {
        if (mutableState.value.placingText) return
        mutableState.update { it.copy(placingText = true, textError = null) }
        // 같은 이유로 다시 거부돼도 새 오류로 보이도록 번호를 붙인다.
        dialogRequest({ error ->
            mutableState.update { it.copy(placingText = false, textError = error?.copy(id = seenError)) }
        }) {
            submitText(content, heightMm, rotationDeg)
        }
    }

    /** 계약에 따라 선택 도구로 돌아가 자리와 초안을 버린다. */
    fun cancelText() = send { setTool(CadTool.Select) }

    private fun dialogRequest(onResult: (CadError?) -> Unit, request: CadNativeBridge.() -> CadResponse) {
        val native = bridge ?: return
        dialogRequests += 1
        viewModelScope.launch {
            val response = withContext(commands) { native.request() }
            // 응답과 함께 게시된 HUD를 먼저 읽어 입력창이 이전 상태로 다시 열리지 않게 한다.
            refresh()
            dialogRequests -= 1
            onResult(response.error)
            requestFrames()
        }
    }

    // ── 선택과 속성 ─────────────────────────────────────────────

    /** 보이고 잠기지 않은 객체를 모두 고른다. */
    fun selectAll() = guardDraft {
        val hud = mutableState.value.hud
        if (hud.solid || hud.capturingPdf) return@guardDraft
        act(CadActions.selectAll()) { error ->
            announce(error)
            if (error == null && mutableState.value.hud.selection.isEmpty()) {
                pendingMessages.trySend(CadMessage(text(R.string.select_all_empty)))
            }
        }
    }

    fun clearSelection() = guardDraft { act(CadActions.clearSelection()) }

    fun setEntityLayer(layerId: Long) = act(CadActions.setEntityLayer(layerId))

    fun setEntityConstruction(construction: Boolean) = act(CadActions.setEntityConstruction(construction))

    fun editProperty(field: PropertyField, text: String) = mutableState.update { it.editProperty(field, text) }

    fun setTyping(typing: Boolean) = mutableState.update { it.copy(typing = typing) }

    /** 고친 치수를 적용한다. 실패하면 초안을 그대로 두고 이유를 함께 보인다. */
    fun updateEntity() {
        val request = mutableState.value.propertyDraft?.request() ?: return
        act(request) { error ->
            mutableState.update { if (error == null) it.discardDraft() else it.copy(propertyError = error) }
        }
    }

    /** 맞닿은 선·호·폴리선을 잇고 결과를 선택한다. */
    fun joinSelection() {
        if (mutableState.value.canJoin) rebuild(CadActions.join()) { text(R.string.join_done, it.sources, it.results) }
    }

    /** 사각형과 폴리선을 선과 호로 나누고 결과를 선택한다. */
    fun explodeSelection() {
        if (mutableState.value.canExplode) rebuild(CadActions.explode()) { text(R.string.explode_done, it.results) }
    }

    private fun rebuild(request: String, describe: (RebuildResult) -> String) {
        val before = mutableState.value.hud
        act(request) { error ->
            announce(error)
            if (error != null) return@act
            val result = RebuildResult.of(before, mutableState.value.hud)
            val skipped = if (result.skipped > 0) text(R.string.rebuild_skipped, result.skipped) else ""
            pendingMessages.trySend(CadMessage(describe(result) + skipped, offerUndo = true))
        }
    }

    fun setPolylineClosed(id: Long, closed: Boolean) = act(CadActions.setPolylineClosed(id, closed))

    /** 표준 시점으로 돌려 모델에 맞춘다. 같은 시점을 다시 골라도 맞춘다. */
    fun setView3D(preset: ViewPreset) {
        if (!mutableState.value.hud.solid) return
        // 제스처와 같은 순서로 게시되는 HUD만 강조 상태를 결정한다.
        act(CadActions.setView3D(preset))
    }

    fun openArray() = mutableState.update {
        if (it.draftDirty || it.acting || it.hud.selectionSummary == null) it else it.copy(arrayOpen = true, arrayError = null)
    }

    fun closeArray() = mutableState.update { it.copy(arrayOpen = false, arrayError = null) }

    fun clearArrayError() = mutableState.update { it.copy(arrayError = null) }

    fun applyArray(request: ArrayRequest) = when (request) {
        is ArrayRequest.Rectangular -> request.run { rectangularArray(rows, cols, dx, dy) }
        is ArrayRequest.Polar -> request.run { polarArray(cx, cy, count, angleDeg, rotateItems) }
    }

    fun rectangularArray(rows: Int, cols: Int, dx: Double, dy: Double) =
        act(CadActions.rectangularArray(rows, cols, dx, dy), ::finishArray)

    fun polarArray(cx: Double, cy: Double, count: Int, angleDeg: Double, rotateItems: Boolean) =
        act(CadActions.polarArray(cx, cy, count, angleDeg, rotateItems), ::finishArray)

    /** 성공하면 창을 닫고, 실패하면 입력을 고칠 수 있게 남긴다. */
    private fun finishArray(error: CadError?) =
        mutableState.update { it.copy(arrayOpen = it.arrayOpen && error != null, arrayError = error) }

    /** 요청을 하나씩만 보낸다. 앞선 응답을 기다리는 동안의 누름은 버린다. */
    private fun act(request: String, onResult: (CadError?) -> Unit = ::announce) =
        exclusively(onResult) { executeAction(request) }

    private fun exclusively(onResult: (CadError?) -> Unit, request: CadNativeBridge.() -> CadResponse) {
        if (bridge == null || mutableState.value.acting) return
        mutableState.update { it.copy(acting = true) }
        dialogRequest({ error ->
            mutableState.update { it.copy(acting = false) }
            onResult(error)
        }, request)
    }

    private fun announce(error: CadError?) {
        if (error != null) pendingMessages.trySend(CadMessage(error.message, error = true))
    }

    /** 적용하지 않은 치수를 잃게 되는 동작은 먼저 묻는다. */
    fun guardDraft(action: () -> Unit) {
        if (mutableState.value.draftDirty) {
            afterDraft = action
            mutableState.update { it.copy(confirmingDraft = true) }
        } else {
            action()
        }
    }

    fun keepDraft() {
        afterDraft = {}
        mutableState.update { it.copy(confirmingDraft = false) }
    }

    fun discardDraft() {
        val action = afterDraft
        afterDraft = {}
        mutableState.update(CadUiState::discardDraft)
        action()
    }

    // ── 경고 상세 ──────────────────────────────────────────────

    /** 화면을 다시 만들어도 목록과 단축키 차단이 함께 남도록 상태로 둔다. */
    fun showDetails(lines: List<String>) {
        saved[KEY_DETAILS] = ArrayList(lines)
        mutableState.update { it.copy(details = lines) }
    }

    fun closeDetails() = showDetails(emptyList())

    // ── 설정 ────────────────────────────────────────────────────

    fun openSettings() = showSettings(true)

    fun closeSettings() = showSettings(false)

    private fun showSettings(open: Boolean) {
        saved[KEY_SETTINGS_OPEN] = open
        mutableState.update { it.copy(settingsOpen = open) }
    }

    fun setHaptics(enabled: Boolean) = applySettings(mutableState.value.settings.copy(haptics = enabled))

    fun setPenOnly(enabled: Boolean) = applySettings(mutableState.value.settings.copy(penOnly = enabled))

    /** 설정을 바로 적용하고 저장한다. 이미 열린 도면의 그리드·스냅·높이는 바꾸지 않는다. */
    private fun applySettings(next: AppSettings) {
        useSettings(next)
        viewModelScope.launch(commands) { settingsStore.save(next) }
    }

    /** 설정 화면의 초안을 저장하고, 저장에 성공했을 때만 적용한다. */
    fun saveSettings(next: AppSettings, onResult: (Boolean) -> Unit) {
        viewModelScope.launch {
            val ok = withContext(commands) {
                settingsStore.save(next).also { if (it) bridge?.showGrid(next) }
            }
            if (ok) {
                useSettings(next)
                refresh()
                requestFrames()
            }
            onResult(ok)
        }
    }

    /** 격자 표시를 저장하고 도면에 바로 적용한다. 저장하지 못하면 이전 값으로 되돌리고 알린다. */
    fun setGridVisible(visible: Boolean) {
        val next = mutableState.value.settings.copy(showGrid = visible)
        useSettings(next)
        viewModelScope.launch {
            val ok = withContext(commands) { settingsStore.save(next).also { if (it) bridge?.showGrid(next) } }
            if (!ok) {
                // 기다리는 동안 바뀐 다른 설정은 건드리지 않는다.
                mutableState.update { it.copy(settings = it.settings.copy(showGrid = it.hud.showGrid)) }
                pendingMessages.trySend(CadMessage(text(R.string.grid_visible_failed), error = true))
            }
            refresh()
            requestFrames()
        }
    }

    private fun CadNativeBridge.showGrid(settings: AppSettings) =
        executeAction(settings.gridAction())

    private fun useSettings(next: AppSettings) {
        // 다시 켜면 바뀐 것이 없어도 다음 정지 때 현재 도면을 남긴다.
        if (next.autosaveEnabled && !mutableState.value.settings.autosaveEnabled) autosaveWriter?.forget()
        mutableState.update { it.copy(settings = next) }
    }

    // ── 파일 ────────────────────────────────────────────────────

    fun newDocument() = replaceWith(Replacement.New)

    fun openSample() = replaceWith(Replacement.Sample)

    /** 파일 선택기와 외부 앱이 넘긴 도면. */
    fun openFile(uri: Uri) = replaceWith(Replacement.File(uri))

    private fun replaceWith(request: Replacement) = guardDraft {
        if (bridge != null && replacements.offer(request)) startReplacement()
    }

    /** 복구와 앞선 작업이 끝났으면 다음 요청을 시작한다. 변경 여부는 요청마다 이 시점에 다시 본다. */
    private fun startReplacement() {
        val native = bridge ?: return
        if (!ready || busyJobs > 0) return
        val request = replacements.start() ?: return
        viewModelScope.launch {
            settle(native)
            if (mutableState.value.dirty) {
                mutableState.update { it.copy(confirmingDiscard = true) }
            } else {
                load(native, request)
            }
        }
    }

    fun confirmDiscard() {
        val native = bridge ?: return
        val request = replacements.current ?: return
        if (!mutableState.value.confirmingDiscard) return
        mutableState.update { it.copy(confirmingDiscard = false) }
        viewModelScope.launch { load(native, request) }
    }

    fun cancelDiscard() {
        if (!mutableState.value.confirmingDiscard) return
        mutableState.update { it.copy(confirmingDiscard = false) }
        replacements.finish()
        startReplacement()
    }

    /** 앞서 보낸 비동기 명령이 모두 끝난 HUD를 읽는다. 값이 같은 그리드 간격은 도면을 바꾸지 않는다. */
    private suspend fun settle(native: CadNativeBridge) {
        withContext(commands) { CadJson.hud(native.hudJson())?.let { native.setGridStep(it.gridStepMm) } }
        refresh()
    }

    private class Loaded(val name: String, val response: CadResponse, val message: String?)

    /** 도면을 읽어 바꾼다. 실패하면 현재 도면·제목·이력을 그대로 둔다. */
    private suspend fun load(native: CadNativeBridge, request: Replacement) {
        // 네이티브 오류도 HUD에 남으므로 그동안은 HUD의 오류를 따로 알리지 않는다.
        dialogRequests += 1
        mutableState.update { it.copy(opening = true) }
        runBusy(R.string.read_failed) {
            val loaded = withContext(commands) {
                read(native, request).also {
                    if (it.response.ok) {
                        documentSerial += 1
                        native.showGrid(mutableState.value.settings)
                    }
                }
            }
            refresh()
            if (!loaded.response.ok) {
                pendingMessages.trySend(CadMessage(loaded.message ?: text(R.string.read_failed), error = true))
                return@runBusy
            }
            mutableState.update {
                it.copy(title = loaded.name, savedRevision = it.hud.docRevision, keypadDraft = null)
                    .endPdfArea().hideOverlay()
            }
            // 번호가 같아도 이전 도면의 레이어를 편집하던 창이다.
            closeLayerDialog()
            if (loaded.response.warnings.isNotEmpty()) {
                warn(loaded.response.warnings)
            } else if (request is Replacement.File) {
                pendingMessages.trySend(CadMessage(text(R.string.opened, loaded.name)))
            }
        }
        dialogRequests -= 1
        mutableState.update { it.copy(opening = false) }
        replacements.finish()
        startReplacement()
    }

    private fun read(native: CadNativeBridge, request: Replacement): Loaded = when (request) {
        Replacement.New -> {
            val settings = mutableState.value.settings
            val response = native.importDocument(withDefaults(asset(NEW_ASSET), settings))
            if (response.ok) applySnaps(native, settings)
            Loaded(text(R.string.file_new), response, null)
        }

        Replacement.Sample -> Loaded(SAMPLE_TITLE, native.importDocument(asset(SAMPLE_ASSET)), null)

        is Replacement.File -> {
            // 이름을 먼저 정해 도면을 바꾼 뒤에 실패할 일이 없게 한다.
            val name = displayName(request.uri)
            val data = readLimited(request.uri)
            when (detectImportFormat(data)) {
                // DWG 오류만 사용자에게 보여 줄 완성된 문장으로 온다.
                ImportFormat.Dwg -> native.importDwg(data).let { Loaded(name, it, it.error?.message) }
                ImportFormat.Document -> Loaded(name, native.importDocument(data), null)
                ImportFormat.Dxf -> Loaded(name, native.importDxf(data), null)
            }
        }
    }

    private fun asset(name: String): ByteArray =
        getApplication<Application>().assets.open(name).use(InputStream::readBytes)

    /** 새 도면의 그리드와 돌출 높이를 설정값으로 바꾼다. 명령으로 바꾸면 실행 취소 이력이 남는다. */
    private fun withDefaults(document: ByteArray, settings: AppSettings): ByteArray =
        JSONObject(String(document))
            .put("gridStepMm", settings.gridStepMm)
            .put("heightMm", settings.extrusionHeightMm)
            .toString().toByteArray()

    /** 끌 것을 먼저 보내 함께 켤 수 없는 직교와 극좌표가 서로를 끄지 않게 한다. */
    private fun applySnaps(native: CadNativeBridge, settings: AppSettings) {
        for (kind in SnapKind.entries.sortedBy { it in settings.snaps }) native.setSnap(kind, kind in settings.snaps)
    }

    fun exportTo(uri: Uri, kind: ExportKind) {
        val native = bridge ?: return
        viewModelScope.launch {
            save(native, uri, kind)
            startReplacement()
        }
    }

    private suspend fun save(native: CadNativeBridge, uri: Uri, kind: ExportKind) =
        runBusy(R.string.save_failed) {
            // 내보내는 동안 편집한 내용이 저장된 것으로 보이지 않도록 시작 시점의 상태를 기억한다.
            refresh()
            val revision = mutableState.value.hud.docRevision
            val name = withContext(commands) {
                val data = when (kind) {
                    ExportKind.Document -> native.exportDocument()
                    ExportKind.Dxf -> native.exportDxf()
                    ExportKind.Stl -> native.exportStl()
                    ExportKind.Pdf -> native.exportPdf()
                } ?: return@withContext null
                write(uri, data)
                displayName(uri)
            }
            refresh()
            // 실패 이유는 HUD의 lastError가 알린다.
            if (name != null) {
                if (kind == ExportKind.Document) mutableState.update { it.copy(title = name, savedRevision = revision) }
                announceSaved(if (kind == ExportKind.Document) emptyList() else mutableState.value.hud.warnings)
            }
        }

    private fun announceSaved(warnings: List<String>) {
        if (warnings.isEmpty()) {
            pendingMessages.trySend(CadMessage(text(R.string.saved)))
        } else {
            warn(warnings, "${text(R.string.saved)} · ")
        }
    }

    /** 스트림을 닫는 데까지 성공해야 돌아온다. */
    private fun write(uri: Uri, data: ByteArray) {
        val output = getApplication<Application>().contentResolver.openOutputStream(uri, "wt")
            ?: throw IOException("열 수 없는 위치: $uri")
        output.use { it.write(data) }
    }

    // ── PDF 출력 ────────────────────────────────────────────────

    /** 설정한 기본 범위로 시작한다. 참이면 곧바로 시스템 저장창을 열어야 한다. */
    fun startPdfExport(): Boolean {
        val scope = mutableState.value.settings.pdfScope
        if (scope != PdfExportScope.Region) return preparePdf(scope)
        startPdfArea()
        return false
    }

    /** 2D 도면에서 내보낼 영역을 지정하기 시작한다. 객체 선택은 그대로 둔다. */
    fun startPdfArea() = guardDraft(::beginPdfArea)

    private fun beginPdfArea() {
        refresh()
        val hud = mutableState.value.hud
        if (busyJobs > 0 || pdfRequest != null || hud.capturingPdf) return
        if (bridge == null) return
        toolBeforeCapture = hud.tool
        closeOverlay()
        mutableState.update(CadUiState::beginPdfArea)
        send { setTool(CadTool.PdfArea) }
    }

    /** 찍은 점과 영역을 지우고 지금 배율에서 다시 기다린다. */
    fun retryPdfArea() {
        // 취소한 직후의 늦은 누름이 되돌릴 도구 없이 다시 들어가지 않게 한다.
        if (toolBeforeCapture == null || busyJobs > 0 || pdfRequest != null) return
        send { setTool(CadTool.PdfArea) }
    }

    /** 영역을 버리고 직전 도구와 보기로 돌아간다. */
    fun cancelPdfArea() {
        if (busyJobs > 0) return
        val previous = toolBeforeCapture ?: return
        toolBeforeCapture = null
        mutableState.update(CadUiState::endPdfArea)
        send { setTool(toolAfterCapture(previous, mutableState.value.hud)) }
    }

    fun nextPdfOrientation() = changePdfOptions(PdfQuickOptions::nextOrientation)

    fun togglePdfFrame() = changePdfOptions(PdfQuickOptions::toggleFrame)

    fun togglePdfColor() = changePdfOptions(PdfQuickOptions::toggleColor)

    /** 이번 출력에만 쓸 옵션을 바꾼다. 저장창을 열었거나 쓰는 중이면 이미 고정한 요청과 어긋나지 않게 막는다. */
    private fun changePdfOptions(change: (PdfQuickOptions) -> PdfQuickOptions) {
        if (busyJobs > 0 || pdfRequest != null) return
        mutableState.update { it.copy(pdfOptions = it.pdfOptions?.let(change)) }
    }

    /** 확정한 영역으로 저장을 요청한다. 참이면 시스템 저장창을 열어야 한다. */
    fun savePdfArea(): Boolean = preparePdf(PdfExportScope.Region)

    /** 저장창을 열기 직전의 대상과 설정을 고정한다. 이미 기다리는 요청이 있으면 받지 않는다. */
    private fun preparePdf(scope: PdfExportScope): Boolean {
        if (bridge == null || busyJobs > 0 || pdfRequest != null) return false
        refresh()
        val request = mutableState.value.pdfRequest(scope)
        if (request == null) {
            val reason = if (scope == PdfExportScope.Region) R.string.pdf_area_missing else R.string.pdf_selection_empty
            pendingMessages.trySend(CadMessage(text(reason)))
            return false
        }
        pdfRequest = request
        return true
    }

    /** 저장창을 열 수 없는 기기에서 요청을 거둔다. */
    fun failPdfExport() {
        pdfRequest = null
        pendingMessages.trySend(CadMessage(text(R.string.pdf_save_failed), error = true))
    }

    /** 저장창의 결과. 취소(`null`)하면 요청만 거두고 지정한 영역은 남긴다. */
    fun finishPdfExport(uri: Uri?) {
        val request = pdfRequest
        pdfRequest = null
        val native = bridge
        if (uri == null || native == null) return
        viewModelScope.launch {
            savePdf(native, uri, request)
            startReplacement()
        }
    }

    /** 실패하면 같은 영역으로 다시 시도할 수 있게 도구와 영역을 그대로 둔다. 도면의 제목과 저장 상태는 바꾸지 않는다. */
    private suspend fun savePdf(native: CadNativeBridge, uri: Uri, request: PdfExportRequest?) =
        runBusy(R.string.pdf_save_failed) {
            refresh()
            // 저장창에 있는 동안 앱이 다시 시작됐거나 다른 도면을 열었으면 엉뚱한 내용을 쓰지 않는다.
            if (request == null || !request.matches(mutableState.value.hud)) {
                pendingMessages.trySend(CadMessage(text(R.string.pdf_request_stale), error = true))
                return@runBusy
            }
            val written = withContext(commands) {
                val data = native.exportPdfWithOptions(request.toJson()) ?: return@withContext false
                if (data.isEmpty()) throw IOException("빈 PDF")
                write(uri, data)
                true
            }
            refresh()
            // 실패 이유는 HUD의 lastError가 알린다.
            if (!written) return@runBusy
            val hud = mutableState.value.hud
            announceSaved(hud.warnings)
            toolBeforeCapture = null
            mutableState.update(CadUiState::endPdfArea)
            // 이미 선택 도구면 다시 고르지 않는다. 다시 고르면 선택이 풀린다.
            if (hud.solid || hud.tool != CadTool.Select) send { setTool(CadTool.Select) }
        }

    fun suggestedName(kind: ExportKind): String =
        kind.fileName(mutableState.value.title.ifEmpty { text(R.string.file_new) })

    /** 첫 경고만 알리고 나머지는 '자세히'에 모은다. */
    private fun warn(warnings: List<String>, prefix: String = "") {
        val first = warnings.firstOrNull() ?: return
        val summary = if (warnings.size == 1) first else text(R.string.warning_more, first, warnings.size - 1)
        pendingMessages.trySend(CadMessage(prefix + summary, details = warnings))
    }

    private suspend fun runBusy(@StringRes failure: Int, block: suspend () -> Unit) {
        busyJobs += 1
        mutableState.update { it.copy(busy = true) }
        val problem = try {
            block()
            null
        } catch (e: UnreadableFile) {
            e.reason
        } catch (_: IOException) {
            failure
        } catch (_: SecurityException) {
            if (failure == R.string.read_failed) R.string.read_denied else failure
        }
        // 원시 예외에는 파일 경로가 들어 있을 수 있어 보여 주지 않는다.
        if (problem != null) pendingMessages.trySend(CadMessage(text(problem), error = true))
        busyJobs -= 1
        mutableState.update { it.copy(busy = busyJobs > 0) }
        requestFrames()
    }

    private fun readLimited(uri: Uri): ByteArray {
        val file = uri.path?.takeIf { uri.scheme == ContentResolver.SCHEME_FILE }?.let(::File)
        if (file != null && !isUserFile(file.canonicalPath)) throw UnreadableFile(R.string.read_denied)
        val input = try {
            getApplication<Application>().contentResolver.openInputStream(uri)
        } catch (e: FileNotFoundException) {
            // 경로로 받은 파일은 권한이 없어도 '파일 없음'으로 실패한다.
            if (file != null) throw UnreadableFile(R.string.read_denied)
            throw e
        } ?: throw UnreadableFile(R.string.read_failed)
        val data = input.use {
            val out = ByteArrayOutputStream()
            val buffer = ByteArray(64 * 1024)
            while (true) {
                val n = it.read(buffer)
                if (n < 0) break
                if (out.size() + n > MAX_DRAWING_BYTES) throw UnreadableFile(R.string.file_too_large)
                out.write(buffer, 0, n)
            }
            out.toByteArray()
        }
        if (data.isEmpty()) throw UnreadableFile(R.string.file_empty)
        return data
    }

    /** 표시 이름 → 마지막 경로 성분 → '도면' 순으로 정한다. 다른 앱의 제공자가 어떤 예외를 내도 실패하지 않는다. */
    private fun displayName(uri: Uri): String {
        val resolver = getApplication<Application>().contentResolver
        val name = try {
            resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
                if (it.moveToFirst()) it.getString(0) else null
            }
        } catch (_: RuntimeException) {
            null
        }
        return name?.let(::drawingName)
            ?: uri.lastPathSegment?.let(Uri::decode)?.substringAfterLast('/')?.let(::drawingName)
            ?: text(R.string.untitled)
    }

    /** 백그라운드로 갈 때 도면을 남겨 프로세스가 종료돼도 잃지 않게 한다. */
    fun autosave() {
        val writer = autosaveWriter ?: return
        viewModelScope.launch(commands) {
            // 방금 끝난 열기·저장이 화면 스레드에서 제목과 저장 기준을 마저 반영하게 한다.
            withContext(Dispatchers.Main) {}
            writer.save()
        }
    }

    private fun writeAutosave(data: ByteArray) {
        val stream = autosave.startWrite()
        try {
            stream.write(data)
            autosave.finishWrite(stream)
        } catch (e: IOException) {
            autosave.failWrite(stream)
            throw e
        }
    }

    @SuppressLint("UseKtx") // KTX의 edit은 저장 결과를 돌려주지 않는다.
    private fun rememberAutosave(title: String, dirty: Boolean): Boolean =
        preferences.edit().putString(KEY_TITLE, title).putBoolean(KEY_DIRTY, dirty).commit()

    /**
     * 복구 사본이 있으면 저장된 값 그대로 열고, 없으면 설정한 기본값으로 샘플을 시작한다.
     *
     * 손상된 사본은 따로 옮겨 보관하고, 옮기지 못했거나 읽지 못한 이유를 모르면 원본을 덮어쓰지 않는다.
     */
    private suspend fun restore() {
        val native = bridge ?: return
        val settings = mutableState.value.settings
        // 복구 실패는 아래에서 한 번만 알리므로 HUD의 오류는 따로 띄우지 않는다.
        dialogRequests += 1
        val outcome = withContext(commands) {
            // 복구 파일을 읽는 동안에도 첫 프레임부터 저장된 표시값을 쓴다.
            native.showGrid(settings)
            val outcome = if (settings.autosaveEnabled) {
                AutosaveRecovery(autosave.baseFile, autosave::readFully).recover(native::importDocument)
            } else {
                AutosaveOutcome.Missing
            }
            val engine = AppSettings()
            if (outcome != AutosaveOutcome.Restored && settings.run { gridStepMm != engine.gridStepMm || extrusionHeightMm != engine.extrusionHeightMm }) {
                native.importDocument(withDefaults(asset(SAMPLE_ASSET), settings))
            }
            applySnaps(native, settings)
            outcome
        }
        autosaveBlocked = outcome == AutosaveOutcome.Protected
        settle(native)
        dialogRequests -= 1
        val restored = outcome == AutosaveOutcome.Restored
        val clean = !restored || !preferences.getBoolean(KEY_DIRTY, false)
        mutableState.update {
            it.copy(
                title = if (restored) preferences.getString(KEY_TITLE, null).orEmpty() else SAMPLE_TITLE,
                savedRevision = if (clean) it.hud.docRevision else UNSAVED,
            )
        }
        val notice = when (outcome) {
            AutosaveOutcome.Quarantined -> R.string.autosave_quarantined
            AutosaveOutcome.Protected -> R.string.autosave_protected
            AutosaveOutcome.Missing, AutosaveOutcome.Restored -> return
        }
        pendingMessages.trySend(CadMessage(text(notice), error = true))
    }

    private fun text(@StringRes id: Int, vararg args: Any): String = getApplication<Application>().getString(id, *args)

    override fun onCleared() {
        // 렌더 스레드 종료를 기다리므로 UI 스레드에서 하지 않는다.
        val native = bridge ?: return
        thread(name = "dodo-close") { native.close() }
    }

    private companion object {
        /** 회전이나 복귀로 Activity와 뷰모델을 다시 만들어도 이어지도록 프로세스에 둔다. */
        val LAUNCH_GATE = LaunchGate()

        const val KEY_SETTINGS_OPEN = "settingsOpen"
        const val KEY_DETAILS = "details"
        const val KEY_LAYER_DIALOG = "layerDialog"
        const val KEY_TITLE = "title"
        const val KEY_DIRTY = "dirty"
        const val UNSAVED = "unsaved"
        const val NEW_ASSET = "new.dodo.json"
        const val SAMPLE_ASSET = "Bracket_01.dodo.json"
        const val SAMPLE_TITLE = "Bracket_01"
    }
}
