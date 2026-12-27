package com.dodocad.app.ui.viewport

import android.annotation.SuppressLint
import android.content.Context
import android.os.Build
import android.os.SystemClock
import android.view.Choreographer
import android.view.HapticFeedbackConstants
import android.view.InputDevice
import android.view.MotionEvent
import android.view.PointerIcon
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.View
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.viewinterop.AndroidView
import com.dodocad.app.R
import com.dodocad.app.bridge.CadPointer
import com.dodocad.app.bridge.CadTouchEvent
import com.dodocad.app.viewmodel.CadViewModel

@Composable
fun CadViewportSurface(viewModel: CadViewModel, penOnly: Boolean, modifier: Modifier = Modifier) {
    var view by remember { mutableStateOf<CadSurfaceView?>(null) }
    val description = stringResource(R.string.viewport)
    AndroidView(
        factory = { context -> CadSurfaceView(context, viewModel).also { view = it } },
        modifier = modifier,
        update = {
            it.penOnly = penOnly
            it.contentDescription = description
        },
        onRelease = { view = null },
    )
    LaunchedEffect(view) {
        val surface = view ?: return@LaunchedEffect
        surface.requestFrames()
        viewModel.frameRequests.collect { surface.requestFrames() }
    }
    LaunchedEffect(view) {
        val surface = view ?: return@LaunchedEffect
        viewModel.haptics.collect { surface.performCadHaptic(it) }
    }
}

