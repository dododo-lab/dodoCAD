package com.dodocad.app.bridge

import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/** Rust가 받는 도구 이름과 일치하는 식별자. */
enum class CadTool(val id: String) {
    Select("select"),
    Line("line"),
    Polyline("polyline"),
    Circle("circle"),
    Arc("arc"),
    Rectangle("rectangle"),
    Text("text"),
    Move("move"),
    Copy("copy"),
    Rotate("rotate"),
    Scale("scale"),
    Mirror("mirror"),
    Offset("offset"),
    Trim("trim"),
    Extend("extend"),
    Fillet("fillet"),
    Chamfer("chamfer"),
    Delete("delete"),
    Distance("distance"),
    Angle("angle"),
    Radius("radius"),
    Area("area"),
    Extrude("extrude"),
    Orbit("orbit"),
    Fit("fit"),

    /** PDF 영역 지정. 파일 메뉴에서만 들어가며 도구 막대에는 없다. */
    PdfArea("pdfArea"),
    ;

    companion object {
        fun of(id: String): CadTool = entries.firstOrNull { it.id == id } ?: Select
    }
}

/** 디자인 시스템의 표 순서와 색. */
enum class SnapKind(val id: String, val color: Long) {
    Endpoint("endpoint", 0xFF63ED99),
    Midpoint("midpoint", 0xFF48DDFF),
    Center("center", 0xFFFFAB58),
    Quadrant("quadrant", 0xFFC19AFF),
    Intersection("intersection", 0xFFFFE16B),
    Perpendicular("perpendicular", 0xFFFF91CE),
    Grid("grid", 0xFF99BAFF),
    Ortho("ortho", 0xFFF5F8FF),
    Polar("polar", 0xFFF1B971),
    ;

    companion object {
        fun of(id: String): SnapKind? = entries.firstOrNull { it.id == id }
    }
}

enum class DimensionField(val id: String) {
    Length("length"),
    Angle("angle"),
    Absolute("absolute"),
    Relative("relative"),
    Height("height"),
    Scale("scale"),
}

enum class LayerProperty(val id: String) {
    Visible("visible"),
    Locked("locked"),

    /** 계약의 `visible|locked`에 더한 확장. 켜기만 지원한다. */
    Active("active"),
}

/** 레이어의 선종. [id]는 네이티브와 같다. */
enum class LayerLineType(val id: String) {
    Continuous("continuous"),
    Center("center"),
    Hidden("hidden"),
    ;

    companion object {
        fun of(id: Any?): LayerLineType? = entries.firstOrNull { it.id == id }
    }
}

/** 3D 표준 시점. */
enum class ViewPreset(val id: String) { Iso("iso"), Top("top"), Front("front"), Right("right") }

data class CadCursor(val x: Double, val y: Double, val xPx: Float, val yPx: Float)

/** 현재 벡터의 치수 배지. */
data class CadBadge(val xPx: Float, val yPx: Float, val length: Double, val angle: Double)

data class CadLoupe(val xPx: Float, val yPx: Float, val radiusPx: Float)

/** 문자를 놓을 자리(월드 mm). 있으면 문자 입력창을 연다. */
data class CadTextPrompt(val x: Double, val y: Double, val defaultHeightMm: Double)

/** 확정한 PDF 영역(월드 mm). */
data class PdfRegion(
    val minX: Double,
    val minY: Double,
    val maxX: Double,
    val maxY: Double,
    val widthMm: Double,
    val heightMm: Double,
)

/** 끄는 중인 PDF 영역의 크기. 확정 전이므로 저장에 쓰지 않는다. */
data class PdfDraftSize(val widthMm: Double, val heightMm: Double)

/** 선택 전체를 감싸는 월드 축 기준 경계(mm). */
data class SelectionBounds(
    val minX: Double,
    val minY: Double,
    val maxX: Double,
    val maxY: Double,
    val widthMm: Double,
    val heightMm: Double,
) {
    val centerX: Double get() = (minX + maxX) / 2
    val centerY: Double get() = (minY + maxY) / 2
}

enum class EntityKind(val id: String) {
    Line("line"),
    Circle("circle"),
    Rectangle("rectangle"),
    Arc("arc"),
    Polyline("polyline"),
    Text("text"),
    Dimension("dimension"),
    ;

