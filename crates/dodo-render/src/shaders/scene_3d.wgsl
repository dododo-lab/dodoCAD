// 3D 바닥 그리드와 윤곽 엣지. 좌표는 모델 중심을 원점으로 한 mm다.
struct Overlay {
    view_proj: mat4x4f,
    inv_view_proj: mat4x4f,
    eye: vec4f,
    // xy: 그리드 위상, zw: 로컬 좌표에서 월드 원점의 위치
    grid_origin: vec4f,
    // x: 그리드 간격, y: 페이드 반경, z: 바닥 z, w: 엣지 바이어스
    params: vec4f,
    // xy: 뷰포트, z: 엣지 폭, w: 축 반폭
    screen: vec4f,
    minor: vec4f,
    major: vec4f,
    x_axis: vec4f,
    y_axis: vec4f,
    edge: vec4f,
}
@group(0) @binding(0) var<uniform> u: Overlay;

struct FloorOut {
    @builtin(position) pos: vec4f,
    @location(0) ndc: vec2f,
}
@vertex fn vs_floor(@builtin(vertex_index) i: u32) -> FloorOut {
    let ndc = vec2f(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    return FloorOut(vec4f(ndc, 0.0, 1.0), ndc);
}
struct FloorPixel {
    @location(0) color: vec4f,
    @builtin(frag_depth) depth: f32,
}
fn line(d: vec2f, w: vec2f, half_px: f32) -> vec2f {
    return vec2f(1.0) - smoothstep(vec2f(half_px - 0.5), vec2f(half_px + 0.5), d / w);
}
fn grid(p: vec2f, step_mm: f32, w: vec2f) -> f32 {
    let d = abs(fract(p / step_mm + 0.5) - 0.5) * step_mm;
    // 원거리에서 한 칸이 몇 픽셀 아래로 줄면 무아레 대신 사라지게 한다.
    let fade = clamp(vec2f(step_mm) / w / 4.0 - vec2f(0.5), vec2f(0.0), vec2f(1.0));
    let c = line(d, w, 0.5) * fade;
    return max(c.x, c.y);
}
@fragment fn fs_floor(v: FloorOut) -> FloorPixel {
    let near4 = u.inv_view_proj * vec4f(v.ndc, 0.0, 1.0);
    let far4 = u.inv_view_proj * vec4f(v.ndc, 1.0, 1.0);
    let near = near4.xyz / near4.w;
    let ray = far4.xyz / far4.w - near;
    let t = (u.params.z - near.z) / ray.z;
    let p = near + ray * t;
    let w = max(fwidth(p.xy), vec2f(1e-6));
    let clip = u.view_proj * vec4f(p, 1.0);
    let depth = clip.z / clip.w;
    if (t <= 0.0 || t >= 1.0 || depth <= 0.0 || depth >= 1.0) {
        discard;
    }
    let fine = grid(p.xy - u.grid_origin.xy, u.params.x, w);
    let coarse = grid(p.xy - u.grid_origin.xy, u.params.x * 10.0, w);
    var color = mix(vec4f(u.minor.rgb, u.minor.a * fine), u.major, coarse);
    let axes = line(abs(p.xy - u.grid_origin.zw), w, u.screen.w);
    color = mix(color, u.x_axis, axes.y);
    color = mix(color, u.y_axis, axes.x);
    let fade = 1.0 - smoothstep(0.35, 1.0, length(p.xy) / u.params.y);
    return FloorPixel(vec4f(color.rgb, color.a * fade), depth);
}

struct EdgeOut {
    @builtin(position) pos: vec4f,
    @location(0) side: f32,
}
@vertex fn vs_edge(@location(0) a: vec3f, @location(1) b: vec3f, @builtin(vertex_index) i: u32) -> EdgeOut {
    // 카메라 쪽으로 조금 당겨 같은 면 위의 엣지가 깜박이지 않게 한다.
    let ca = u.view_proj * vec4f(mix(a, u.eye.xyz, u.params.w), 1.0);
    let cb = u.view_proj * vec4f(mix(b, u.eye.xyz, u.params.w), 1.0);
    let dir = (cb.xy / cb.w - ca.xy / ca.w) * u.screen.xy;
    let n = vec2f(-dir.y, dir.x) / max(length(dir), 0.00001);
    let side = select(-1.0, 1.0, (i & 1u) != 0u) * (0.5 * u.screen.z + 0.5);
    let c = select(ca, cb, i >= 2u);
    return EdgeOut(c + vec4f(n * side * 2.0 / u.screen.xy * c.w, 0.0, 0.0), side);
}
@fragment fn fs_edge(v: EdgeOut) -> @location(0) vec4f {
    let alpha = clamp(0.5 * u.screen.z + 0.5 - abs(v.side), 0.0, 1.0);
    return vec4f(u.edge.rgb, u.edge.a * alpha);
}
