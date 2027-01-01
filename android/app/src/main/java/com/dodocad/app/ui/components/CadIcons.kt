package com.dodocad.app.ui.components

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.unit.dp
import com.dodocad.app.bridge.CadTool
import com.dodocad.app.viewmodel.ToolTab

/** 디자인 시안(`design_preview/app.js`)의 24×24 선 아이콘. */
object CadIcons {
    val Menu = icon("M3 6h18M3 12h18M3 18h18")
    val Undo = icon("M9 5L3 11l6 6M3 11h11q7 0 7 9")
    val Redo = icon("M15 5l6 6-6 6M21 11H10q-7 0-7 9")
    val Snap = icon("M4 4v10a8 8 0 0 0 16 0V4h-5v10a3 3 0 0 1-6 0V4ZM4 8h5m6 0h5")
    val Layers = icon("M2 7l10-5 10 5-10 5ZM2 12l10 5 10-5M2 17l10 5 10-5")
    val Fit = icon("M3 9V3h6m6 0h6v6m0 6v6h-6m-6 0H3v-6M8 8h8v8H8Z")
    val Keypad = icon("M2 5h20v14H2ZM6 9h.1M10 9h.1M14 9h.1M18 9h.1M7 14h10")
    val Visible = icon("M2 12Q12-3 22 12Q12 27 2 12ZM15 12a3 3 0 1 1-6 0 3 3 0 1 1 6 0")
    val Hidden = icon("M2 12Q12-3 22 12Q12 27 2 12ZM4 20L20 4")
    val Locked = icon("M5 10h14v11H5ZM8 10V7a4 4 0 0 1 8 0v3")
    val Unlocked = icon("M5 10h14v11H5ZM8 10V7a4 4 0 0 1 8 0")
    val Add = icon("M12 5v14M5 12h14")
    val Check = icon("M5 12l5 5L19 7")
    val Edit = icon("M3 21l1-6L17 2l5 5L9 20ZM14 5l5 5")
    val Close = icon("M6 6l12 12M6 18L18 6")
    val Pen = icon("M12 21l-4-8 4-10 4 10ZM12 21v-8M8 13h8")
    val Inspector = icon("M3 4h18v16H3ZM14 4v16M17 8h1M17 12h1M17 16h1")
    val Settings = icon("M3 6H8M12 6H21M3 18H12M16 18H21M8 4H12V8H8ZM12 16H16V20H12ZM3 12H5M9 12H21M5 10H9V14H5Z")
    val Open = icon("M2 19V5H9L11 7H20V10M2 19L5 10H22L19 19Z")
    val Pdf = icon("M5 2h10l5 5v15H5ZM15 2v5h5M8 17v-6h2a1.5 1.5 0 0 1 0 3H8M14 11v6M14 11h3M14 14h2")
    val Properties = icon("M5 4H19V20H5ZM9 9H15M9 13H15M9 17H12")
    val Collapse = icon("M9 5l7 7-7 7")

    private val tools: Map<CadTool, ImageVector> = mapOf(
        CadTool.Select to "M5 3l15 10-8 1-4 7Z",
        CadTool.Line to "M6 18L18 6M2 17h5v5H2ZM17 2h5v5h-5Z",
        CadTool.Polyline to "M3 19L8 5l8 12 5-14M6 3h4v4H6ZM14 15h4v4h-4Z",
        CadTool.Circle to "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M12 12l6-6",
        CadTool.Arc to "M3 20Q3 3 21 3M3 16v5h5M16 3h5v5",
        CadTool.Rectangle to "M3 5h18v14H3Z",
        CadTool.Text to "M4 7V4h16v3M12 4v16M8 20h8",
        CadTool.Move to "M2 12h20M12 2v20M9 5l3-3 3 3M5 9l-3 3 3 3M19 9l3 3-3 3M9 19l3 3 3-3",
        CadTool.Copy to "M8 8h13v13H8ZM4 16H3V3h13v1",
        CadTool.Rotate to "M4 9a9 9 0 1 1 1 9M4 3v6h6",
        CadTool.Scale to "M3 13h8v8H3ZM3 9V3h18v18h-6M12 12l6-6M13 6h5v5",
        CadTool.Mirror to "M12 2v3M12 8v3M12 14v3M12 20v2M9 6v12H2ZM15 6v12h7Z",
        CadTool.Offset to "M2 2h20v20H2ZM7 7h10v10H7Z",
        CadTool.Trim to "M3 4l18 16M3 20L21 4M15 3v18",
        CadTool.Extend to "M20 3V21M3 12H9M12 12H17M14 9L17 12L14 15",
        CadTool.Fillet to "M4 21V13Q4 4 13 4H21",
        CadTool.Chamfer to "M4 21V12L12 4H21M4 8V4H8",
        CadTool.Delete to "M3 6h18M6 6l1 15h10l1-15M10 3h4M10 10v7m4-7v7",
        CadTool.Distance to "M3 5v14M21 5v14M3 12h18M7 8l-4 4 4 4M17 8l4 4-4 4",
        CadTool.Angle to "M21 20H3L17 3M13 20q0-6-4-7",
        CadTool.Radius to "M20 16A9 9 0 1 1 18 5M12 12L21 3M15 3h6v6",
        CadTool.Area to "M3 4h18v16H3ZM3 12l8-8M3 20L19 4M11 20l10-10",
        CadTool.Extrude to "M3 7l9-5 9 5v10l-9 5-9-5ZM3 7l9 5 9-5M12 12v10",
        CadTool.Orbit to "M22 12a10 5 0 1 1-20 0 10 5 0 1 1 20 0M12 2a5 10 0 1 1 0 20 5 10 0 1 1 0-20",
    ).mapValues { icon(it.value) } + (CadTool.Fit to Fit) + (CadTool.PdfArea to Pdf)

    private val tabs: Map<ToolTab, ImageVector> = mapOf(
        ToolTab.Draw to Edit,
        ToolTab.Edit to icon("M4 4h16v16H4ZM9 4v16M4 9h16"),
        ToolTab.Measure to icon("M2 16L16 2l6 6L8 22ZM7 11l3 3M11 7l3 3M15 3l3 3"),
        ToolTab.Solid to tools.getValue(CadTool.Extrude),
    )

    fun of(tool: CadTool): ImageVector = tools.getValue(tool)

    fun of(tab: ToolTab): ImageVector = tabs.getValue(tab)

    private fun icon(path: String): ImageVector =
        ImageVector.Builder(defaultWidth = 24.dp, defaultHeight = 24.dp, viewportWidth = 24f, viewportHeight = 24f)
            .addPath(
                pathData = PathParser().parsePathString(path).toNodes(),
                stroke = SolidColor(Color.White),
                strokeLineWidth = 1.65f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            )
            .build()
}