    companion object {
        fun of(id: String): EntityKind? = entries.firstOrNull { it.id == id }
    }
}

/** 하나만 고른 객체의 종류별 치수. 반올림하지 않은 값이다. */
sealed interface EntityDetails {
    val id: Long
    val kind: EntityKind

    data class Line(override val id: Long, val lengthMm: Double, val angleDeg: Double) : EntityDetails {
        override val kind get() = EntityKind.Line
    }

    data class Circle(
        override val id: Long,
        val radiusMm: Double,
        val circumferenceMm: Double,
        val areaMm2: Double,
    ) : EntityDetails {
        override val kind get() = EntityKind.Circle
    }

    data class Rectangle(
        override val id: Long,
        val widthMm: Double,
        val heightMm: Double,
        val rotationDeg: Double,
        val areaMm2: Double,
    ) : EntityDetails {
        override val kind get() = EntityKind.Rectangle
    }

    /** @property startDeg v0.9까지의 응답이면 `null`이며 치수를 고칠 수 없다. */
    data class Arc(
        override val id: Long,
        val radiusMm: Double,
        val sweepDeg: Double,
        val arcLengthMm: Double,
        val startDeg: Double? = null,
    ) : EntityDetails {
        override val kind get() = EntityKind.Arc
    }

    /**
     * @property areaMm2 열려 있으면 `null`.
     * @property canClose 닫을 수 있는지. 두 정점에 호가 있는지는 네이티브만 안다.
     */
    data class Polyline(
        override val id: Long,
        val vertexCount: Int,
        val closed: Boolean,
        val lengthMm: Double,
        val areaMm2: Double?,
        val canClose: Boolean = vertexCount >= 3,
    ) : EntityDetails {
        override val kind get() = EntityKind.Polyline
    }

    data class Text(
        override val id: Long,
        val content: String,
        val heightMm: Double,
        val rotationDeg: Double,
    ) : EntityDetails {
        override val kind get() = EntityKind.Text
    }

    /** @property dimensionKind `linear`, `radius`, `angular`, `leader` 중 하나. */
    data class Dimension(
        override val id: Long,
        val dimensionKind: String,
        val displayValue: String,
    ) : EntityDetails {
        override val kind get() = EntityKind.Dimension
    }
}

/**
 * 속성 인스펙터가 보여 줄 선택 요약.
 *
 * @property layerId 공통 레이어. 서로 다르면 `null`.
 * @property construction 공통 보조선 여부. 서로 다르면 `null`이며 거짓과 구분한다.
 * @property entity 하나만 골랐을 때의 치수.
 * @property canJoin 끝점이 맞닿아 폴리선으로 이을 수 있는 객체가 있는지.
 * @property canExplode 선과 호로 나눌 수 있는 객체가 있는지.
 */
data class SelectionSummary(
    val count: Int,
    val counts: Map<EntityKind, Int>,
    val bounds: SelectionBounds,
    val layerId: Long?,
    val construction: Boolean?,
    val entity: EntityDetails?,
    val canJoin: Boolean = false,
    val canExplode: Boolean = false,
    val joinBase: JoinBase? = null,
    val joinCount: Int? = null,
    val explodeCount: Int? = null,
)

data class JoinBase(val layerName: String, val construction: Boolean)

/** 현재 3D 모델의 월드 축 기준 치수와 체적. */
data class SolidSummary(
    val widthMm: Double,
    val depthMm: Double,
    val heightMm: Double,
    val volumeMm3: Double,
    val triangleCount: Int,
)

data class CadHaptic(val id: Long, val kind: String)

data class CadError(val code: String, val message: String, val field: String?, val id: Long = 0)

