package com.dodocad.app.viewmodel

import androidx.annotation.StringRes
import com.dodocad.app.R
import com.dodocad.app.bridge.EntityDetails
import com.dodocad.app.bridge.LayerLineType
import com.dodocad.app.bridge.SelectionBounds
import com.dodocad.app.bridge.ViewPreset
import com.dodocad.app.ui.components.editable
import com.dodocad.app.ui.components.toFiniteOrNull
import java.math.BigInteger
import kotlin.math.abs
import kotlin.math.hypot
import org.json.JSONObject

/** `nativeExecuteAction`이 받는 JSON. 네이티브는 빠지거나 남는 키와 다른 형식을 모두 거절한다. */
object CadActions {
    fun selectAll(): String = action("selectAll")

    fun clearSelection(): String = action("clearSelection")

    fun setEntityLayer(layerId: Long): String = action("setEntityLayer", "layerId" to layerId)

    fun setEntityConstruction(construction: Boolean): String =
        action("setEntityConstruction", "construction" to construction)

    /** @param values 종류별 편집 필드 전부. */
    fun updateEntity(entity: EntityDetails, values: Map<PropertyField, Any>): String = action(
        "updateEntity",
        "id" to entity.id,
        "kind" to entity.kind.id,
        *values.map { (field, value) -> field.key to value }.toTypedArray(),
    )

    fun join(): String = action("join")

    fun explode(): String = action("explode")

    fun setPolylineClosed(id: Long, closed: Boolean): String =
        action("updateEntity", "id" to id, "kind" to "polyline", "closed" to closed)

    /** @param colorHex `#RRGGBB`. */
    fun updateLayer(layerId: Long, name: String, colorHex: String, lineType: LayerLineType, extrudable: Boolean): String =
        action(
            "updateLayer",
            "layerId" to layerId,
            "name" to name,
            "colorHex" to colorHex,
            "lineType" to lineType.id,
            "extrudable" to extrudable,
        )

    fun setGridVisible(visible: Boolean): String = action("setGridVisible", "visible" to visible)

    fun setView3D(preset: ViewPreset): String = action("setView3D", "preset" to preset.id)

    fun rectangularArray(rows: Int, cols: Int, dx: Double, dy: Double): String =
        action("rectangularArray", "rows" to rows, "cols" to cols, "dx" to dx, "dy" to dy)

    fun polarArray(cx: Double, cy: Double, count: Int, angleDeg: Double, rotateItems: Boolean): String = action(
        "polarArray", "cx" to cx, "cy" to cy, "count" to count, "angleDeg" to angleDeg, "rotateItems" to rotateItems,
    )

    private fun action(name: String, vararg values: Pair<String, Any>): String =
        JSONObject().put("action", name).apply { for ((key, value) in values) put(key, value) }.toString()
}

/** 인스펙터에서 고칠 수 있는 항목. [key]는 요청의 키이자 네이티브 오류의 `field`다. */
enum class PropertyField(val key: String, val positive: Boolean = false) {
    Length("lengthMm", positive = true),
    Angle("angleDeg"),
    Radius("radiusMm", positive = true),
    Width("widthMm", positive = true),
    Height("heightMm", positive = true),
    Rotation("rotationDeg"),

    /** 호의 각도. +X 기준 반시계가 양수다. */
    StartAngle("startDeg"),

    /** 음수면 시계 방향으로 그린 뒤 네이티브가 같은 궤적의 반시계 호로 바꾼다. */
    SweepAngle("sweepDeg"),
    Content("content"),
}

/** 고칠 수 있는 항목과 도면의 현재 값. 읽기 전용 종류는 비어 있다. */
private val EntityDetails.values: Map<PropertyField, Any>
    get() = when (this) {
        is EntityDetails.Line -> mapOf(PropertyField.Length to lengthMm, PropertyField.Angle to angleDeg)
        is EntityDetails.Circle -> mapOf(PropertyField.Radius to radiusMm)
        is EntityDetails.Rectangle ->
            mapOf(PropertyField.Width to widthMm, PropertyField.Height to heightMm, PropertyField.Rotation to rotationDeg)

        is EntityDetails.Text ->
            mapOf(PropertyField.Content to content, PropertyField.Height to heightMm, PropertyField.Rotation to rotationDeg)

        is EntityDetails.Arc -> if (startDeg == null) {
            emptyMap()
        } else {
            mapOf(
                PropertyField.Radius to radiusMm,
                PropertyField.StartAngle to startDeg,
                PropertyField.SweepAngle to sweepDeg,
            )
        }

        is EntityDetails.Polyline, is EntityDetails.Dimension -> emptyMap()
    }

