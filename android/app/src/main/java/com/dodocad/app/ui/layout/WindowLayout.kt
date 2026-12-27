package com.dodocad.app.ui.layout

import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**
 * 앱 창 크기로 고르는 배치 유형. 기기 종류나 방향은 보지 않는다.
 *
 * @property topBar 상단 막대 높이.
 * @property panelWidth 옆에 여는 패널의 너비. 하단 시트를 쓰는 유형은 `null`.
 */
enum class WindowLayout(val topBar: Dp, val panelWidth: Dp?) {
    /** 낮은 가로 화면. 라벨을 아이콘 옆에 둔다. */
    CompactLandscape(48.dp, 280.dp),
    Phone(56.dp, null),

    /** 하단 도구 막대와 오버레이 인스펙터. */
    MediumTablet(56.dp, 300.dp),

    /** 도구 레일, 도면, 인스펙터 도크의 3열. */
    ExpandedTablet(56.dp, 320.dp),
    ;

    val isTablet: Boolean get() = this == MediumTablet || this == ExpandedTablet

    companion object {
        /** 인셋과 도크를 빼기 전의 창 크기로 판별한다. 위에서부터 처음 맞는 유형을 쓴다. */
        fun of(width: Dp, height: Dp): WindowLayout = when {
            height < 480.dp -> CompactLandscape
            width < 600.dp -> Phone
            width >= 840.dp && height >= 520.dp -> ExpandedTablet
            else -> MediumTablet
        }
    }
}