/** 네이티브 렌더러가 그리는 표면. 입력을 계약 v1 이벤트로 바꾸고 필요한 동안만 프레임을 예약한다. */
@SuppressLint("ViewConstructor")
class CadSurfaceView(context: Context, private val viewModel: CadViewModel) :
    SurfaceView(context),
    SurfaceHolder.Callback,
    Choreographer.FrameCallback {

    /** 참이면 손가락 하나는 무시하고 두 손가락 탐색만 전달한다. */
    var penOnly = false

    private var generation = 0L
    private var framePosted = false
    private var touching = false
    private var activeUntilNs = 0L

    /** 펜 전용 모드에서 두 번째 손가락을 기다리는 중인지. */
    private var fingerDeferred = false

    /** 트랙패드 두 손가락 스크롤의 커서 위치와 마지막 세로 위치. */
    private var swipeCursor: CadPointer? = null
    private var swipeY = 0f

    init {
        holder.addCallback(this)
        isFocusable = true
        // 마우스와 펜이 도면 위에 떠 있을 때의 커서.
        pointerIcon = PointerIcon.getSystemIcon(context, PointerIcon.TYPE_CROSSHAIR)
    }

    // ── 표면 수명 ───────────────────────────────────────────────

    override fun surfaceCreated(holder: SurfaceHolder) {
        generation = viewModel.surfaceCreated(holder.surface)
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        viewModel.surfaceChanged(generation, width, height, resources.displayMetrics.density)
        requestFrames()
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        val closing = generation
        generation = 0
        cancelInput()
        Choreographer.getInstance().removeFrameCallback(this)
        framePosted = false
        // 반환하면 시스템이 창을 해제하므로 네이티브 정리가 끝날 때까지 기다린다.
        viewModel.surfaceDestroyed(closing)
    }

    // ── 프레임 ──────────────────────────────────────────────────

    fun requestFrames() {
        activeUntilNs = System.nanoTime() + ACTIVE_NS
        post()
    }

    private fun post() {
        if (!framePosted && generation != 0L) {
            framePosted = true
            Choreographer.getInstance().postFrameCallback(this)
        }
    }

    override fun doFrame(frameTimeNanos: Long) {
        framePosted = false
        if (generation == 0L) return
        if (viewModel.onFrame(generation, frameTimeNanos)) activeUntilNs = frameTimeNanos + ACTIVE_NS
        // 누르고 있는 동안은 정지 시간으로 여는 루페를 위해 계속 돈다.
        if (touching || frameTimeNanos < activeUntilNs) post()
    }

    // ── 입력 ────────────────────────────────────────────────────

    // 접근성 클릭으로 대신할 수 없는 연속 좌표 입력이라 performClick을 부르지 않는다.
    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (event.isTouchpadSwipe()) return onTouchpadSwipe(event)
        val masked = event.actionMasked
        val changedId = event.getPointerId(event.actionIndex)
        when (masked) {
            MotionEvent.ACTION_DOWN -> {
                touching = true
                // 스크롤 컨테이너가 없으므로 배칭 없이 받아 지연을 줄인다.
                requestUnbufferedDispatch(event)
                fingerDeferred = penOnly && event.isFinger(0)
                if (!fingerDeferred) send("down", changedId, event)
            }

            MotionEvent.ACTION_POINTER_DOWN -> {
                if (fingerDeferred) {
                    fingerDeferred = false
                    val first = (0 until event.pointerCount).first { it != event.actionIndex }
                    send("down", event.getPointerId(first), event, listOf(first))
                }
                send("pointerDown", changedId, event)
            }

            MotionEvent.ACTION_MOVE -> if (!fingerDeferred) send("move", -1, event)

            MotionEvent.ACTION_POINTER_UP -> send(if (event.cancelsStroke()) "cancel" else "pointerUp", changedId, event)

            MotionEvent.ACTION_UP -> {
                touching = false
                if (!fingerDeferred) send(if (event.isCanceled()) "cancel" else "up", changedId, event)
                fingerDeferred = false
            }

            MotionEvent.ACTION_CANCEL -> {
                touching = false
                fingerDeferred = false
                send("cancel", -1, event)
            }

            else -> return super.onTouchEvent(event)
        }
        requestFrames()
        return true
    }

    override fun onHoverEvent(event: MotionEvent): Boolean {
        when (event.actionMasked) {
            MotionEvent.ACTION_HOVER_ENTER, MotionEvent.ACTION_HOVER_MOVE -> send("hover", -1, event)
            // 펜촉이 닿을 때도 EXIT가 먼저 오지만 곧이어 down이 조준점을 다시 만든다.
            MotionEvent.ACTION_HOVER_EXIT -> send("cancel", -1, event)
            else -> return super.onHoverEvent(event)
        }
        requestFrames()
        return true
    }

    /** 휠과 트랙패드의 세로 스크롤. 버튼 누름은 같은 상태가 터치 이벤트로도 오므로 여기서 보내지 않는다. */
    override fun onGenericMotionEvent(event: MotionEvent): Boolean {
        val pointer = event.isFromSource(InputDevice.SOURCE_CLASS_POINTER)
        val amount = event.getAxisValue(MotionEvent.AXIS_VSCROLL)
        if (event.actionMasked != MotionEvent.ACTION_SCROLL || !pointer || amount == 0f) {
            return super.onGenericMotionEvent(event)
        }
        scroll(event.pointer(0), amount, event.eventTime)
        return true
    }

    override fun onWindowFocusChanged(hasWindowFocus: Boolean) {
        super.onWindowFocusChanged(hasWindowFocus)
        if (!hasWindowFocus) cancelInput()
    }

    /** 누르고 있던 입력을 확정하지 않고 끝낸다. 남은 이벤트는 다음 누름까지 네이티브가 무시한다. */
    private fun cancelInput() {
        if (touching) {
            viewModel.touch(CadTouchEvent("cancel", -1, SystemClock.uptimeMillis() * NS_PER_MS, emptyList()))
        }
        touching = false
        fingerDeferred = false
        swipeCursor = null
    }

    /** Android 14부터 트랙패드의 두 손가락 스크롤은 가상의 손가락 하나를 끄는 터치로 온다. */
    private fun MotionEvent.isTouchpadSwipe() = Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE &&
        classification == MotionEvent.CLASSIFICATION_TWO_FINGER_SWIPE

    /** 커서는 제자리에 있으므로 시작 위치를 기준점으로 삼고 움직인 거리만 스크롤 칸으로 바꾼다. */
    private fun onTouchpadSwipe(event: MotionEvent): Boolean {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> swipeCursor = event.pointer(0)
            MotionEvent.ACTION_MOVE -> swipeCursor?.let {
                val step = SWIPE_STEP_DP * resources.displayMetrics.density
                if (event.y != swipeY) scroll(it, (event.y - swipeY) / step, event.eventTime)
            }

            else -> swipeCursor = null
        }
        swipeY = event.y
        return true
    }

    private fun scroll(cursor: CadPointer, amount: Float, eventTimeMs: Long) {
        viewModel.touch(
            CadTouchEvent(CadTouchEvent.SCROLL, -1, eventTimeMs * NS_PER_MS, listOf(cursor), scrollY = amount),
        )
        requestFrames()
    }

    /** 가림 보정과 펜 전용 제한이 필요한 손가락인지. 마우스·트랙패드 커서는 제외한다. */
    private fun MotionEvent.isFinger(index: Int): Boolean {
        val tool = tool(index)
        return tool == "finger" || tool == "unknown"
    }

    private fun MotionEvent.tool(index: Int) = when (getToolType(index)) {
        // 트랙패드로 누르면 도구는 손가락이지만 커서 위치를 가리킨다.
        MotionEvent.TOOL_TYPE_FINGER -> if (isFromSource(InputDevice.SOURCE_MOUSE)) "mouse" else "finger"
        MotionEvent.TOOL_TYPE_STYLUS -> "stylus"
        MotionEvent.TOOL_TYPE_ERASER -> "eraser"
        MotionEvent.TOOL_TYPE_MOUSE -> "mouse"
        else -> "unknown"
    }

    private fun MotionEvent.pointer(index: Int) =
        CadPointer(getPointerId(index), tool(index), getX(index), getY(index), getPressure(index))

    private fun MotionEvent.isPen(index: Int) = when (getToolType(index)) {
        MotionEvent.TOOL_TYPE_STYLUS, MotionEvent.TOOL_TYPE_ERASER -> true
        else -> false
    }

    /** 시스템이 손바닥으로 판정해 취소한 포인터인지(API 33+). */
    private fun MotionEvent.isCanceled() =
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && flags and MotionEvent.FLAG_CANCELED != 0

    /** 펜과 함께 닿은 손바닥의 취소는 펜 획을 끊지 않는다. */
    private fun MotionEvent.cancelsStroke() =
        isCanceled() && (isPen(actionIndex) || (0 until pointerCount).none { isPen(it) })

    private fun send(
        action: String,
        changedId: Int,
        event: MotionEvent,
        indices: Iterable<Int> = 0 until event.pointerCount,
    ) {
        val pointers = indices.map { event.pointer(it) }
        viewModel.touch(
            CadTouchEvent(action, changedId, event.eventTime * NS_PER_MS, pointers, buttonState = event.buttonState),
        )
    }

    private companion object {
        const val NS_PER_MS = 1_000_000L

        /** 트랙패드에서 휠 한 칸으로 치는 거리. */
        const val SWIPE_STEP_DP = 48f

        /** 마지막 변화 뒤 비동기 명령의 결과를 받을 수 있도록 프레임을 이어 가는 시간. */
        const val ACTIVE_NS = 300 * NS_PER_MS
    }
}

/** 시스템 햅틱 설정을 따르며 지원하지 않는 효과는 생략한다. */
fun View.performCadHaptic(kind: String) {
    val modern = Build.VERSION.SDK_INT >= Build.VERSION_CODES.R
    val effect = when (kind) {
        "snap" -> HapticFeedbackConstants.CLOCK_TICK
        "tool" -> HapticFeedbackConstants.VIRTUAL_KEY
        "confirm" -> if (modern) HapticFeedbackConstants.CONFIRM else HapticFeedbackConstants.VIRTUAL_KEY
        "delete" -> if (modern) HapticFeedbackConstants.CONFIRM else HapticFeedbackConstants.LONG_PRESS
        "reject" -> if (modern) HapticFeedbackConstants.REJECT else return
        else -> return
    }
    performHapticFeedback(effect)
}