/**
 * 속성 입력의 초안. 화면과 분리해 단위 테스트한다.
 *
 * 화면에는 반올림한 값을 보이지만, 고치지 않은 항목은 도면의 원래 값을 그대로 돌려보낸다.
 */
data class PropertyDraft(val entity: EntityDetails, private val edits: Map<PropertyField, String> = emptyMap()) {
    val fields: List<PropertyField> get() = entity.values.keys.toList()

    /** 하나라도 원래 값과 다른지. 원래 값으로 되돌리면 다시 거짓이 된다. */
    val dirty: Boolean get() = fields.any(::changed)

    val valid: Boolean get() = fields.none(::invalid)

    fun text(field: PropertyField): String = edits[field] ?: shown(field)

    fun type(field: PropertyField, text: String): PropertyDraft = copy(edits = edits + (field to text))

    fun invalid(field: PropertyField): Boolean = changed(field) && when (field) {
        PropertyField.Content -> text(field).isBlank()
        PropertyField.SweepAngle -> text(field).toFiniteOrNull().let { it == null || it == 0.0 || abs(it) >= 360.0 }
        else -> text(field).toFiniteOrNull().let { it == null || (field.positive && it <= 0.0) }
    }

    /** 보낼 요청. 고친 것이 없거나 잘못된 항목이 있으면 `null`. */
    fun request(): String? = if (!dirty || !valid) {
        null
    } else {
        CadActions.updateEntity(
            entity,
            entity.values.mapValues { (field, original) ->
                when {
                    !changed(field) -> original
                    field == PropertyField.Content -> text(field)
                    else -> checkNotNull(text(field).toFiniteOrNull())
                }
            },
        )
    }

    private fun shown(field: PropertyField): String = when (val value = entity.values[field]) {
        is Double -> value.editable()
        else -> value?.toString().orEmpty()
    }

    private fun changed(field: PropertyField): Boolean {
        val (text, original) = text(field) to shown(field)
        if (text == original) return false
        return field == PropertyField.Content || text.toFiniteOrNull() != original.toFiniteOrNull()
    }
}

enum class ArrayField { Rows, Cols, Dx, Dy, Cx, Cy, Count, Angle }

sealed interface ArrayRequest {
    data class Rectangular(val rows: Int, val cols: Int, val dx: Double, val dy: Double) : ArrayRequest

    data class Polar(
        val cx: Double,
        val cy: Double,
        val count: Int,
        val angleDeg: Double,
        val rotateItems: Boolean,
    ) : ArrayRequest
}

sealed interface ArrayCheck {
    /** @property total 원본을 포함한 객체 수. */
    data class Ready(val request: ArrayRequest, val total: Int, val added: Int) : ArrayCheck

    /** @property field 고칠 항목. 여러 항목에 걸친 문제면 `null`. */
    data class Invalid(val field: ArrayField?, @param:StringRes val reason: Int) : ArrayCheck
}

