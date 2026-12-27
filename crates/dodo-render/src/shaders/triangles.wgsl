// 픽셀 좌표 삼각형: 단색 채움, 폰트 아틀라스 글자, 원형 루페.
struct Camera {
    clip_from_local: mat4x4f,
    size_px: vec2f,
    extra_px: f32,
    pad: f32,
    highlight: vec4f,
}
@group(0) @binding(0) var<uniform> cam: Camera;
@group(1) @binding(0) var image: texture_2d<f32>;
@group(1) @binding(1) var image_sampler: sampler;

struct Varying {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f,
    @location(1) color: vec4f,
}
@vertex fn vs_main(@location(0) p: vec2f, @location(1) uv: vec2f, @location(2) color: vec4f) -> Varying {
    return Varying(cam.clip_from_local * vec4f(p, 0.0, 1.0), uv, color);
}
@fragment fn fs_main(v: Varying) -> @location(0) vec4f {
    // 음수 uv는 텍스처 없는 단색이다.
    let texel = textureSampleLevel(image, image_sampler, max(v.uv, vec2f(0.0)), 0.0).r;
    return vec4f(v.color.rgb, v.color.a * select(texel, 1.0, v.uv.x < 0.0));
}
// color.r에 루페 반지름(px)을 받아 가장자리를 원형으로 자른다.
@fragment fn fs_loupe(v: Varying) -> @location(0) vec4f {
    let d = length(v.uv - 0.5) * 2.0 * v.color.r;
    let alpha = clamp(v.color.r - d + 0.5, 0.0, 1.0);
    return vec4f(textureSampleLevel(image, image_sampler, v.uv, 0.0).rgb, alpha);
}
