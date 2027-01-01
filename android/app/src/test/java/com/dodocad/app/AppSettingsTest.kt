package com.dodocad.app

import android.content.SharedPreferences
import androidx.compose.runtime.saveable.SaverScope
import com.dodocad.app.bridge.SnapKind
import com.dodocad.app.ui.components.DraftSaver
import com.dodocad.app.ui.components.mm
import com.dodocad.app.viewmodel.AppSettings
import com.dodocad.app.viewmodel.AppSettingsStore
import com.dodocad.app.viewmodel.PdfColorMode
import com.dodocad.app.viewmodel.PdfExportScope
import com.dodocad.app.viewmodel.PdfOrientation
import com.dodocad.app.viewmodel.gridAction
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class AppSettingsTest {
    private val changed = AppSettings(
        gridStepMm = 25.0,
        snaps = setOf(SnapKind.Grid, SnapKind.Polar),
        textHeightMm = 3.5,
        extrusionHeightMm = 50.0,
        coordinateDecimals = 0,
        haptics = false,
        penOnly = true,
        launchMotion = false,
        autosaveEnabled = false,
        pdfScope = PdfExportScope.Selection,
        pdfOrientation = PdfOrientation.Portrait,
        pdfShowFrame = false,
        pdfColorMode = PdfColorMode.Monochrome,
        showGrid = false,
    )

    private fun load(vararg stored: Pair<String, Any>) = AppSettingsStore(FakePreferences(stored.toMap())).load()

    @Test
    fun sessionGridActionUsesSavedVisibilityIndependentlyOfSnaps() {
        for (visible in listOf(false, true)) {
            val settings = load("showGrid" to visible).withSnap(SnapKind.Grid, !visible)
            val action = JSONObject(settings.gridAction())
            assertEquals("setGridVisible", action.getString("action"))
            assertEquals(visible, action.getBoolean("visible"))
        }
    }

    @Test
    fun defaultsMatchTheSpecification() {
        val s = load()
        assertEquals(AppSettings(), s)
        assertEquals(listOf(10.0, 5.0, 18.0), listOf(s.gridStepMm, s.textHeightMm, s.extrusionHeightMm))
        assertEquals(2, s.coordinateDecimals)
        assertEquals(
            setOf("endpoint", "midpoint", "center", "intersection", "perpendicular", "quadrant"),
            s.snaps.map(SnapKind::id).toSet(),
        )
        assertTrue(s.haptics && !s.penOnly && s.launchMotion && s.autosaveEnabled)
        assertEquals(listOf("all", "auto", "color"), listOf(s.pdfScope.id, s.pdfOrientation.id, s.pdfColorMode.id))
        assertTrue(s.pdfShowFrame && s.showGrid)
    }

    /** v0.9까지의 저장소와 13개짜리 초안에는 격자 표시가 없다. */
    @Test
    fun gridVisibilityIsOptionalInOldData() {
        val preferences = FakePreferences(emptyMap())
        AppSettingsStore(preferences).save(changed)
        assertEquals(false, preferences.all["showGrid"])
        val old = preferences.all.filterKeys { it != "showGrid" }.mapValues { it.value!! }
        assertEquals(changed.copy(showGrid = true), AppSettingsStore(FakePreferences(old)).load())
        assertTrue(load("showGrid" to "false").showGrid)
        val saved = with(DraftSaver) { SaverScope { true }.save(changed) } as List<*>
        assertEquals(14, saved.size)
        assertEquals(false, saved[13])
        assertEquals(changed.copy(showGrid = true), DraftSaver.restore(checkNotNull(saved.take(13).map { it!! })))
    }

    /** PDF 항목이 없던 저장소는 다른 값을 지킨 채 PDF 기본값으로 읽는다. */
    @Test
    fun storageWithoutPdfKeysKeepsItsValues() {
        val pdf = AppSettings()
        val old = changed.copy(
            pdfScope = pdf.pdfScope,
            pdfOrientation = pdf.pdfOrientation,
            pdfShowFrame = pdf.pdfShowFrame,
            pdfColorMode = pdf.pdfColorMode,
        )
        val preferences = FakePreferences(emptyMap())
        AppSettingsStore(preferences).save(changed)
        val stored = preferences.all.filterKeys { !it.startsWith("pdf") }.mapValues { it.value!! }
        assertEquals(4, preferences.all.size - stored.size)
        assertEquals(old, AppSettingsStore(FakePreferences(stored)).load())
    }

    @Test
    fun invalidPdfItemsFallBackOneByOne() {
        assertEquals(
            AppSettings(pdfOrientation = PdfOrientation.Landscape, pdfColorMode = PdfColorMode.Monochrome),
            load("pdfScope" to "page", "pdfOrientation" to "landscape", "pdfShowFrame" to "no", "pdfColorMode" to "monochrome"),
        )
        assertEquals(
            AppSettings(pdfScope = PdfExportScope.Region, pdfShowFrame = false),
            load("pdfScope" to "region", "pdfOrientation" to 1, "pdfShowFrame" to false, "pdfColorMode" to "Color"),
        )
    }

    @Test
    fun everyPdfChoiceRoundTrips() {
        val store = AppSettingsStore(FakePreferences(emptyMap()))
        for (scope in PdfExportScope.entries) for (orientation in PdfOrientation.entries) for (color in PdfColorMode.entries) {
            for (frame in listOf(true, false)) {
                val s = AppSettings(
                    pdfScope = scope, pdfOrientation = orientation, pdfShowFrame = frame, pdfColorMode = color,
                )
                assertTrue(store.save(s))
                assertEquals(s, store.load())
            }
        }
    }

    /** 초안은 적용하기 전까지 저장소를 바꾸지 않고, 회전해도 남으며, 이전 형식의 배열도 읽는다. */
    @Test
    fun draftSurvivesRecreationAndResetNeedsApply() {
        val store = AppSettingsStore(FakePreferences(emptyMap()))
        store.save(changed)
        val saved = with(DraftSaver) { SaverScope { true }.save(changed) } as List<*>
        assertEquals(changed, DraftSaver.restore(saved))
        val old = checkNotNull(DraftSaver.restore(saved.take(9)))
        assertEquals(PdfExportScope.All, old.pdfScope)
        assertTrue(old.pdfShowFrame)
        assertEquals(changed.gridStepMm, old.gridStepMm, 0.0)
        // 초기화한 초안을 버리면 저장된 값이 그대로고, 적용하면 기본값이 된다.
        val reset = AppSettings()
        assertEquals(changed, store.load())
        assertTrue(store.save(reset))
        assertEquals(reset, store.load())
    }

    /** 손상되거나 길이가 다른 초안도 읽을 수 있는 항목은 그대로 쓴다. */
    @Test
    fun brokenDraftFallsBackOneByOne() {
        @Suppress("UNCHECKED_CAST")
        val saved = with(DraftSaver) { SaverScope { true }.save(changed) } as List<Any>
        fun restore(items: List<Any>) = checkNotNull(DraftSaver.restore(items))
        assertEquals(AppSettings(), restore(emptyList()))
        for (length in saved.indices) {
            // 잘린 뒤쪽만 기본값이다.
            val tail = with(DraftSaver) { SaverScope { true }.save(AppSettings()) } as List<*>
            val expected = saved.take(length) + tail.drop(length).map { checkNotNull(it) }
            assertEquals("$length", restore(expected), restore(saved.take(length)))
        }
        val wrong = listOf<Any>("10", 3, 7.5, Double.NaN, 9, "참", 1, 0.0, "거짓", "page", 4, "예", "sepia", "끔")
        assertEquals(AppSettings(), restore(wrong))
        for (i in saved.indices) {
            val one = restore(saved.toMutableList().also { it[i] = wrong[i] })
            val kept = with(DraftSaver) { SaverScope { true }.save(one) } as List<*>
            assertEquals("$i 밖은 그대로", saved.filterIndexed { j, _ -> j != i }, kept.filterIndexed { j, _ -> j != i })
        }
        assertEquals("모두 끈 스냅", emptySet<SnapKind>(), restore(saved.toMutableList().also { it[1] = "" }).snaps)
        assertEquals(AppSettings.DEFAULT_SNAPS, restore(saved.toMutableList().also { it[1] = "grid,unknown" }).snaps)
        assertEquals(setOf(SnapKind.Ortho), restore(saved.toMutableList().also { it[1] = "ortho,polar" }).snaps)
        assertEquals(changed, restore(saved + "다음 버전의 값"))
    }

    /** v0.4가 남긴 두 값은 그대로 이어받는다. */
    @Test
    fun inheritsExistingKeys() {
        assertEquals(
            AppSettings(haptics = false, penOnly = true),
            load("haptics" to false, "penOnly" to true, "title" to "도면", "dirty" to true),
        )
    }

    @Test
    fun invalidItemsFallBackOneByOne() {
        val s = load(
            "gridStepMm" to 7f,
            "textHeightMm" to "크게",
            "extrusionHeightMm" to Float.NaN,
            "coordinateDecimals" to 9,
            "haptics" to 1,
            "snaps" to setOf("endpoint", "unknown"),
            "penOnly" to true,
            "autosaveEnabled" to false,
        )
        assertEquals(AppSettings(penOnly = true, autosaveEnabled = false), s)
        assertEquals(AppSettings(), load("snaps" to "endpoint", "coordinateDecimals" to 1f))
    }

    @Test
    fun emptySnapsDifferFromMissing() {
        assertEquals(emptySet<SnapKind>(), load("snaps" to emptySet<String>()).snaps)
        assertEquals(AppSettings.DEFAULT_SNAPS, load().snaps)
    }

    @Test
    fun orthoAndPolarAreExclusive() {
        val ortho = AppSettings().withSnap(SnapKind.Ortho, true)
        assertTrue(SnapKind.Ortho in ortho.snaps)
        val polar = ortho.withSnap(SnapKind.Polar, true)
        assertTrue(SnapKind.Polar in polar.snaps && SnapKind.Ortho !in polar.snaps)
        assertEquals(AppSettings(), polar.withSnap(SnapKind.Polar, false))
        assertEquals(setOf(SnapKind.Ortho), load("snaps" to setOf("polar", "ortho")).snaps)
        assertEquals(7, ortho.withSnap(SnapKind.Endpoint, true).snaps.size)
    }

    @Test
    fun roundTripAndResetKeepOtherValues() {
        val preferences = FakePreferences(mapOf("title" to "내 도면", "dirty" to true))
        val store = AppSettingsStore(preferences)
        assertTrue(store.save(changed))
        assertEquals(changed, store.load())
        assertTrue(store.save(changed.copy(snaps = emptySet())))
        assertEquals(emptySet<SnapKind>(), store.load().snaps)
        assertTrue(store.save(AppSettings()))
        assertEquals(AppSettings(), store.load())
        assertEquals("내 도면", preferences.all["title"])
        assertEquals(true, preferences.all["dirty"])
    }

    @Test
    fun failedSaveIsReported() {
        val preferences = FakePreferences(emptyMap(), writable = false)
        assertFalse(AppSettingsStore(preferences).save(changed))
        assertEquals(AppSettings(), AppSettingsStore(preferences).load())
    }

    @Test
    fun coordinatesNeverShowNegativeZero() {
        assertEquals("12.35", 12.346.mm())
        assertEquals("12.3", 12.346.mm(1))
        assertEquals("12", 12.346.mm(0))
        assertEquals(listOf("0", "0.0", "0.00"), (0..2).map { (-0.004).mm(it) })
        assertEquals("-0.01", (-0.006).mm())
        assertEquals("-10", (-10.2).mm(0))
    }
}

