package com.dodocad.app.viewmodel

import android.annotation.SuppressLint
import android.content.SharedPreferences
import com.dodocad.app.bridge.SnapKind

/** 파일 메뉴의 'PDF로 내보내기'가 쓰는 범위. [id]는 저장소와 네이티브가 함께 쓴다. */
enum class PdfExportScope(val id: String) { All("all"), Region("region"), Selection("selection") }

enum class PdfOrientation(val id: String) { Auto("auto"), Landscape("landscape"), Portrait("portrait") }

enum class PdfColorMode(val id: String) { Color("color"), Monochrome("monochrome") }

/** 앱 설정. 값은 모두 [AppSettings.Companion]의 선택지 안에 있다. */
data class AppSettings(
    val gridStepMm: Double = 10.0,
    val snaps: Set<SnapKind> = DEFAULT_SNAPS,
    val textHeightMm: Double = 5.0,
    val extrusionHeightMm: Double = 18.0,
    val coordinateDecimals: Int = 2,
    val haptics: Boolean = true,
    val penOnly: Boolean = false,
    val launchMotion: Boolean = true,
    val autosaveEnabled: Boolean = true,
    val pdfScope: PdfExportScope = PdfExportScope.All,
    val pdfOrientation: PdfOrientation = PdfOrientation.Auto,
    val pdfShowFrame: Boolean = true,
    val pdfColorMode: PdfColorMode = PdfColorMode.Color,
    /** 2D와 3D의 격자 표시. 열려 있는 도면에도 바로 적용한다. */
    val showGrid: Boolean = true,
) {
    /** 스냅 하나를 켜거나 끈다. 직교와 극좌표는 마지막에 켠 것만 남는다. */
    fun withSnap(kind: SnapKind, enabled: Boolean): AppSettings {
        val rival = when (kind) {
            SnapKind.Ortho -> SnapKind.Polar
            SnapKind.Polar -> SnapKind.Ortho
            else -> null
        }
        return copy(snaps = if (enabled) snaps - setOfNotNull(rival) + kind else snaps - kind)
    }

    companion object {
        val GRID_STEPS_MM = listOf(1.0, 5.0, 10.0, 25.0, 50.0)
        val TEXT_HEIGHTS_MM = listOf(3.5, 5.0, 7.0, 10.0)
        val EXTRUSION_HEIGHTS_MM = listOf(5.0, 10.0, 18.0, 25.0, 50.0)
        val COORDINATE_DECIMALS = listOf(0, 1, 2)
        val DEFAULT_SNAPS = setOf(
            SnapKind.Endpoint, SnapKind.Midpoint, SnapKind.Center, SnapKind.Intersection, SnapKind.Perpendicular,
            SnapKind.Quadrant,
        )

        /** 저장한 이름의 스냅. 모르는 이름이 섞여 있으면 `null`이고, 함께 켤 수 없는 극좌표는 직교에 밀린다. */
        fun snapsOf(ids: Collection<*>): Set<SnapKind>? {
            val kinds = ids.map { id -> (id as? String)?.let(SnapKind::of) ?: return null }.toSet()
            return if (SnapKind.Ortho in kinds) kinds - SnapKind.Polar else kinds
        }
    }
}

