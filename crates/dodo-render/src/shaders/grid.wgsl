// 적응형 그리드와 X/Y 축. design_preview/shaders/grid.wgsl을 정교화했다.
// 큰 좌표에서도 정밀도를 잃지 않도록 CPU가 f64로 중심을 칸 단위 100칸 주기로 줄여 넘기고,
// 실제 축의 화면 위치는 별도로 받아 가짜 원점이 반복되지 않게 한다.
struct Grid {
    size_px: vec2f,
    center_cells: vec2f,
    axis_px: vec2f,
    px_per_cell: f32,
    blend: f32,
    axis_half_px: f32,
    show_lines: f32,
    pad: vec2f,
    background: vec4f,
    minor: vec4f,
    major: vec4f,
    x_axis: vec4f,
    y_axis: vec4f,
}
@group(0) @binding(0) var<uniform> g: Grid;

@vertex fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4f(uv * 2.0 - 1.0, 0.0, 1.0);
}

fn coverage(cells: vec2f, period: f32) -> f32 {
    let d = abs(fract(cells / period + 0.5) - 0.5) * period * g.px_per_cell;
    return 1.0 - smoothstep(0.0, 1.1, min(d.x, d.y));
}
fn level(cells: vec2f, period: f32) -> vec4f {
    let fine = mix(g.background, g.minor, coverage(cells, period));
    return mix(fine, g.major, coverage(cells, period * 10.0));
}

@fragment fn fs_main(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let cells = g.center_cells + (pos.xy - g.size_px * 0.5) * vec2f(1.0, -1.0) / g.px_per_cell;
    let lines = mix(level(cells, 1.0), level(cells, 10.0), g.blend);
    let base = mix(g.background, lines, g.show_lines);
    let axes = vec2f(1.0) - smoothstep(
        vec2f(g.axis_half_px - 0.5),
        vec2f(g.axis_half_px + 0.5),
        abs(pos.xy - g.axis_px),
    );
    return mix(mix(base, g.x_axis, axes.y * g.x_axis.a), g.y_axis, axes.x * g.y_axis.a);
}