data class HudState(
    val revision: Long = 0,
    val solid: Boolean = false,
    val tool: CadTool = CadTool.Select,
    val cursor: CadCursor? = null,
    val snap: SnapKind? = null,
    val enabledSnaps: Set<SnapKind> = emptySet(),
    val selection: List<Long> = emptyList(),
    val dimensionValue: String? = null,
    val heightMm: Double = 18.0,
    val gridStepMm: Double = DEFAULT_GRID_STEP_MM,
    val textPrompt: CadTextPrompt? = null,
    val canUndo: Boolean = false,
    val canRedo: Boolean = false,
    val haptic: CadHaptic? = null,
    val lastError: CadError? = null,
    val docRevision: String = "",
    val pending: Boolean = false,
    val badge: CadBadge? = null,
    val measure: String? = null,
    val loupe: CadLoupe? = null,
    val warnings: List<String> = emptyList(),
    val pdfRegion: PdfRegion? = null,
    val pdfDraftSize: PdfDraftSize? = null,
    /** 2D 카메라의 배율(화면 px/mm). 모르면 0이다. */
    val zoomPxPerMm: Double = 0.0,
    /** 숨긴 것까지 포함한 문서 전체의 객체 수. [selection]의 크기와 다르다. */
    val entityCount: Int = 0,
    /** 선택이 없거나 v0.7까지의 응답이면 `null`. */
    val selectionSummary: SelectionSummary? = null,
    /** 2D와 3D가 함께 쓰는 격자 표시. 간격이나 그리드 스냅과는 독립이다. */
    val showGrid: Boolean = true,
    val viewPreset: ViewPreset? = null,
    /** 유효한 3D 모델이 없거나 v0.9까지의 응답이면 `null`. */
    val solidSummary: SolidSummary? = null,
) {
    /** PDF 영역을 지정하는 중이라 편집을 잠그는 상태. */
    val capturingPdf: Boolean get() = tool == CadTool.PdfArea

    /** 기준점을 정해 배율 값을 받을 수 있는 상태. */
    val awaitingScale: Boolean get() = tool == CadTool.Scale && pending

    companion object {
        const val DEFAULT_GRID_STEP_MM = 10.0
    }
}

/**
 * @property entityCount 소속 객체 수. 모르면 `null`.
 * @property editable 네 속성을 모두 받았는지. 모르는 속성을 기본값으로 덮어쓰지 않도록 거짓이면 편집을 막는다.
 */
data class LayerInfo(
    val id: Long,
    val name: String,
    val color: Long,
    val visible: Boolean,
    val locked: Boolean,
    val lineType: LayerLineType = LayerLineType.Continuous,
    val extrudable: Boolean = true,
    val entityCount: Int? = null,
    val editable: Boolean = false,
)

data class LayerState(val activeId: Long? = null, val layers: List<LayerInfo> = emptyList()) {
    /** 레이어를 지울 때 형상이 옮겨 갈 곳. 네이티브와 같은 규칙이며 마지막 레이어면 `null`. */
    fun deletionTarget(id: Long): LayerInfo? {
        val rest = layers.filter { it.id != id }
        return rest.firstOrNull { it.id == activeId } ?: rest.firstOrNull { it.id == DEFAULT_LAYER } ?: rest.firstOrNull()
    }

    private companion object {
        const val DEFAULT_LAYER = 1L
    }
}

/** 모든 문자열 응답의 공통 봉투. */
data class CadResponse(
    val ok: Boolean,
    val revision: Long,
    val data: JSONObject?,
    val warnings: List<String>,
    val error: CadError?,
)

object CadJson {
    private const val VERSION = 1

    private fun JSONObject.objectOrNull(key: String): JSONObject? = if (isNull(key)) null else getJSONObject(key)

    private fun JSONObject.stringOrNull(key: String): String? = if (isNull(key)) null else getString(key)

    /** 확장 키의 유한한 수. 누락·`null`·다른 형식이면 `null`이라 나머지 응답을 버리지 않는다. */
    private fun JSONObject.finiteOrNull(key: String): Double? =
        (opt(key) as? Number)?.toDouble()?.takeIf(Double::isFinite)

    /** 확장 키의 개수. 음수·소수·범위를 벗어난 값은 `null`이다. */
    private fun JSONObject.countOrNull(key: String): Int? =
        finiteOrNull(key)?.takeIf { it in 0.0..Int.MAX_VALUE.toDouble() && it % 1.0 == 0.0 }?.toInt()

    private fun JSONObject.flag(key: String, fallback: Boolean): Boolean = opt(key) as? Boolean ?: fallback

    private fun JSONObject.px(key: String): Float = getDouble(key).toFloat()

    private fun <T> JSONArray.map(read: JSONArray.(Int) -> T): List<T> = List(length()) { read(it) }

    private fun error(json: JSONObject) = CadError(
        code = json.getString("code"),
        message = json.getString("message"),
        field = json.stringOrNull("field"),
        id = json.optLong("id"),
    )

