// 좌하단이 아닌 뷰포트 중심 기준 월드 좌표. 색은 선형 RGB.
struct Grid {
    center: vec2f,
    size_px: vec2f,
    px_per_mm: f32,
    target_px: f32,
    axis_half_px: f32,
    pad: f32,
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

fn coverage(p: vec2f, step_mm: f32) -> f32 {
    let d = abs(fract(p / step_mm + 0.5) - 0.5) * step_mm * g.px_per_mm;
    return 1.0 - smoothstep(0.0, 1.1, min(d.x, d.y));
}
fn level(p: vec2f, step_mm: f32) -> vec4f {
    let fine = mix(g.background, g.minor, coverage(p, step_mm));
    return mix(fine, g.major, coverage(p, step_mm * 10.0));
}

@fragment fn fs_main(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let p = g.center + (pos.xy - g.size_px * 0.5) * vec2f(1.0,-1.0) / g.px_per_mm;
    let e = log2(g.target_px / g.px_per_mm) / log2(10.0);
    let step_mm = pow(10.0, floor(e));
    let base = mix(level(p,step_mm), level(p,step_mm*10.0), smoothstep(0.0,1.0,fract(e)));
    let axes = vec2f(1.0) - smoothstep(vec2f(g.axis_half_px-0.5),vec2f(g.axis_half_px+0.5),abs(p)*g.px_per_mm);
    return mix(mix(base,g.x_axis,axes.y),g.y_axis,axes.x);
}
