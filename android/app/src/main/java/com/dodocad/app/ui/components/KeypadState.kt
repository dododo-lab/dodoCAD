package com.dodocad.app.ui.components

import com.dodocad.app.bridge.DimensionField
import com.dodocad.app.bridge.HudState

/**
 * 치수 키패드의 입력 상태. 화면과 분리해 단위 테스트한다.
 *
 * 필드를 옮겨도 아직 확정하지 않은 값은 남는다. 새로 연 필드의 첫 입력은 기존 값을 대체한다.
 */
data class KeypadState(
    val fields: List<DimensionField>,
    val values: Map<DimensionField, String>,
    val current: DimensionField = fields.first(),
    val edited: Set<DimensionField> = emptySet(),
    private val fresh: Boolean = true,
) {
    val text: String get() = values[current].orEmpty()

    fun select(next: DimensionField): KeypadState = copy(current = next, fresh = true)

    fun next(): KeypadState = select(fields[(fields.indexOf(current) + 1) % fields.size])

    fun type(key: Char): KeypadState {
        val base = if (fresh) prefix else text
        if (base.length >= MAX_LENGTH) return this
        return put(base + key)
    }

    fun backspace(): KeypadState = put(text.dropLast(1).ifEmpty { prefix })

    /** 화면 키와 하드웨어 키가 함께 쓰는 입력. [ENTER]는 값을 바꾸지 않는다. */
    fun press(key: Char): KeypadState = when (key) {
        BACKSPACE -> backspace()
        NEXT_FIELD -> next()
        ENTER -> this
        else -> type(key)
    }

    /**
     * 도면의 값이 [latest]로 바뀐 뒤 이어서 보일 상태. 고친 초안은 유지하고, 고치기 전이면 새 값을 따른다.
     * 입력 항목이 달라졌으면 새로 시작한다.
     */
    fun resume(latest: KeypadState): KeypadState = when {
        fields != latest.fields -> latest
        edited.isEmpty() -> latest.select(current)
        else -> this
    }

    /**
     * 확정할 값을 제출 순서대로 돌려준다. 완성되지 않은 값이면 `null`.
     *
     * 좌표는 벡터 입력을 대체하므로 단독으로, 길이와 각도는 방향을 먼저 고정하도록 각도부터 보낸다.
     *
     * @param anyLength 값의 범위를 도구마다 다르게 안내하는 모깎기와 모따기면 참. 0이나 음수를 거절하는 이유는 네이티브가 알린다.
     */
    fun submission(anyLength: Boolean = false): List<Pair<DimensionField, String>>? {
        val selected = when (current) {
            DimensionField.Length, DimensionField.Angle ->
                listOf(DimensionField.Angle, DimensionField.Length).filter { it in fields && (it == current || it in edited) }

            else -> listOf(current)
        }
        return selected.map { it to values[it].orEmpty() }.takeIf { list ->
            // 부호를 가리지 않는 길이는 각도와 같은 규칙으로 읽는다.
            list.all { (f, v) -> isComplete(if (anyLength && f == DimensionField.Length) DimensionField.Angle else f, v) }
        }
    }

    private val prefix: String get() = if (current == DimensionField.Relative) "@" else ""

    private fun put(value: String) = copy(values = values + (current to value), edited = edited + current, fresh = false)

    companion object {
        const val BACKSPACE = '⌫'
        const val NEXT_FIELD = '⇥'
        const val ENTER = '↵'
        private const val MAX_LENGTH = 24

        /** 아직 끌지 않았을 때 배율 키패드에 보여 줄 값. */
        private const val DEFAULT_SCALE = "1.5"

        /** 지금 도면이 받을 수 있는 입력과 현재 값. */
        fun of(hud: HudState): KeypadState = when {
            hud.solid -> height(hud.heightMm.mm())
            hud.awaitingScale -> scale(hud.dimensionValue ?: DEFAULT_SCALE)
            else -> vector(
                length = hud.badge?.length?.mm() ?: hud.dimensionValue.orEmpty(),
                angle = hud.badge?.angle?.mm().orEmpty(),
            )
        }

        private val vectorFields =
            listOf(DimensionField.Length, DimensionField.Angle, DimensionField.Absolute, DimensionField.Relative)

        fun vector(length: String, angle: String) = KeypadState(
            fields = vectorFields,
            values = mapOf(
                DimensionField.Length to length,
                DimensionField.Angle to angle,
                DimensionField.Absolute to "",
                DimensionField.Relative to "@",
            ),
        )

        fun height(value: String) =
            KeypadState(listOf(DimensionField.Height), mapOf(DimensionField.Height to value))

        fun scale(value: String) =
            KeypadState(listOf(DimensionField.Scale), mapOf(DimensionField.Scale to value))

        fun isComplete(field: DimensionField, value: String): Boolean {
            fun number(text: String) = text.toDoubleOrNull()?.takeIf { it.isFinite() }
            return when (field) {
                DimensionField.Length, DimensionField.Height, DimensionField.Scale -> number(value)?.let { it > 0 } ?: false
                DimensionField.Angle -> number(value) != null
                DimensionField.Absolute, DimensionField.Relative ->
                    value.removePrefix("@").split(',').let { p -> p.size == 2 && p.all { number(it) != null } }
            }
        }
    }
}
