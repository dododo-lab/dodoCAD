package com.dodocad.app.ui.components

import androidx.annotation.StringRes
import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import com.dodocad.app.R
import com.dodocad.app.bridge.CadTool
import com.dodocad.app.bridge.DimensionField
import com.dodocad.app.bridge.EntityKind
import com.dodocad.app.bridge.HudState
import com.dodocad.app.bridge.LayerLineType
import com.dodocad.app.bridge.SnapKind
import com.dodocad.app.bridge.SolidSummary
import com.dodocad.app.viewmodel.ArrayField
import com.dodocad.app.viewmodel.PdfColorMode
import com.dodocad.app.viewmodel.PdfExportScope
import com.dodocad.app.viewmodel.PdfOrientation
import com.dodocad.app.viewmodel.PropertyField
import java.util.Locale

@get:StringRes
val CadTool.label: Int
    get() = when (this) {
        CadTool.Select -> R.string.tool_select
        CadTool.Line -> R.string.tool_line
        CadTool.Polyline -> R.string.tool_polyline
        CadTool.Circle -> R.string.tool_circle
        CadTool.Arc -> R.string.tool_arc
        CadTool.Rectangle -> R.string.tool_rectangle
        CadTool.Text -> R.string.tool_text
        CadTool.Move -> R.string.tool_move
        CadTool.Copy -> R.string.tool_copy
        CadTool.Rotate -> R.string.tool_rotate
        CadTool.Scale -> R.string.tool_scale
        CadTool.Mirror -> R.string.tool_mirror
        CadTool.Offset -> R.string.tool_offset
        CadTool.Trim -> R.string.tool_trim
        CadTool.Extend -> R.string.tool_extend
        CadTool.Fillet -> R.string.tool_fillet
        CadTool.Chamfer -> R.string.tool_chamfer
        CadTool.Delete -> R.string.tool_delete
        CadTool.Distance -> R.string.tool_distance
        CadTool.Angle -> R.string.tool_angle
        CadTool.Radius -> R.string.tool_radius
        CadTool.Area -> R.string.tool_area
        CadTool.Extrude -> R.string.tool_extrude
        CadTool.Orbit -> R.string.tool_orbit
        CadTool.Fit -> R.string.tool_fit
        CadTool.PdfArea -> R.string.tool_pdf_area
    }

@get:StringRes
val SnapKind.label: Int
    get() = when (this) {
        SnapKind.Endpoint -> R.string.snap_endpoint
        SnapKind.Midpoint -> R.string.snap_midpoint
        SnapKind.Center -> R.string.snap_center
        SnapKind.Quadrant -> R.string.snap_quadrant
        SnapKind.Intersection -> R.string.snap_intersection
        SnapKind.Perpendicular -> R.string.snap_perpendicular
        SnapKind.Grid -> R.string.snap_grid
        SnapKind.Ortho -> R.string.snap_ortho
        SnapKind.Polar -> R.string.snap_polar
    }

/** 정밀 HUD의 짧은 이름. */
@get:StringRes
val SnapKind.badge: Int
    get() = if (this == SnapKind.Intersection) R.string.hud_snap_intersection else label

@get:StringRes
val DimensionField.label: Int
    get() = when (this) {
        DimensionField.Length -> R.string.field_length
        DimensionField.Angle -> R.string.field_angle
        DimensionField.Absolute -> R.string.field_absolute
        DimensionField.Relative -> R.string.field_relative
        DimensionField.Height -> R.string.field_height
        DimensionField.Scale -> R.string.field_scale
    }

@get:StringRes
val LayerLineType.label: Int
    get() = when (this) {
        LayerLineType.Continuous -> R.string.line_continuous
        LayerLineType.Center -> R.string.line_center
        LayerLineType.Hidden -> R.string.line_hidden
    }

@get:StringRes
val PdfExportScope.label: Int
    get() = when (this) {
        PdfExportScope.All -> R.string.pdf_scope_all
        PdfExportScope.Region -> R.string.pdf_scope_region
        PdfExportScope.Selection -> R.string.pdf_scope_selection
    }

@get:StringRes
val PdfOrientation.label: Int
    get() = when (this) {
        PdfOrientation.Auto -> R.string.pdf_orientation_auto
        PdfOrientation.Landscape -> R.string.pdf_orientation_landscape
        PdfOrientation.Portrait -> R.string.pdf_orientation_portrait
    }

@get:StringRes
val PdfColorMode.label: Int
    get() = when (this) {
        PdfColorMode.Color -> R.string.pdf_color_color
        PdfColorMode.Monochrome -> R.string.pdf_color_monochrome
    }

/** 캡처 막대의 칩 문구. */
@get:StringRes
val PdfOrientation.chip: Int
    get() = when (this) {
        PdfOrientation.Auto -> R.string.pdf_chip_auto
        PdfOrientation.Landscape -> R.string.pdf_chip_landscape
        PdfOrientation.Portrait -> R.string.pdf_chip_portrait
    }

@get:StringRes
val PdfOrientation.state: Int
    get() = when (this) {
        PdfOrientation.Auto -> R.string.pdf_summary_auto
        PdfOrientation.Landscape -> R.string.pdf_summary_landscape
        PdfOrientation.Portrait -> R.string.pdf_summary_portrait
    }

@get:StringRes
val EntityKind.label: Int
    get() = when (this) {
        EntityKind.Line -> R.string.kind_line
        EntityKind.Circle -> R.string.tool_circle
        EntityKind.Rectangle -> R.string.tool_rectangle
        EntityKind.Arc -> R.string.tool_arc
        EntityKind.Polyline -> R.string.tool_polyline
        EntityKind.Text -> R.string.tool_text
        EntityKind.Dimension -> R.string.kind_dimension
    }