/** 설정을 읽고 쓴다. 같은 저장소의 다른 값(복구한 도면의 제목 등)은 건드리지 않는다. */
class AppSettingsStore(private val preferences: SharedPreferences) {
    /** 없거나 형식·범위가 잘못된 항목만 기본값으로 되돌린다. */
    fun load(): AppSettings {
        val stored: Map<String, *> = preferences.all
        val default = AppSettings()
        fun choice(key: String, allowed: List<Double>, fallback: Double): Double =
            (stored[key] as? Number)?.toDouble()?.takeIf { it in allowed } ?: fallback

        fun flag(key: String, fallback: Boolean): Boolean = stored[key] as? Boolean ?: fallback
        return AppSettings(
            gridStepMm = choice(KEY_GRID_STEP, AppSettings.GRID_STEPS_MM, default.gridStepMm),
            // 저장한 빈 집합은 '모두 끔'이다.
            snaps = (stored[KEY_SNAPS] as? Set<*>)?.let(AppSettings::snapsOf) ?: default.snaps,
            textHeightMm = choice(KEY_TEXT_HEIGHT, AppSettings.TEXT_HEIGHTS_MM, default.textHeightMm),
            extrusionHeightMm =
                choice(KEY_EXTRUSION_HEIGHT, AppSettings.EXTRUSION_HEIGHTS_MM, default.extrusionHeightMm),
            coordinateDecimals =
                (stored[KEY_DECIMALS] as? Int)?.takeIf { it in AppSettings.COORDINATE_DECIMALS }
                    ?: default.coordinateDecimals,
            haptics = flag(KEY_HAPTICS, default.haptics),
            penOnly = flag(KEY_PEN_ONLY, default.penOnly),
            launchMotion = flag(KEY_LAUNCH_MOTION, default.launchMotion),
            autosaveEnabled = flag(KEY_AUTOSAVE, default.autosaveEnabled),
            pdfScope = PdfExportScope.entries.firstOrNull { it.id == stored[KEY_PDF_SCOPE] } ?: default.pdfScope,
            pdfOrientation =
                PdfOrientation.entries.firstOrNull { it.id == stored[KEY_PDF_ORIENTATION] } ?: default.pdfOrientation,
            pdfShowFrame = flag(KEY_PDF_SHOW_FRAME, default.pdfShowFrame),
            pdfColorMode =
                PdfColorMode.entries.firstOrNull { it.id == stored[KEY_PDF_COLOR_MODE] } ?: default.pdfColorMode,
            showGrid = flag(KEY_SHOW_GRID, default.showGrid),
        )
    }

    /** 모든 항목을 한 번에 쓰고 디스크까지 성공했는지 돌려준다. UI 스레드에서 부르지 않는다. */
    @SuppressLint("UseKtx") // KTX의 edit은 저장 결과를 돌려주지 않는다.
    fun save(settings: AppSettings): Boolean = preferences.edit()
        .putFloat(KEY_GRID_STEP, settings.gridStepMm.toFloat())
        .putStringSet(KEY_SNAPS, settings.snaps.map(SnapKind::id).toSet())
        .putFloat(KEY_TEXT_HEIGHT, settings.textHeightMm.toFloat())
        .putFloat(KEY_EXTRUSION_HEIGHT, settings.extrusionHeightMm.toFloat())
        .putInt(KEY_DECIMALS, settings.coordinateDecimals)
        .putBoolean(KEY_HAPTICS, settings.haptics)
        .putBoolean(KEY_PEN_ONLY, settings.penOnly)
        .putBoolean(KEY_LAUNCH_MOTION, settings.launchMotion)
        .putBoolean(KEY_AUTOSAVE, settings.autosaveEnabled)
        .putString(KEY_PDF_SCOPE, settings.pdfScope.id)
        .putString(KEY_PDF_ORIENTATION, settings.pdfOrientation.id)
        .putBoolean(KEY_PDF_SHOW_FRAME, settings.pdfShowFrame)
        .putString(KEY_PDF_COLOR_MODE, settings.pdfColorMode.id)
        .putBoolean(KEY_SHOW_GRID, settings.showGrid)
        .commit()

    companion object {
        const val KEY_GRID_STEP = "gridStepMm"
        const val KEY_SNAPS = "snaps"
        const val KEY_TEXT_HEIGHT = "textHeightMm"
        const val KEY_EXTRUSION_HEIGHT = "extrusionHeightMm"
        const val KEY_DECIMALS = "coordinateDecimals"

        /** v0.4까지 쓰던 이름이라 바꾸지 않는다. */
        const val KEY_HAPTICS = "haptics"
        const val KEY_PEN_ONLY = "penOnly"
        const val KEY_LAUNCH_MOTION = "launchMotion"
        const val KEY_AUTOSAVE = "autosaveEnabled"
        const val KEY_PDF_SCOPE = "pdfScope"
        const val KEY_PDF_ORIENTATION = "pdfOrientation"
        const val KEY_PDF_SHOW_FRAME = "pdfShowFrame"
        const val KEY_PDF_COLOR_MODE = "pdfColorMode"
        const val KEY_SHOW_GRID = "showGrid"
    }
}