/** 쓰기를 [commit]에서만 반영하는 메모리 저장소. */
private class FakePreferences(initial: Map<String, Any>, private val writable: Boolean = true) : SharedPreferences {
    private val values = initial.toMutableMap()

    override fun getAll(): Map<String, *> = values
    override fun contains(key: String) = key in values
    override fun getString(key: String, default: String?) = values[key] as String? ?: default
    override fun getStringSet(key: String, default: Set<String>?): Set<String>? = throw UnsupportedOperationException()
    override fun getInt(key: String, default: Int) = values[key] as Int? ?: default
    override fun getLong(key: String, default: Long) = values[key] as Long? ?: default
    override fun getFloat(key: String, default: Float) = values[key] as Float? ?: default
    override fun getBoolean(key: String, default: Boolean) = values[key] as Boolean? ?: default
    override fun registerOnSharedPreferenceChangeListener(l: SharedPreferences.OnSharedPreferenceChangeListener) = Unit
    override fun unregisterOnSharedPreferenceChangeListener(l: SharedPreferences.OnSharedPreferenceChangeListener) = Unit

    override fun edit() = object : SharedPreferences.Editor {
        private val changes = mutableMapOf<String, Any>()

        private fun put(key: String, value: Any) = apply { changes[key] = value }
        override fun putString(key: String, value: String?) = put(key, value!!)
        override fun putStringSet(key: String, value: Set<String>?) = put(key, value!!)
        override fun putInt(key: String, value: Int) = put(key, value)
        override fun putLong(key: String, value: Long) = put(key, value)
        override fun putFloat(key: String, value: Float) = put(key, value)
        override fun putBoolean(key: String, value: Boolean) = put(key, value)
        override fun remove(key: String) = throw UnsupportedOperationException()
        override fun clear() = throw AssertionError("저장소 전체를 지우면 안 된다")
        override fun apply() = throw UnsupportedOperationException()
        override fun commit(): Boolean {
            if (writable) values += changes
            return writable
        }
    }
}
