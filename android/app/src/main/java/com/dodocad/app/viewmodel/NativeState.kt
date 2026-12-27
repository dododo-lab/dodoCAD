package com.dodocad.app.viewmodel

import com.dodocad.app.bridge.CadJson
import com.dodocad.app.bridge.HudState
import com.dodocad.app.bridge.LayerState

/**
 * 네이티브가 게시한 HUD와 레이어를 바뀐 것만 해석한다.
 *
 * 둘은 따로 갱신되므로 따로 비교한다. 브리지마다 하나씩 만들어 이전 세션의 문자열과 섞이지 않게 한다.
 */
class NativeStateReader(
    private val parseHud: (String) -> HudState? = CadJson::hud,
    private val parseLayers: (String) -> LayerState? = CadJson::layers,
) {
    private var hudText = ""
    private var layersText = ""

    /** 바뀌지 않았거나 읽을 수 없는 쪽은 `null`이다. */
    data class Change(val hud: HudState?, val layers: LayerState?)

    /** 새로 반영할 것이 없으면 `null`. */
    fun read(hudJson: String, layersJson: String): Change? {
        val hud = if (hudJson == hudText) null else parseHud(hudJson)
        val layers = if (layersJson == layersText) null else parseLayers(layersJson)
        hudText = hudJson
        layersText = layersJson
        return if (hud == null && layers == null) null else Change(hud, layers)
    }
}
