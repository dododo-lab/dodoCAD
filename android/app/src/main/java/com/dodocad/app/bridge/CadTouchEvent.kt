package com.dodocad.app.bridge

data class CadPointer(val id: Int, val tool: String, val xPx: Float, val yPx: Float, val pressure: Float)

/** 계약 v1의 터치 이벤트. 매 프레임 만들어지므로 JSON 객체를 거치지 않고 바로 문자열로 쓴다. */
data class CadTouchEvent(
    val action: String,
    val changedId: Int,
    val timeNs: Long,
    val pointers: List<CadPointer>,
    /** `scroll`의 세로 축 원값. 양수면 확대한다. */
    val scrollY: Float = 0f,
    /** `MotionEvent.getButtonState()` 전체. */
    val buttonState: Int = 0,
) {
    /** 두 손가락이나 탐색 버튼으로 화면만 옮기는 입력인지. 네이티브의 판정과 같다. */
    val navigates: Boolean
        get() = pointers.count { it.tool != "stylus" && it.tool != "eraser" } >= 2 ||
            (buttonState and NAVIGATION_BUTTONS != 0 && pointers.any { it.tool != "finger" && it.tool != "unknown" })

    fun toJson(): String = buildString(96 + pointers.size * 80) {
        append("{\"version\":1,\"action\":\"").append(action)
        append("\",\"changedId\":").append(changedId)
        append(",\"timeNs\":").append(timeNs)
        append(",\"pointers\":[")
        pointers.forEachIndexed { i, p ->
            if (i > 0) append(',')
            append("{\"id\":").append(p.id)
            append(",\"tool\":\"").append(p.tool)
            append("\",\"xPx\":").append(finite(p.xPx))
            append(",\"yPx\":").append(finite(p.yPx))
            append(",\"pressure\":").append(finite(p.pressure))
            append('}')
        }
        append(']')
        // 확장 필드는 기본값이면 생략해 v1 형식을 그대로 유지한다.
        if (action == SCROLL) append(",\"scrollY\":").append(finite(scrollY))
        if (buttonState != 0) append(",\"buttonState\":").append(buttonState.toUInt())
        append('}')
    }

    private fun finite(value: Float): Float = if (value.isFinite()) value else 0f

    companion object {
        const val SCROLL = "scroll"

        /** SECONDARY | TERTIARY | STYLUS_PRIMARY | STYLUS_SECONDARY. */
        private const val NAVIGATION_BUTTONS = 0x02 or 0x04 or 0x20 or 0x40
    }
}
