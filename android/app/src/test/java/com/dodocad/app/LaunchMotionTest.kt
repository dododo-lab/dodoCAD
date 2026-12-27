package com.dodocad.app

import com.dodocad.app.ui.components.BrandMark
import com.dodocad.app.ui.components.LaunchTimeline
import com.dodocad.app.viewmodel.LaunchGate
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class LaunchMotionTest {
    private fun assertSpan(from: Float, to: Float, value: (Float) -> Float) {
        assertEquals(0f, value(from - 1), 0f)
        assertEquals(0f, value(from), 0f)
        assertTrue(value((from + to) / 2) in 0.01f..0.99f)
        assertEquals(1f, value(to), 0f)
        assertEquals(1f, value(LaunchTimeline.DURATION_MS.toFloat()), 0f)
    }

    @Test
    fun phasesFollowTheSpec() {
        assertSpan(0f, 220f, LaunchTimeline::grid)
        assertSpan(150f, 620f, LaunchTimeline::frame)
        assertSpan(150f, 270f, LaunchTimeline::corner)
        assertSpan(320f, 620f, LaunchTimeline::ring)
        assertSpan(320f, 500f, LaunchTimeline::guide)
        assertSpan(440f, 530f, LaunchTimeline::coreAlpha)
        assertSpan(520f, 820f, LaunchTimeline::reveal)
        assertSpan(820f, 1100f) { 1f - LaunchTimeline.overlay(it) }
    }

    @Test
    fun coreSnapsPastItsSize() {
        for ((t, scale) in listOf(0f to 0.6f, 440f to 0.6f, 530f to 1.35f, 620f to 1f, 1100f to 1f)) {
            assertEquals(scale, LaunchTimeline.coreScale(t), 1e-5f)
        }
        assertEquals(LaunchTimeline.coreScale(529.99f), LaunchTimeline.coreScale(530f), 1e-2f)
    }

    @Test
    fun gateOpensOncePerProcess() {
        val gate = LaunchGate()
        assertTrue(gate.open(restored = false, animatorScale = 1f, failed = false))
        assertFalse(gate.open(restored = false, animatorScale = 1f, failed = false))
    }

    /** 생략한 실행도 기회를 써서 다음 화면에서 뒤늦게 재생하지 않는다. */
    @Test
    fun skippedLaunchIsNotReplayed() {
        val skips = listOf<(LaunchGate) -> Boolean>(
            { it.open(restored = true, animatorScale = 1f, failed = false) },
            { it.open(restored = false, animatorScale = 0f, failed = false) },
            { it.open(restored = false, animatorScale = 1f, failed = true) },
            // 설정에서 껐거나 외부 파일로 시작했다.
            { it.open(restored = false, animatorScale = 1f, failed = false, enabled = false) },
        )
        for (skip in skips) {
            val gate = LaunchGate()
            assertFalse(skip(gate))
            assertFalse(gate.open(restored = false, animatorScale = 1f, failed = false))
        }
    }

    /** 런처 아이콘·테마 아이콘·모션이 같은 마크를 그린다. */
    @Test
    fun launcherIconsShareTheMark() {
        val expected = with(BrandMark) { listOf(FRAME, CORNER, GUIDE, RING, CORE, LETTERS, BARS) }
        for (name in listOf("foreground", "monochrome")) {
            val xml = File("src/main/res/drawable/ic_launcher_$name.xml").readText()
            assertEquals(expected, Regex("pathData=\"([^\"]+)\"").findAll(xml).map { it.groupValues[1] }.toList())
        }
    }
}
