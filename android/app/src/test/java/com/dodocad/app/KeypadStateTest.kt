package com.dodocad.app

import com.dodocad.app.bridge.DimensionField.Absolute
import com.dodocad.app.bridge.DimensionField.Angle
import com.dodocad.app.bridge.DimensionField.Height
import com.dodocad.app.bridge.DimensionField.Length
import com.dodocad.app.bridge.DimensionField.Relative
import com.dodocad.app.bridge.DimensionField.Scale
import com.dodocad.app.ui.components.KeypadState
import com.dodocad.app.ui.components.TextDraft
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class KeypadStateTest {
    private fun KeypadState.enter(text: String) = text.fold(this) { s, c -> s.type(c) }
    private val vector = KeypadState.vector("70.00", "0.00")

    @Test
    fun firstKeyReplacesAndTabKeepsValues() {
        val s = vector.enter("12.5").next()
        assertEquals(Angle, s.current)
        assertEquals("12.5", s.values[Length])
        val done = s.enter("45")
        assertEquals(listOf(Angle to "45", Length to "12.5"), done.submission())
    }

    @Test
    fun untouchedFieldsAreNotSubmitted() {
        assertEquals(listOf(Length to "80"), vector.enter("80").submission())
        assertEquals(listOf(Angle to "-30"), vector.next().enter("-30").submission())
    }

    @Test
    fun coordinatesReplaceVectorInput() {
        val s = vector.enter("80").select(Absolute).enter("32,-8")
        assertEquals(listOf(Absolute to "32,-8"), s.submission())
        val relative = s.next().enter("5,10")
        assertEquals("@5,10", relative.text)
        assertEquals(listOf(Relative to "@5,10"), relative.submission())
        assertEquals(Length, relative.next().current)
    }

    @Test
    fun incompleteValuesAreRejected() {
        for (text in listOf("0", "-3", "1.2.3", "-", "1,2")) assertNull(text, vector.enter(text).submission())
        for (text in listOf("3", "3,", ",4", "1,2,3")) assertNull(text, vector.select(Absolute).enter(text).submission())
        assertNull(vector.select(Relative).submission())
        // 모따기 거리는 0도 받고, 음수는 네이티브가 이유를 알리도록 보낸다.
        for (text in listOf("0", "-3")) assertEquals(listOf(Length to text), vector.enter(text).submission(anyLength = true))
        for (text in listOf("1.2.3", "-")) assertNull(text, vector.enter(text).submission(anyLength = true))
        assertEquals(listOf(Height to "18.00"), KeypadState.height("18.00").submission())
    }

    @Test
    fun scaleAcceptsPositiveFactorsOnly() {
        val s = KeypadState.scale("1.5")
        assertEquals(listOf(Scale to "1.5"), s.submission())
        assertEquals(listOf(Scale to "0.25"), s.enter("0.25").submission())
        for (text in listOf("0", "-2", "1,5", ".")) assertNull(text, s.enter(text).submission())
    }

    @Test
    fun textDraftReportsFirstInvalidField() {
        val good = TextDraft("첫째\n둘째", "7", "-90")
        assertNull(good.invalidField)
        assertEquals(7.0, good.heightMm!!, 0.0)
        assertEquals(-90.0, good.rotationDeg!!, 0.0)
        assertEquals(2.5, good.copy(height = " 2,5 ").heightMm!!, 0.0)
        assertEquals(TextDraft.FIELD_CONTENT, good.copy(content = " \n ").invalidField)
        for (height in listOf("", "0", "-1", "NaN", "Infinity")) {
            assertEquals(height, TextDraft.FIELD_HEIGHT, good.copy(height = height).invalidField)
        }
        assertEquals(TextDraft.FIELD_ROTATION, good.copy(rotation = "x").invalidField)
    }

    @Test
    fun backspaceEditsExistingValueAndKeepsPrefix() {
        assertEquals("70.0", vector.backspace().text)
        assertEquals("@", vector.select(Relative).backspace().backspace().text)
    }
}
