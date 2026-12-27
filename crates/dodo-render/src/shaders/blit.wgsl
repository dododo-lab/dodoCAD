// sRGB 표면이 없는 장치를 위한 최종 합성. 선형 색을 직접 인코딩한다.
@group(0) @binding(0) var image: texture_2d<f32>;

@vertex fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(vec2f(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0, 0.0, 1.0);
}
@fragment fn fs_main(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let c = textureLoad(image, vec2i(pos.xy), 0);
    let low = c.rgb * 12.92;
    let high = 1.055 * pow(max(c.rgb, vec3f(0.0)), vec3f(1.0 / 2.4)) - 0.055;
    return vec4f(select(high, low, c.rgb <= vec3f(0.0031308)), c.a);
}