    /** 확장 필드라 형식이 어긋나면 요약만 버리고 HUD의 나머지는 살린다. */
    private fun selectionSummary(data: JSONObject): SelectionSummary? = try {
        data.objectOrNull("selectionSummary")?.run {
            val counts = getJSONObject("counts")
            val selected = getInt("count")
            SelectionSummary(
                count = selected,
                counts = EntityKind.entries.filter { counts.has(it.id) }.associateWith { counts.getInt(it.id) },
                bounds = getJSONObject("bounds").run {
                    SelectionBounds(
                        getDouble("minX"), getDouble("minY"), getDouble("maxX"), getDouble("maxY"),
                        getDouble("widthMm"), getDouble("heightMm"),
                    )
                },
                layerId = if (isNull("layerId")) null else getLong("layerId"),
                construction = if (isNull("construction")) null else getBoolean("construction"),
                entity = objectOrNull("entity")?.let(::entityDetails),
                canJoin = flag("canJoin", false),
                canExplode = flag("canExplode", false),
                joinCount = countOrNull("joinCount")?.takeIf { it in 2..selected },
                explodeCount = countOrNull("explodeCount")?.takeIf { it in 1..selected },
                joinBase = (opt("joinBase") as? JSONObject)?.let {
                    val name = it.opt("layerName") as? String
                    val construction = it.opt("construction") as? Boolean
                    if (!name.isNullOrBlank() && construction != null) JoinBase(name, construction) else null
                },
            )
        }
    } catch (_: JSONException) {
        null
    }

    private fun solidSummary(data: JSONObject): SolidSummary? = (data.opt("solidSummary") as? JSONObject)?.run {
        SolidSummary(
            widthMm = finiteOrNull("widthMm") ?: return null,
            depthMm = finiteOrNull("depthMm") ?: return null,
            heightMm = finiteOrNull("heightMm") ?: return null,
            volumeMm3 = finiteOrNull("volumeMm3") ?: return null,
            triangleCount = countOrNull("triangleCount") ?: return null,
        )
    }

    private fun entityDetails(json: JSONObject): EntityDetails? = json.run {
        val id = getLong("id")
        when (EntityKind.of(getString("kind"))) {
            EntityKind.Line -> EntityDetails.Line(id, getDouble("lengthMm"), getDouble("angleDeg"))
            EntityKind.Circle ->
                EntityDetails.Circle(id, getDouble("radiusMm"), getDouble("circumferenceMm"), getDouble("areaMm2"))

            EntityKind.Rectangle -> EntityDetails.Rectangle(
                id, getDouble("widthMm"), getDouble("heightMm"), getDouble("rotationDeg"), getDouble("areaMm2"),
            )

            EntityKind.Arc -> EntityDetails.Arc(
                id, getDouble("radiusMm"), getDouble("sweepDeg"), getDouble("arcLengthMm"), finiteOrNull("startDeg"),
            )

            EntityKind.Polyline -> {
                val vertices = getInt("vertexCount")
                EntityDetails.Polyline(
                    id, vertices, getBoolean("closed"), getDouble("lengthMm"),
                    if (isNull("areaMm2")) null else getDouble("areaMm2"),
                    flag("canClose", vertices >= 3),
                )
            }

            EntityKind.Text ->
                EntityDetails.Text(id, getString("content"), getDouble("heightMm"), getDouble("rotationDeg"))

            EntityKind.Dimension -> EntityDetails.Dimension(id, getString("dimensionKind"), getString("displayValue"))
            null -> null
        }
    }

    /** 형식이 잘못됐거나 버전이 다른 응답은 예외 대신 실패 응답으로 바꾼다. */
    fun response(text: String): CadResponse = try {
        val json = JSONObject(text)
        val version = json.getInt("version")
        if (version != VERSION) throw JSONException("지원하지 않는 응답 버전: $version")
        CadResponse(
            ok = json.getBoolean("ok"),
            revision = json.getLong("revision"),
            data = json.objectOrNull("data"),
            warnings = json.getJSONArray("warnings").map(JSONArray::getString),
            error = json.objectOrNull("error")?.let(::error),
        )
    } catch (e: JSONException) {
        CadResponse(false, 0, null, emptyList(), CadError("INTERNAL", e.message.orEmpty(), null))
    }

