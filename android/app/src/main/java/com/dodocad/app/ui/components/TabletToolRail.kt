package com.dodocad.app.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.dodocad.app.R
import com.dodocad.app.bridge.CadTool
import com.dodocad.app.ui.theme.KeyShape
import com.dodocad.app.viewmodel.CadUiState
import com.dodocad.app.viewmodel.ToolTab

/** 넓은 태블릿의 세로 도구 레일. 탭은 고정하고 활성 탭의 명령만 따로 스크롤한다. */
@Composable
fun TabletToolRail(
    state: CadUiState,
    onTab: (ToolTab) -> Unit,
    onTool: (CadTool) -> Unit,
    modifier: Modifier = Modifier,
) {
    val tabsLabel = stringResource(R.string.rail_tabs)
    val toolsLabel = stringResource(R.string.rail_tools, stringResource(state.tab.label))
    Column(modifier.width(80.dp).fillMaxHeight(), horizontalAlignment = Alignment.CenterHorizontally) {
        Column(Modifier.selectableGroup().semantics { contentDescription = tabsLabel }.padding(4.dp)) {
            for (tab in ToolTab.entries) {
                RailButton(CadIcons.of(tab), stringResource(tab.label), tab == state.tab, Role.Tab) { onTab(tab) }
            }
        }
        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
        // 탭마다 스크롤 위치를 따로 시작한다.
        key(state.tab) {
            Column(
                modifier = Modifier
                    .weight(1f)
                    .semantics { contentDescription = toolsLabel }
                    .verticalScroll(rememberScrollState())
                    .padding(4.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                for (tool in state.tab.tools) {
                    RailButton(CadIcons.of(tool), stringResource(tool.label), tool == state.hud.tool, Role.Button) {
                        onTool(tool)
                    }
                }
            }
        }
    }
}

@Composable
private fun RailButton(icon: ImageVector, label: String, selected: Boolean, role: Role, onClick: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val color = if (selected) colors.primary else colors.onSurfaceVariant
    val requester = remember { BringIntoViewRequester() }
    LaunchedEffect(selected) {
        if (selected) requester.bringIntoView()
    }
    Box(
        modifier = Modifier
            .bringIntoViewRequester(requester)
            .fillMaxWidth()
            .heightIn(min = 52.dp)
            .clip(KeyShape)
            .background(if (selected) colors.primaryContainer else Color.Transparent)
            .selectable(selected = selected, role = role, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        if (selected) {
            Box(Modifier.align(Alignment.CenterStart).size(3.dp, 28.dp).clip(CircleShape).background(colors.primary))
        }
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            Icon(icon, contentDescription = null, modifier = Modifier.size(22.dp), tint = color)
            Text(
                label,
                color = color,
                style = MaterialTheme.typography.labelMedium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}
