// 돌출 메시: Lambert 확산 + 반구 환경광 + 시선 경계 림.
struct Scene {
    mvp: mat4x4f,
    model: mat4x4f,
    normal_matrix: mat4x4f,
    eye: vec4f,
    light: vec4f,
    albedo: vec4f,
}
@group(0) @binding(0) var<uniform> scene: Scene;
struct VertexOut {
    @builtin(position) pos: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
}
@vertex fn vs_main(@location(0) p: vec3f, @location(1) n: vec3f) -> VertexOut {
    var out: VertexOut;
    out.pos = scene.mvp * vec4f(p, 1.0);
    out.world = (scene.model * vec4f(p, 1.0)).xyz;
    out.normal = (scene.normal_matrix * vec4f(n, 0.0)).xyz;
    return out;
}
@fragment fn fs_main(v: VertexOut) -> @location(0) vec4f {
    let n = normalize(v.normal);
    let view_dir = normalize(scene.eye.xyz - v.world);
    let diffuse = max(dot(n, normalize(scene.light.xyz)), 0.0);
    let ambient = mix(0.16, 0.42, n.z * 0.5 + 0.5);
    let rim = pow(1.0 - clamp(dot(n, view_dir), 0.0, 1.0), 3.0);
    return vec4f(scene.albedo.rgb * (ambient + 0.63 * diffuse) + vec3f(0.16, 0.24, 0.32) * rim * 0.35, 1.0);
}
