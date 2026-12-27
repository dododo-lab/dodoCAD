package com.dodocad.app

import android.content.SharedPreferences
import com.dodocad.app.bridge.SnapKind
import com.dodocad.app.ui.components.mm
import com.dodocad.app.viewmodel.AppSettings
import com.dodocad.app.viewmodel.AppSettingsStore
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
    )

    private fun load(vararg stored: Pair<String, Any>) = AppSettingsStore(FakePreferences(stored.toMap())).load()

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
