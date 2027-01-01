package com.dodocad.app.ui.input

import android.view.KeyEvent
import com.dodocad.app.bridge.CadTool
import com.dodocad.app.bridge.SnapKind
import com.dodocad.app.ui.components.KeypadState
import com.dodocad.app.viewmodel.CadPanel
import com.dodocad.app.viewmodel.CadUiState
import com.dodocad.app.viewmodel.CadViewModel
import com.dodocad.app.viewmodel.ToolTab

/** 하드웨어 키로 실행하는 명령. */
sealed interface CadShortcut {
    data object Undo : CadShortcut
    data object Redo : CadShortcut
    data object Back : CadShortcut
    data object Delete : CadShortcut
    data object Fit : CadShortcut
    data object ToggleGridSnap : CadShortcut
    data object Settings : CadShortcut
    data object SelectAll : CadShortcut
    data object Join : CadShortcut
    data object Explode : CadShortcut
    data class Solid(val solid: Boolean) : CadShortcut
    data class Tool(val tab: ToolTab, val tool: CadTool) : CadShortcut

    /** 열린 치수 키패드로 보내는 글쇠. [KeypadState.press]의 문자와 같다. */
    data class Keypad(val key: Char) : CadShortcut
}

object CadKeyboardShortcuts {
    private val PLAN_ONLY = setOf(CadTool.Extend, CadTool.Chamfer)

    /**
     * 키 조합을 명령으로 바꾼다. 정하지 않은 조합은 `null`.
     *
     * @param command Ctrl 또는 Meta.
     * @param keypadOpen 참이면 숫자·지우기·Tab·Enter를 키패드가 먼저 받는다.
     */
    fun resolve(
        keyCode: Int,
        command: Boolean = false,
        shift: Boolean = false,
        alt: Boolean = false,
        keypadOpen: Boolean = false,
    ): CadShortcut? = when {
        alt -> null
        command -> when (keyCode) {
            KeyEvent.KEYCODE_Z -> if (shift) CadShortcut.Redo else CadShortcut.Undo
            KeyEvent.KEYCODE_Y -> CadShortcut.Redo.takeUnless { shift }
            KeyEvent.KEYCODE_COMMA -> CadShortcut.Settings.takeUnless { shift }
            KeyEvent.KEYCODE_A -> CadShortcut.SelectAll.takeUnless { shift }
            else -> null
        }

        shift -> null
        else -> (if (keypadOpen) keypadKey(keyCode)?.let(CadShortcut::Keypad) else null) ?: plain(keyCode)
    }

    private fun plain(keyCode: Int): CadShortcut? = when (keyCode) {
        KeyEvent.KEYCODE_ESCAPE -> CadShortcut.Back
        KeyEvent.KEYCODE_FORWARD_DEL, KeyEvent.KEYCODE_DEL -> CadShortcut.Delete
        KeyEvent.KEYCODE_F -> CadShortcut.Fit
        KeyEvent.KEYCODE_G -> CadShortcut.ToggleGridSnap
        KeyEvent.KEYCODE_J -> CadShortcut.Join
        KeyEvent.KEYCODE_X -> CadShortcut.Explode
        KeyEvent.KEYCODE_2 -> CadShortcut.Solid(false)
        KeyEvent.KEYCODE_3 -> CadShortcut.Solid(true)
        KeyEvent.KEYCODE_L -> CadShortcut.Tool(ToolTab.Draw, CadTool.Line)
        KeyEvent.KEYCODE_P -> CadShortcut.Tool(ToolTab.Draw, CadTool.Polyline)
        KeyEvent.KEYCODE_C -> CadShortcut.Tool(ToolTab.Draw, CadTool.Circle)
        KeyEvent.KEYCODE_A -> CadShortcut.Tool(ToolTab.Draw, CadTool.Arc)
        KeyEvent.KEYCODE_R -> CadShortcut.Tool(ToolTab.Draw, CadTool.Rectangle)
        KeyEvent.KEYCODE_T -> CadShortcut.Tool(ToolTab.Draw, CadTool.Text)
        KeyEvent.KEYCODE_M -> CadShortcut.Tool(ToolTab.Edit, CadTool.Move)
        KeyEvent.KEYCODE_S -> CadShortcut.Tool(ToolTab.Edit, CadTool.Scale)
        KeyEvent.KEYCODE_E -> CadShortcut.Tool(ToolTab.Edit, CadTool.Extend)
        KeyEvent.KEYCODE_K -> CadShortcut.Tool(ToolTab.Edit, CadTool.Chamfer)
        else -> null
    }

