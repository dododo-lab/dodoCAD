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
}
struct Varying {
    @builtin(position) pos: vec4f,
    @location(0) color: vec4f,
    @location(1) edge: vec2f,
}
@vertex fn vs_main(seg: Segment, @builtin(vertex_index) i: u32) -> Varying {
    let a = cam.clip_from_local * vec4f(seg.a,0.0,1.0);
    let b = cam.clip_from_local * vec4f(seg.b,0.0,1.0);
    let dir = (b.xy / b.w - a.xy / a.w) * cam.size_px;
    let n = vec2f(-dir.y,dir.x) / max(length(dir),0.00001);
    let active_flag = seg.selected != 0u;
    let half_w = 0.5 * (seg.width_px + select(0.0,cam.extra_px,active_flag));
    let side = select(-1.0,1.0,(i & 1u) != 0u) * (half_w+0.5);
    let p = select(a,b,i >= 2u);
    var out: Varying;
    out.pos = p + vec4f(n * side * 2.0 / cam.size_px * p.w,0.0,0.0);
    out.color = select(seg.color,cam.highlight,active_flag);
    out.edge = vec2f(side,half_w);
    return out;
}
@fragment fn fs_main(v: Varying) -> @location(0) vec4f {
    let alpha = clamp(v.edge.y+0.5-abs(v.edge.x),0.0,1.0);
    return vec4f(v.color.rgb,v.color.a*alpha);
}