@get:StringRes
val PropertyField.label: Int
    get() = when (this) {
        PropertyField.Length -> R.string.property_length
        PropertyField.Angle -> R.string.property_angle
        PropertyField.Radius -> R.string.property_radius
        PropertyField.Width -> R.string.property_width
        PropertyField.Height -> R.string.property_height
        PropertyField.Rotation -> R.string.property_rotation
        PropertyField.Content -> R.string.text_content
        PropertyField.StartAngle -> R.string.property_start_angle
        PropertyField.SweepAngle -> R.string.property_sweep_angle
    }

/** 입력이 잘못됐을 때의 이유. */
@get:StringRes
val PropertyField.problem: Int
    get() = when {
        this == PropertyField.Content -> R.string.text_content_empty
        this == PropertyField.SweepAngle -> R.string.property_sweep_invalid
        positive -> R.string.property_positive
        else -> R.string.property_number
    }

@get:StringRes
val ArrayField.label: Int
    get() = when (this) {
        ArrayField.Rows -> R.string.array_rows
        ArrayField.Cols -> R.string.array_cols
        ArrayField.Dx -> R.string.array_dx
        ArrayField.Dy -> R.string.array_dy
        ArrayField.Cx -> R.string.array_cx
        ArrayField.Cy -> R.string.array_cy
        ArrayField.Count -> R.string.array_count
        ArrayField.Angle -> R.string.array_angle
    }

/** 여러 단계를 거치는 도구의 다음 동작 안내. */
@get:StringRes
val HudState.guide: Int?
    get() = when (tool) {
        CadTool.Text -> R.string.guide_text.takeIf { textPrompt == null }
        CadTool.Scale -> when {
            selection.isEmpty() -> R.string.guide_select
            !pending -> R.string.guide_scale_base
            else -> R.string.guide_scale_value
        }

        CadTool.Mirror -> when {
            selection.isEmpty() -> R.string.guide_select
            !pending -> R.string.guide_mirror_first
            else -> R.string.guide_mirror_second
        }

        CadTool.Extend -> R.string.guide_extend
        CadTool.Fillet -> if (pending) R.string.guide_fillet_second else R.string.guide_fillet_first
        CadTool.Chamfer -> if (pending) R.string.guide_chamfer_second else R.string.guide_chamfer_first
        else -> null
    }

/** 안내에 넣을 값. 모깎기와 모따기의 둘째 단계에서만 적용할 반지름이나 거리(mm)이고, 나머지는 `null`이다. */
val HudState.guideValue: String?
    get() {
        if (!pending || (tool != CadTool.Fillet && tool != CadTool.Chamfer)) return null
        val value = dimensionValue?.takeIf { it.toFiniteOrNull() != null } ?: return DEFAULT_CORNER_MM
        // 실제로 적용할 값이므로 반올림하지 않는다.
        return if ('.' in value) value.trimEnd('0').trimEnd('.') else value
    }

/** 네이티브가 모깎기와 모따기에 쓰는 기본값. */
private const val DEFAULT_CORNER_MM = "5"

/** 화면과 화면 읽기가 함께 쓰는 안내 문장. */
@Composable
fun HudState.guideText(): String? = guide?.let { id ->
    guideValue?.let { stringResource(id, it) } ?: stringResource(id)
}

/** 5.0처럼 소수가 없는 값은 정수로 줄여 적는다. */
fun Double.short(): String = if (this % 1.0 == 0.0 && this in -1e9..1e9) toLong().toString() else toString()

/** 네이티브 입력 형식과 같은 소수점을 쓰도록 로캘을 고정한다. */
fun Double.mm(decimals: Int = 2): String {
    val text = String.format(Locale.ROOT, "%.${decimals}f", this)
    // 0으로 반올림된 음수에 부호만 남지 않게 한다.
    return if (text.none { it in '1'..'9' }) text.removePrefix("-") else text
}

/** 입력란에 처음 보일 값. 소수 여섯째 자리까지만 적고 남는 0은 뺀다. */
fun Double.editable(): String = mm(6).trimEnd('0').trimEnd('.')

/** 사람이 적은 수. 소수점으로 쉼표를 내는 키보드도 받아들인다. */
fun String.toFiniteOrNull(): Double? =
    trim().replace(',', '.').replace('−', '-').toDoubleOrNull()?.takeIf(Double::isFinite)

/** 소수 첫째 자리까지 적은 배율(px/mm). 0으로 보일 만큼 작으면 따로 적고, 값을 모르면 `null`이다. */
fun Double.zoomText(): String? = when {
    !isFinite() || this <= 0.0 -> null
    else -> mm(1).takeIf { it != "0.0" } ?: "<0.1"
}

/** PDF 영역의 변 길이. 최대 소수 둘째 자리이며 0으로 보일 만큼 작은 값은 따로 적는다. */
fun Double.areaMm(): String = when {
    this <= 0.0 -> "0"
    this < 0.01 -> "<0.01"
    else -> mm().trimEnd('0').trimEnd('.')
}

/** 체적과 단위. 1,000 mm³부터는 cm³로 적는다. */
fun SolidSummary.volumeText(): String =
    if (volumeMm3 >= 1_000.0) "${(volumeMm3 / 1_000.0).areaMm()} cm³" else "${volumeMm3.areaMm()} mm³"