    fun hud(text: String): HudState? {
        val response = response(text)
        val data = response.data?.takeIf { response.ok } ?: return null
        return try {
            HudState(
                revision = response.revision,
                solid = data.getString("mode") == "3d",
                tool = CadTool.of(data.getString("tool")),
                cursor = data.objectOrNull("cursor")?.run {
                    CadCursor(getDouble("x"), getDouble("y"), px("xPx"), px("yPx"))
                },
                snap = data.objectOrNull("snap")?.let { SnapKind.of(it.getString("kind")) },
                enabledSnaps = data.getJSONArray("enabledSnaps").map(JSONArray::getString)
                    .mapNotNull(SnapKind::of).toSet(),
                selection = data.getJSONArray("selection").map(JSONArray::getLong),
                dimensionValue = data.objectOrNull("dimension")?.getString("value"),
                heightMm = data.getDouble("heightMm"),
                // v1.0 응답에는 아래 확장 키가 없다.
                gridStepMm = data.optDouble("gridStepMm", HudState.DEFAULT_GRID_STEP_MM),
                textPrompt = data.objectOrNull("textPrompt")?.run {
                    CadTextPrompt(getDouble("x"), getDouble("y"), getDouble("defaultHeightMm"))
                },
                canUndo = data.getBoolean("canUndo"),
                canRedo = data.getBoolean("canRedo"),
                haptic = data.objectOrNull("haptic")?.run { CadHaptic(getLong("id"), getString("kind")) },
                lastError = data.objectOrNull("lastError")?.let(::error),
                docRevision = data.optString("docRevision"),
                pending = data.optBoolean("pending"),
                badge = data.objectOrNull("badge")?.run {
                    CadBadge(px("xPx"), px("yPx"), getDouble("length"), getDouble("angle"))
                },
                measure = data.objectOrNull("measure")?.getString("text"),
                loupe = data.objectOrNull("loupe")?.run { CadLoupe(px("xPx"), px("yPx"), px("radiusPx")) },
                warnings = response.warnings,
                // v1.3까지의 응답에는 아래 확장 키가 없다.
                pdfRegion = data.objectOrNull("pdfRegion")?.run {
                    PdfRegion(
                        getDouble("minX"), getDouble("minY"), getDouble("maxX"), getDouble("maxY"),
                        getDouble("widthMm"), getDouble("heightMm"),
                    )
                },
                pdfDraftSize = data.objectOrNull("pdfDraftSize")?.run {
                    PdfDraftSize(getDouble("widthMm"), getDouble("heightMm"))
                },
                // v0.6까지의 응답에는 아래 확장 키가 없다.
                zoomPxPerMm = data.finiteOrNull("zoomPxPerMm")?.takeIf { it > 0.0 } ?: 0.0,
                entityCount = data.countOrNull("entityCount") ?: 0,
                selectionSummary = selectionSummary(data),
                // v0.9까지의 응답에는 아래 확장 키가 없다.
                viewPreset = ViewPreset.entries.firstOrNull { it.id == data.opt("viewPreset") },
                showGrid = data.flag("showGrid", true),
                solidSummary = solidSummary(data),
            )
        } catch (_: JSONException) {
            null
        }
    }

    fun layers(text: String): LayerState? {
        val response = response(text)
        val data = response.data?.takeIf { response.ok } ?: return null
        return try {
            LayerState(
                activeId = if (data.isNull("activeId")) null else data.getLong("activeId"),
                layers = data.getJSONArray("layers").map(JSONArray::getJSONObject).map {
                    val lineType = LayerLineType.of(it.opt("lineType"))
                    val extrudable = it.opt("extrudable") as? Boolean
                    LayerInfo(
                        id = it.getLong("id"),
                        name = it.getString("name"),
                        color = 0xFF000000 or it.getString("color").removePrefix("#").toLong(16),
                        visible = it.getBoolean("visible"),
                        locked = it.getBoolean("locked"),
                        lineType = lineType ?: LayerLineType.Continuous,
                        extrudable = extrudable ?: true,
                        entityCount = it.countOrNull("entityCount"),
                        editable = lineType != null && extrudable != null,
                    )
                },
            )
        } catch (_: JSONException) {
            null
        } catch (_: NumberFormatException) {
            null
        }
    }
}
