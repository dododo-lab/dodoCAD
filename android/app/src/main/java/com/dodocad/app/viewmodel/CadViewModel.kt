package com.dodocad.app.viewmodel

import android.app.Application
import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import android.util.AtomicFile
import android.view.Surface
import androidx.annotation.StringRes
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit
import androidx.lifecycle.AndroidViewModel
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
import com.dodocad.app.bridge.LayerProperty
import com.dodocad.app.bridge.LayerState
import com.dodocad.app.bridge.SnapKind
import com.dodocad.app.ui.components.KeypadState
import com.dodocad.app.ui.layout.WindowLayout
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.concurrent.thread
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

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
            CadTool.Fillet, CadTool.Delete,
        ),
    ),
    Measure(R.string.tab_measure, listOf(CadTool.Distance, CadTool.Angle, CadTool.Radius, CadTool.Area)),
    Solid(R.string.tab_solid, listOf(CadTool.Extrude, CadTool.Orbit, CadTool.Fit)),
}

enum class CadPanel { None, Layers, Keypad }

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

enum class ImportKind { Document, Dxf }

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
    /** 문자 배치의 응답을 기다리는 중인지와 마지막으로 거부된 이유. */
    val placingText: Boolean = false,
    val textError: CadError? = null,
    val haptics: Boolean = true,
    val penOnly: Boolean = false,
    val failed: Boolean = false,
) {
    val dirty: Boolean get() = savedRevision.isNotEmpty() && hud.docRevision != savedRevision

    /** 인스펙터가 도면을 가리지 않는 고정 열인지. 도구를 바꾸거나 뒤로 가도 닫지 않는다. */
    val docked: Boolean get() = layout == WindowLayout.ExpandedTablet

    val canGoBack: Boolean
        get() = (panel != CadPanel.None && !docked) || hud.solid || hud.pending ||
            hud.tool != CadTool.Select || hud.selection.isNotEmpty()

    /** 키패드에 보일 값. 도크는 고치기 전까지 도면을 따르고, 오버레이는 연 순간의 값을 유지한다. */
    val keypad: KeypadState
        get() {
            val latest = KeypadState.of(hud)
            val draft = keypadDraft ?: return latest
            return if (docked || draft.fields != latest.fields) draft.resume(latest) else draft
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

    fun open(restored: Boolean, animatorScale: Float, failed: Boolean): Boolean =
        consumed.compareAndSet(false, true) && !restored && !failed && animatorScale != 0f
}

data class CadMessage(val text: String, val offerUndo: Boolean = false)

/** 화면 회전에도 네이티브 세션과 도면을 유지하는 소유자. */
class CadViewModel(application: Application) : AndroidViewModel(application) {
    private val preferences = application.getSharedPreferences("settings", Context.MODE_PRIVATE)
    private val density = application.resources.displayMetrics.density
    private val bridge: CadNativeBridge? = CadNativeBridge.create(density)

    /** 응답을 기다리는 호출을 순서대로 처리해 UI 스레드가 렌더 스레드를 기다리지 않게 한다. */
    @OptIn(ExperimentalCoroutinesApi::class)
    private val commands = Dispatchers.IO.limitedParallelism(1)

    private val mutableState = MutableStateFlow(
        CadUiState(
            haptics = preferences.getBoolean(KEY_HAPTICS, true),
            penOnly = preferences.getBoolean(KEY_PEN_ONLY, false),
            failed = bridge == null,
        ),
    )
    val state: StateFlow<CadUiState> = mutableState.asStateFlow()

    private val mutableMessages = MutableSharedFlow<CadMessage>(extraBufferCapacity = 8)
    val messages: SharedFlow<CadMessage> = mutableMessages.asSharedFlow()

    private val mutableHaptics = MutableSharedFlow<String>(extraBufferCapacity = 4, onBufferOverflow = BufferOverflow.DROP_OLDEST)
    val haptics: SharedFlow<String> = mutableHaptics.asSharedFlow()

    private val mutableFrameRequests = MutableSharedFlow<Unit>(extraBufferCapacity = 1, onBufferOverflow = BufferOverflow.DROP_OLDEST)

    /** 뷰포트가 Choreographer 프레임을 예약하도록 알린다. */
    val frameRequests: SharedFlow<Unit> = mutableFrameRequests.asSharedFlow()

    /** 슬라이더 값은 최신 하나만 남긴다. */
    private val heights = Channel<Double>(Channel.CONFLATED)

    private var generation = 0L
    private var hudText = ""
    private var layersText = ""
    private var seenHaptic = 0L
    private var seenError = 0L
    private var tabBeforeSelection: ToolTab? = null

    /** 입력창이 직접 오류를 보여 주는 요청의 수. 그동안의 오류는 알림으로 한 번 더 띄우지 않는다. */
    private var dialogRequests = 0
    private var submittingKeypad = false

    @Volatile
    private var autosavedRevision = ""
    private val autosave = AtomicFile(File(application.filesDir, "autosave.dodo.json"))

    init {
        viewModelScope.launch {
            restore()
            refresh()
            requestFrames()
        }
        viewModelScope.launch(commands) {
            for (mm in heights) {
                bridge?.submitDimension(DimensionField.Height, mm.toString())
                requestFrames()
            }
        }
    }

    // ── 실행 모션 ───────────────────────────────────────────────

    /** 실행 모션을 보일지. 시작과 끝에서만 바뀌고 매 프레임의 진행은 오버레이가 갖는다. */
    var launching by mutableStateOf(false)
        private set

    /** Activity를 만들 때마다 부른다. 프로세스의 첫 화면이 새로 시작할 때만 모션을 켠다. */
    fun startLaunch(restored: Boolean, animatorScale: Float) {
        launching = LAUNCH_GATE.open(restored, animatorScale, failed = bridge == null)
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

    fun touch(event: CadTouchEvent) {
        bridge?.touch(event)
    }

    private fun requestFrames() {
        mutableFrameRequests.tryEmit(Unit)
    }

    private fun refresh(): Boolean {
        val native = bridge ?: return false
        val hudJson = native.hudJson()
        if (hudJson == hudText) return false
        hudText = hudJson
        val hud = CadJson.hud(hudJson) ?: return false
        val layersJson = native.layersJson()
        val layers = if (layersJson == layersText) null else CadJson.layers(layersJson)
        layersText = layersJson
        val previous = mutableState.value
        mutableState.update {
            it.copy(
                hud = hud,
                layers = layers ?: it.layers,
                tab = nextTab(it, hud),
                // 자리가 바뀌거나 사라지면 이전 문자의 오류를 남기지 않는다.
                textError = it.textError.takeIf { _ -> hud.textPrompt == it.hud.textPrompt },
            )
        }

        hud.haptic?.takeIf { it.id > seenHaptic }?.let {
            seenHaptic = it.id
            if (previous.haptics) mutableHaptics.tryEmit(it.kind)
            if (it.kind == "delete") {
                mutableMessages.tryEmit(CadMessage(text(R.string.deleted), offerUndo = true))
            }
        }
        hud.lastError?.takeIf { it.id > seenError }?.let {
            seenError = it.id
            if (dialogRequests == 0) mutableMessages.tryEmit(CadMessage(it.message))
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
                ToolTab.entries.first { hud.tool in it.tools }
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

    fun togglePanel(panel: CadPanel) = mutableState.update { if (it.panel == panel) it.hidePanel() else it.show(panel) }

    fun showPanel(panel: CadPanel) = mutableState.update { if (it.panel == panel) it else it.show(panel) }

    fun toggleInspector() =
        mutableState.update { if (it.panel == CadPanel.None) it.show(it.lastPanel) else it.hidePanel() }

    /** 치수 배지와 좌표 표시줄. 고정된 도크에서는 이미 열린 키패드를 닫지 않는다. */
    fun openKeypad() = if (mutableState.value.docked) showPanel(CadPanel.Keypad) else togglePanel(CadPanel.Keypad)

    fun closePanel() = mutableState.update(CadUiState::hidePanel)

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
        val values = mutableState.value.keypad.submission()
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

    fun selectTool(tool: CadTool) {
        if (tool != CadTool.Fit) closeOverlay()
        send { setTool(tool) }
    }

    fun selectTab(tab: ToolTab) {
        val current = mutableState.value
        if (tab == current.tab) return
        tabBeforeSelection = null
        closeOverlay()
        if (tab == ToolTab.Solid || current.tab == ToolTab.Solid) send { setSolidMode(tab == ToolTab.Solid) }
        mutableState.update { it.copy(tab = tab) }
    }

    fun setSolid(solid: Boolean) {
        if (solid != mutableState.value.hud.solid) send { setSolidMode(solid) }
    }

    fun undo() = send { undo() }

    fun redo() = send { redo() }

    fun setSnap(kind: SnapKind, enabled: Boolean) = send { setSnap(kind, enabled) }

    fun setHeight(mm: Double) {
        heights.trySend(mm)
    }

    /** 뒤로 가기: 오버레이 패널 → 임시 작도 → 선택 해제 → 선택 도구 순서. 더 닫을 것이 없으면 거짓. */
    fun back(): Boolean {
        val s = mutableState.value
        when {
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

    fun deleteLayer(layerId: Long) {
        val native = bridge ?: return
        viewModelScope.launch {
            withContext(commands) { native.deleteLayer(layerId) }
            requestFrames()
        }
    }

    fun setGridStep(stepMm: Double) {
        val native = bridge ?: return
        viewModelScope.launch {
            withContext(commands) { native.setGridStep(stepMm) }
            requestFrames()
        }
    }

    /** 새 레이어를 만들고 성공이면 `null`, 실패면 이유를 돌려준다. */
    fun addLayer(name: String, colorHex: String, onResult: (CadError?) -> Unit) =
        dialogRequest(onResult) { addLayer(name, colorHex) }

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

    fun setHaptics(enabled: Boolean) {
        preferences.edit { putBoolean(KEY_HAPTICS, enabled) }
        mutableState.update { it.copy(haptics = enabled) }
    }

    fun setPenOnly(enabled: Boolean) {
        preferences.edit { putBoolean(KEY_PEN_ONLY, enabled) }
        mutableState.update { it.copy(penOnly = enabled) }
    }

    // ── 파일 ────────────────────────────────────────────────────

    fun newDocument() = openAsset("new.dodo.json", text(R.string.file_new))

    fun openSample() = openAsset("Bracket_01.dodo.json", "Bracket_01")

    private fun openAsset(name: String, title: String) = open(title) { native ->
        native.importDocument(getApplication<Application>().assets.open(name).use(InputStream::readBytes))
    }

    fun importFrom(uri: Uri, kind: ImportKind) = open(null, uri) { native ->
        val data = readLimited(uri)
        if (kind == ImportKind.Dxf) native.importDxf(data) else native.importDocument(data)
    }

    private fun open(title: String?, uri: Uri? = null, load: (CadNativeBridge) -> CadResponse) {
        val native = bridge ?: return
        runBusy(R.string.read_failed) {
            val (response, name) = withContext(commands) { load(native) to (title ?: uri?.let(::displayName)) }
            if (response.ok) {
                refresh()
                mutableState.update {
                    it.copy(title = name.orEmpty(), savedRevision = it.hud.docRevision, keypadDraft = null).hideOverlay()
                }
                warn(response.warnings)
            }
        }
    }

    fun exportTo(uri: Uri, kind: ExportKind) {
        val native = bridge ?: return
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
                val output = getApplication<Application>().contentResolver.openOutputStream(uri, "wt")
                    ?: throw IOException("열 수 없는 위치: $uri")
                output.use { it.write(data) }
                displayName(uri)
            }
            refresh()
            // 실패 이유는 HUD의 lastError가 알린다.
            if (name != null) {
                if (kind == ExportKind.Document) mutableState.update { it.copy(title = name, savedRevision = revision) }
                mutableMessages.tryEmit(CadMessage(text(R.string.saved)))
                if (kind != ExportKind.Document) warn(mutableState.value.hud.warnings)
            }
        }
    }

    fun suggestedName(kind: ExportKind): String =
        kind.fileName(mutableState.value.title.ifEmpty { text(R.string.file_new) })

    private fun warn(warnings: List<String>) {
        if (warnings.isNotEmpty()) mutableMessages.tryEmit(CadMessage(warnings.joinToString("\n")))
    }

    private fun runBusy(@StringRes failure: Int, block: suspend () -> Unit) {
        viewModelScope.launch {
            mutableState.update { it.copy(busy = true) }
            try {
                block()
            } catch (e: IOException) {
                mutableMessages.tryEmit(CadMessage("${text(failure)}: ${e.message.orEmpty()}"))
            } catch (_: SecurityException) {
                mutableMessages.tryEmit(CadMessage(text(failure)))
            } finally {
                mutableState.update { it.copy(busy = false) }
                requestFrames()
            }
        }
    }

    private fun readLimited(uri: Uri): ByteArray {
        val input = getApplication<Application>().contentResolver.openInputStream(uri)
            ?: throw IOException("열 수 없는 파일: $uri")
        return input.use {
            val out = ByteArrayOutputStream()
            val buffer = ByteArray(64 * 1024)
            while (true) {
                val n = it.read(buffer)
                if (n < 0) break
                if (out.size() + n > MAX_FILE_BYTES) throw IOException(text(R.string.file_too_large))
                out.write(buffer, 0, n)
            }
            out.toByteArray()
        }
    }

    private fun displayName(uri: Uri): String {
        val resolver = getApplication<Application>().contentResolver
        val name = resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
            if (it.moveToFirst()) it.getString(0) else null
        } ?: uri.lastPathSegment.orEmpty()
        return ExportKind.entries.fold(name) { n, k -> n.removeSuffix(k.extension) }
    }

    /** 백그라운드로 갈 때 도면을 남겨 프로세스가 종료돼도 잃지 않게 한다. */
    fun autosave() {
        val native = bridge ?: return
        val s = mutableState.value
        if (s.hud.docRevision == autosavedRevision) return
        viewModelScope.launch(commands) {
            val data = native.exportDocument() ?: return@launch
            try {
                val stream = autosave.startWrite()
                try {
                    stream.write(data)
                    autosave.finishWrite(stream)
                } catch (e: IOException) {
                    autosave.failWrite(stream)
                    throw e
                }
                preferences.edit {
                    putString(KEY_TITLE, s.title)
                    putBoolean(KEY_DIRTY, s.dirty)
                }
                autosavedRevision = s.hud.docRevision
            } catch (_: IOException) {
                // 다음 정지 시점에 다시 시도한다.
            }
        }
    }

    private suspend fun restore() {
        val native = bridge ?: return
        val restored = withContext(commands) {
            try {
                native.importDocument(autosave.readFully()).ok
            } catch (_: IOException) {
                false // 첫 실행이거나 읽을 수 없으면 엔진의 기본 샘플로 시작한다.
            }
        }
        refresh()
        val clean = !restored || !preferences.getBoolean(KEY_DIRTY, false)
        mutableState.update {
            it.copy(
                title = if (restored) preferences.getString(KEY_TITLE, null).orEmpty() else "Bracket_01",
                savedRevision = if (clean) it.hud.docRevision else UNSAVED,
            )
        }
    }

    private fun text(@StringRes id: Int): String = getApplication<Application>().getString(id)

    override fun onCleared() {
        // 렌더 스레드 종료를 기다리므로 UI 스레드에서 하지 않는다.
        val native = bridge ?: return
        thread(name = "dodo-close") { native.close() }
    }

    private companion object {
        /** 회전이나 복귀로 Activity와 뷰모델을 다시 만들어도 이어지도록 프로세스에 둔다. */
        val LAUNCH_GATE = LaunchGate()

        const val KEY_HAPTICS = "haptics"
        const val KEY_PEN_ONLY = "penOnly"
        const val KEY_TITLE = "title"
        const val KEY_DIRTY = "dirty"
        const val UNSAVED = "unsaved"
        const val MAX_FILE_BYTES = 128 * 1024 * 1024
    }
}