    private fun keypadKey(keyCode: Int): Char? = when (keyCode) {
        in KeyEvent.KEYCODE_0..KeyEvent.KEYCODE_9 -> '0' + (keyCode - KeyEvent.KEYCODE_0)
        in KeyEvent.KEYCODE_NUMPAD_0..KeyEvent.KEYCODE_NUMPAD_9 -> '0' + (keyCode - KeyEvent.KEYCODE_NUMPAD_0)
        KeyEvent.KEYCODE_PERIOD, KeyEvent.KEYCODE_NUMPAD_DOT -> '.'
        KeyEvent.KEYCODE_COMMA, KeyEvent.KEYCODE_NUMPAD_COMMA -> ','
        KeyEvent.KEYCODE_MINUS, KeyEvent.KEYCODE_NUMPAD_SUBTRACT -> '-'
        KeyEvent.KEYCODE_DEL -> KeypadState.BACKSPACE
        KeyEvent.KEYCODE_TAB -> KeypadState.NEXT_FIELD
        KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER -> KeypadState.ENTER
        else -> null
    }

    /** 터치로도 누를 수 있는 상태에서만 실행한다. 글자를 입력하는 동안에는 모두 막는다. */
    fun allowed(shortcut: CadShortcut, state: CadUiState): Boolean {
        val hud = state.hud
        // 대화상자는 입력 중이거나 PDF 영역을 지정하는 중에도 가장 먼저 막는다.
        if (state.failed || state.opening || state.placingText || state.modalOpen) return false
        // 입력란이 쓰지 않은 조합(예: Meta+A)이 도면을 바꾸지 않게 한다.
        if (state.typing) return shortcut == CadShortcut.Back
        if (hud.capturingPdf) return shortcut == CadShortcut.Back || shortcut == CadShortcut.Fit
        return when (shortcut) {
            CadShortcut.Undo -> hud.canUndo
            CadShortcut.Redo -> hud.canRedo
            CadShortcut.Delete -> !hud.solid && hud.selection.isNotEmpty()
            CadShortcut.ToggleGridSnap -> !hud.solid
            CadShortcut.Back -> state.canGoBack
            CadShortcut.Settings -> !state.busy
            is CadShortcut.Solid -> shortcut.solid != hud.solid
            is CadShortcut.Keypad -> state.panel == CadPanel.Keypad
            CadShortcut.SelectAll -> !hud.solid && !state.acting
            CadShortcut.Join -> state.canJoin
            CadShortcut.Explode -> state.canExplode

            // 연장과 모따기는 2D 전용이다. 이전부터 있던 도구는 2D로 돌아가며 시작한다.
            is CadShortcut.Tool -> !hud.solid || shortcut.tool !in PLAN_ONLY
            CadShortcut.Fit -> true
        }
    }
}

/**
 * 키를 처음 누른 순간에만 명령을 실행하고, 처리했으면 참을 돌려준다.
 *
 * @param accept 호출한 곳에서 받을 명령만 고른다.
 */
fun CadViewModel.onShortcutKey(event: KeyEvent, accept: (CadShortcut) -> Boolean = { true }): Boolean {
    if (event.action != KeyEvent.ACTION_DOWN || event.repeatCount > 0) return false
    val current = state.value
    val shortcut = CadKeyboardShortcuts.resolve(
        event.keyCode,
        command = event.isCtrlPressed || event.isMetaPressed,
        shift = event.isShiftPressed,
        alt = event.isAltPressed,
        keypadOpen = current.panel == CadPanel.Keypad,
    ) ?: return false
    if (!accept(shortcut) || !CadKeyboardShortcuts.allowed(shortcut, current)) return false
    when (shortcut) {
        CadShortcut.Undo -> undo()
        CadShortcut.Redo -> redo()
        CadShortcut.Back -> back()
        CadShortcut.Delete -> selectTool(CadTool.Delete)
        CadShortcut.Fit -> selectTool(CadTool.Fit)
        CadShortcut.Settings -> openSettings()
        CadShortcut.ToggleGridSnap -> setSnap(SnapKind.Grid, SnapKind.Grid !in current.hud.enabledSnaps)
        is CadShortcut.Solid -> setSolid(shortcut.solid)
        is CadShortcut.Keypad -> pressKeypad(shortcut.key)
        CadShortcut.SelectAll -> selectAll()
        CadShortcut.Join -> joinSelection()
        CadShortcut.Explode -> explodeSelection()
        is CadShortcut.Tool -> guardDraft {
            selectTab(shortcut.tab)
            selectTool(shortcut.tool)
        }
    }
    return true
}
