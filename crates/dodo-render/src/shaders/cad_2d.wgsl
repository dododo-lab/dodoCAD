// 화면 공간 선폭의 선분. design_preview/shaders/cad_2d.wgsl에 miter 이음을 더했다.
// 이웃한 선분이 같은 모서리를 공유하므로 반투명 광채도 이음부에서 겹치지 않는다.
struct Camera {
    clip_from_local: mat4x4f,
    size_px: vec2f,
    extra_px: f32,
    pad: f32,
    highlight: vec4f,
}
@group(0) @binding(0) var<uniform> cam: Camera;

struct Segment {
    @location(0) a: vec2f,
    @location(1) b: vec2f,
    @location(2) color: vec4f,
    @location(3) width_px: f32,
    @location(4) selected: u32,
    // 반폭 1px에 대한 양끝의 확장 벡터. 직각 끝이면 단위 법선과 같다.
    @location(5) miter_a: vec2f,
    @location(6) miter_b: vec2f,
}
struct Varying {
    @builtin(position) pos: vec4f,
    @location(0) color: vec4f,
    @location(1) edge: vec2f,
}
@vertex fn vs_main(seg: Segment, @builtin(vertex_index) i: u32) -> Varying {
    let active_flag = seg.selected != 0u;
    let half_w = 0.5 * (seg.width_px + select(0.0, cam.extra_px, active_flag));
    let side = select(-1.0, 1.0, (i & 1u) != 0u) * (half_w + 0.5);
    let p = select(seg.a + seg.miter_a * side, seg.b + seg.miter_b * side, i >= 2u);
    var out: Varying;
    out.pos = cam.clip_from_local * vec4f(p, 0.0, 1.0);
    out.color = select(seg.color, cam.highlight, active_flag);
    out.edge = vec2f(side, half_w);
    return out;
}
@fragment fn fs_main(v: Varying) -> @location(0) vec4f {
    let alpha = clamp(v.edge.y + 0.5 - abs(v.edge.x), 0.0, 1.0);
    return vec4f(v.color.rgb, v.color.a * alpha);
}