/** 배열 복사 창의 초안. 탭을 바꿔도 두 탭의 입력을 모두 유지하고 보이는 탭만 검사한다. */
data class ArrayDraft(
    val polar: Boolean = false,
    val rotateItems: Boolean = true,
    private val edits: Map<ArrayField, String> = emptyMap(),
) {
    val fields: List<ArrayField>
        get() = if (polar) {
            listOf(ArrayField.Cx, ArrayField.Cy, ArrayField.Count, ArrayField.Angle)
        } else {
            listOf(ArrayField.Rows, ArrayField.Cols, ArrayField.Dx, ArrayField.Dy)
        }

    fun text(field: ArrayField, bounds: SelectionBounds): String = edits[field] ?: when (field) {
        ArrayField.Rows -> "2"
        ArrayField.Cols -> "3"
        ArrayField.Dx, ArrayField.Dy -> "20"
        ArrayField.Cx -> bounds.centerX.editable()
        ArrayField.Cy -> bounds.centerY.editable()
        ArrayField.Count -> "6"
        ArrayField.Angle -> "360"
    }

    fun type(field: ArrayField, text: String): ArrayDraft = copy(edits = edits + (field to text))

    /** 보이는 탭을 검사한다. 네이티브도 같은 규칙으로 다시 확인한다. */
    fun check(selected: Int, bounds: SelectionBounds): ArrayCheck {
        val numbers = fields.filter { it !in COUNTS }.associateWith { number(it, bounds) }
        val counts = fields.filter { it in COUNTS }.associateWith { text(it, bounds).trim().toBigIntegerOrNull() }
        for ((field, n) in counts) {
            val (min, reason) = when (field) {
                ArrayField.Rows -> 1 to R.string.array_rows_invalid
                ArrayField.Cols -> 1 to R.string.array_cols_invalid
                else -> 2 to R.string.array_count_invalid
            }
            if (n == null || n < min.toBigInteger()) return ArrayCheck.Invalid(field, reason)
        }
        for ((field, n) in numbers) if (n == null) return ArrayCheck.Invalid(field, R.string.input_check)
        val sets = counts.values.filterNotNull().fold(BigInteger.ONE, BigInteger::multiply)
        val added = selected.toBigInteger() * (sets - BigInteger.ONE)
        if (added > MAX_COPIES.toBigInteger()) return ArrayCheck.Invalid(null, R.string.array_limit)
        fun n(field: ArrayField) = checkNotNull(counts[field]).toInt()
        fun v(field: ArrayField) = checkNotNull(numbers[field])

        val request = if (polar) {
            val angle = v(ArrayField.Angle)
            if (angle == 0.0 || abs(angle) > 360.0) {
                return ArrayCheck.Invalid(ArrayField.Angle, R.string.array_angle_invalid)
            }
            val (cx, cy) = v(ArrayField.Cx) to v(ArrayField.Cy)
            if (!rotateItems && hypot(cx - bounds.centerX, cy - bounds.centerY) <= SAME_POINT_MM) {
                return ArrayCheck.Invalid(null, R.string.array_overlap)
            }
            ArrayRequest.Polar(cx, cy, n(ArrayField.Count), angle, rotateItems)
        } else {
            val (rows, cols) = n(ArrayField.Rows) to n(ArrayField.Cols)
            if (sets == BigInteger.ONE) return ArrayCheck.Invalid(null, R.string.array_single)
            // 반복하지 않는 축의 간격은 쓰지 않으므로 0이어도 된다.
            for ((field, repeats) in listOf(ArrayField.Dx to (cols > 1), ArrayField.Dy to (rows > 1))) {
                if (repeats && abs(v(field)) <= SAME_POINT_MM) {
                    return ArrayCheck.Invalid(field, R.string.array_step_invalid)
                }
            }
            ArrayRequest.Rectangular(rows, cols, v(ArrayField.Dx), v(ArrayField.Dy))
        }
        return ArrayCheck.Ready(request, total = added.toInt() + selected, added = added.toInt())
    }

    /** 고치지 않은 중심은 반올림하지 않은 경계 중심을 쓴다. */
    private fun number(field: ArrayField, bounds: SelectionBounds): Double? {
        val text = text(field, bounds)
        return when {
            field == ArrayField.Cx && text == bounds.centerX.editable() -> bounds.centerX
            field == ArrayField.Cy && text == bounds.centerY.editable() -> bounds.centerY
            else -> text.toFiniteOrNull()
        }
    }

    /** 화면을 다시 만들 때 남길 값. */
    fun save(): List<String> =
        listOf(polar.toString(), rotateItems.toString()) + edits.flatMap { (field, text) -> listOf(field.name, text) }

    companion object {
        const val MAX_COPIES = 500

        /** 네이티브가 같은 점으로 보는 거리. */
        private const val SAME_POINT_MM = 1e-7
        private val COUNTS = setOf(ArrayField.Rows, ArrayField.Cols, ArrayField.Count)

        /** 읽을 수 없는 항목만 버린다. 다른 버전이 남긴 모르는 이름과 짝이 없는 꼬리도 건너뛴다. */
        fun restore(saved: List<*>): ArrayDraft {
            val default = ArrayDraft()
            if (saved.size < 2) return default
            fun flag(index: Int, fallback: Boolean) = (saved[index] as? String)?.toBooleanStrictOrNull() ?: fallback
            val edits = saved.drop(2).chunked(2).mapNotNull { pair ->
                val field = ArrayField.entries.firstOrNull { it.name == pair[0] }
                val text = pair.getOrNull(1) as? String
                if (field != null && text != null) field to text else null
            }
            return ArrayDraft(flag(0, default.polar), flag(1, default.rotateItems), edits.toMap())
        }
    }
}

/** 초기 세션, 복구, 도면 교체와 설정 변경에 같은 표시 명령을 사용한다. */
internal fun AppSettings.gridAction(): String = CadActions.setGridVisible(showGrid)
