package com.dodocad.app

import android.view.KeyEvent
import com.dodocad.app.bridge.CadTextPrompt
import com.dodocad.app.bridge.CadTool
import com.dodocad.app.bridge.HudState
import com.dodocad.app.ui.components.KeypadState
import com.dodocad.app.ui.input.CadKeyboardShortcuts.allowed
import com.dodocad.app.ui.input.CadKeyboardShortcuts.resolve
import com.dodocad.app.ui.input.CadShortcut
import com.dodocad.app.viewmodel.CadPanel
import com.dodocad.app.viewmodel.CadUiState
import com.dodocad.app.viewmodel.ToolTab
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class KeyboardShortcutsTest {
    private val plain = mapOf(
        KeyEvent.KEYCODE_ESCAPE to CadShortcut.Back,
        KeyEvent.KEYCODE_FORWARD_DEL to CadShortcut.Delete,
        KeyEvent.KEYCODE_DEL to CadShortcut.Delete,
        KeyEvent.KEYCODE_F to CadShortcut.Fit,
        KeyEvent.KEYCODE_G to CadShortcut.ToggleGridSnap,
        KeyEvent.KEYCODE_2 to CadShortcut.Solid(false),
        KeyEvent.KEYCODE_3 to CadShortcut.Solid(true),
        KeyEvent.KEYCODE_L to CadShortcut.Tool(ToolTab.Draw, CadTool.Line),
        KeyEvent.KEYCODE_P to CadShortcut.Tool(ToolTab.Draw, CadTool.Polyline),
        KeyEvent.KEYCODE_C to CadShortcut.Tool(ToolTab.Draw, CadTool.Circle),
        KeyEvent.KEYCODE_A to CadShortcut.Tool(ToolTab.Draw, CadTool.Arc),
        KeyEvent.KEYCODE_R to CadShortcut.Tool(ToolTab.Draw, CadTool.Rectangle),
        KeyEvent.KEYCODE_T to CadShortcut.Tool(ToolTab.Draw, CadTool.Text),
        KeyEvent.KEYCODE_M to CadShortcut.Tool(ToolTab.Edit, CadTool.Move),
        KeyEvent.KEYCODE_S to CadShortcut.Tool(ToolTab.Edit, CadTool.Scale),
        KeyEvent.KEYCODE_E to CadShortcut.Tool(ToolTab.Edit, CadTool.Extend),
        KeyEvent.KEYCODE_K to CadShortcut.Tool(ToolTab.Edit, CadTool.Chamfer),
    )

    @Test
    fun plainKeysMatchContract() {
        for ((key, shortcut) in plain) {
            assertEquals(shortcut, resolve(key))
            // 정하지 않은 조합은 실행하지 않는다.
            if (key != KeyEvent.KEYCODE_A) assertNull(resolve(key, command = true))
            assertNull(resolve(key, shift = true))
            assertNull(resolve(key, alt = true))
            if (shortcut is CadShortcut.Tool) assertTrue(shortcut.tool in shortcut.tab.tools)
        }
        assertNull(resolve(KeyEvent.KEYCODE_Z))
        assertNull(resolve(KeyEvent.KEYCODE_Q))
    }

    @Test
    fun historyCombinations() {
        assertEquals(CadShortcut.Undo, resolve(KeyEvent.KEYCODE_Z, command = true))
        assertEquals(CadShortcut.Redo, resolve(KeyEvent.KEYCODE_Z, command = true, shift = true))
        assertEquals(CadShortcut.Redo, resolve(KeyEvent.KEYCODE_Y, command = true))
        assertNull(resolve(KeyEvent.KEYCODE_Z, command = true, alt = true))
    }

    /** Ctrl와 Meta는 같은 `command`로 들어온다. A 단독은 호 도구다. */
    @Test
    fun commandASelectsAll() {
        val a = KeyEvent.KEYCODE_A
        for (keypadOpen in listOf(false, true)) {
            assertEquals(CadShortcut.SelectAll, resolve(a, command = true, keypadOpen = keypadOpen))
            assertNull(resolve(a, command = true, shift = true, keypadOpen = keypadOpen))
            assertNull(resolve(a, command = true, alt = true, keypadOpen = keypadOpen))
            assertEquals(CadShortcut.Tool(ToolTab.Draw, CadTool.Arc), resolve(a, keypadOpen = keypadOpen))
        }
        assertTrue(allowed(CadShortcut.SelectAll, CadUiState()))
        for (blocked in listOf(
            CadUiState(hud = HudState(solid = true)),
            CadUiState(hud = HudState(tool = CadTool.PdfArea)),
            CadUiState(hud = HudState(textPrompt = CadTextPrompt(0.0, 0.0, 5.0))),
            CadUiState(opening = true),
            CadUiState(acting = true),
            CadUiState(settingsOpen = true),
            CadUiState(confirmingDiscard = true),
        )) {
            assertFalse("$blocked", allowed(CadShortcut.SelectAll, blocked))
        }
    }

    @Test
    fun newEditToolsArePlanOnly() {
        for (tool in listOf(CadTool.Extend, CadTool.Chamfer)) {
            val shortcut = CadShortcut.Tool(ToolTab.Edit, tool)
            assertTrue(allowed(shortcut, CadUiState()))
            assertFalse(allowed(shortcut, CadUiState(hud = HudState(solid = true))))
        }
        // 이전부터 있던 도구는 3D에서도 2D로 돌아가며 시작한다.
        val move = CadShortcut.Tool(ToolTab.Edit, CadTool.Move)
        assertTrue(allowed(move, CadUiState(hud = HudState(solid = true))))
    }

    /** 속성 입력란과 새 대화상자가 열린 동안에는 도면을 바꾸지 않는다. */
    @Test
    fun propertyEntryKeepsKeysFromTheDrawing() {
        val hud = HudState(canUndo = true, canRedo = true, selection = listOf(1))
        val all = plain.values + CadShortcut.Undo + CadShortcut.Redo + CadShortcut.SelectAll + CadShortcut.Settings
        assertEquals(setOf<CadShortcut>(CadShortcut.Back), all.filter { allowed(it, CadUiState(hud = hud, typing = true)) }.toSet())
        for (modal in listOf(CadUiState(hud = hud, arrayOpen = true), CadUiState(hud = hud, confirmingDraft = true))) {
            assertTrue(all.none { allowed(it, modal) })
        }
    }

    @Test
    fun ctrlCommaOpensSettings() {
        val comma = KeyEvent.KEYCODE_COMMA
        for (keypadOpen in listOf(false, true)) {
            assertEquals(CadShortcut.Settings, resolve(comma, command = true, keypadOpen = keypadOpen))
            assertNull(resolve(comma, command = true, shift = true, keypadOpen = keypadOpen))
            assertNull(resolve(comma, command = true, alt = true, keypadOpen = keypadOpen))
        }
        assertEquals(CadShortcut.Keypad(','), resolve(comma, keypadOpen = true))
        assertNull(resolve(comma))
        assertTrue(allowed(CadShortcut.Settings, CadUiState()))
        for (blocked in listOf(
            CadUiState(busy = true),
            CadUiState(opening = true),
            CadUiState(confirmingDiscard = true),
            CadUiState(settingsOpen = true),
            CadUiState(hud = HudState(textPrompt = CadTextPrompt(0.0, 0.0, 5.0))),
        )) {
            assertFalse(allowed(CadShortcut.Settings, blocked))
        }
        assertFalse("도면을 여는 동안에는 모든 단축키를 막는다", allowed(CadShortcut.Fit, CadUiState(opening = true)))
    }

    @Test
    fun openKeypadTakesNumberKeysFirst() {
        fun key(code: Int) = resolve(code, keypadOpen = true)
        assertEquals(CadShortcut.Keypad('2'), key(KeyEvent.KEYCODE_2))
        assertEquals(CadShortcut.Keypad('9'), key(KeyEvent.KEYCODE_NUMPAD_9))
        assertEquals(CadShortcut.Keypad('.'), key(KeyEvent.KEYCODE_PERIOD))
        assertEquals(CadShortcut.Keypad('-'), key(KeyEvent.KEYCODE_MINUS))
        assertEquals(CadShortcut.Keypad(KeypadState.BACKSPACE), key(KeyEvent.KEYCODE_DEL))
        assertEquals(CadShortcut.Keypad(KeypadState.NEXT_FIELD), key(KeyEvent.KEYCODE_TAB))
        assertEquals(CadShortcut.Keypad(KeypadState.ENTER), key(KeyEvent.KEYCODE_ENTER))
        // Shift+Tab은 초점 이동에 남기고, 나머지 단축키는 그대로 쓴다.
        assertNull(resolve(KeyEvent.KEYCODE_TAB, shift = true, keypadOpen = true))
        assertEquals(CadShortcut.Delete, key(KeyEvent.KEYCODE_FORWARD_DEL))
        assertEquals(CadShortcut.Back, key(KeyEvent.KEYCODE_ESCAPE))
        assertEquals(CadShortcut.Undo, resolve(KeyEvent.KEYCODE_Z, command = true, keypadOpen = true))
        assertNull(resolve(KeyEvent.KEYCODE_ENTER))
    }

    @Test
    fun textEntryDisablesEveryShortcut() {
        val busy = HudState(canUndo = true, canRedo = true, selection = listOf(1), tool = CadTool.Text)
        val typing = CadUiState(hud = busy.copy(textPrompt = CadTextPrompt(0.0, 0.0, 5.0)), panel = CadPanel.Keypad)
        val all = plain.values + CadShortcut.Undo + CadShortcut.Redo + CadShortcut.Keypad('1')
        for (shortcut in all) assertFalse("$shortcut", allowed(shortcut, typing))
        assertFalse(allowed(CadShortcut.Undo, CadUiState(hud = busy, placingText = true)))
    }

    @Test
    fun pdfCaptureLocksEditing() {
        val hud = HudState(canUndo = true, canRedo = true, selection = listOf(1), tool = CadTool.PdfArea)
        for (state in listOf(CadUiState(hud = hud), CadUiState(hud = hud, panel = CadPanel.Keypad))) {
            val all = plain.values + CadShortcut.Undo + CadShortcut.Redo + CadShortcut.Settings + CadShortcut.Keypad('1')
            assertEquals(setOf(CadShortcut.Back, CadShortcut.Fit), all.filter { allowed(it, state) }.toSet())
        }
    }

    @Test
    fun availabilityMatchesTouchControls() {
        val empty = CadUiState()
        for (s in listOf(CadShortcut.Undo, CadShortcut.Redo, CadShortcut.Delete, CadShortcut.Back)) {
            assertFalse("$s", allowed(s, empty))
        }
        assertTrue(allowed(CadShortcut.Fit, empty))
        assertTrue(allowed(CadShortcut.Solid(true), empty))
        assertFalse(allowed(CadShortcut.Solid(false), empty))
        val selected = CadUiState(hud = HudState(selection = listOf(3), canUndo = true))
        assertTrue(allowed(CadShortcut.Delete, selected))
        assertTrue(allowed(CadShortcut.Undo, selected))
        val solid = CadUiState(hud = HudState(solid = true, selection = listOf(3)))
        assertFalse(allowed(CadShortcut.Delete, solid))
        assertFalse(allowed(CadShortcut.ToggleGridSnap, solid))
    }
}
