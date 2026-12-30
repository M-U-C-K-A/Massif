// The layer of the rain's drops (rain.wgsl) over the image. The same as
// `RainLayer::over` in rain.rs, for an image made on the processor.

@group(0) @binding(0) var image_in: texture_2d<f32>;
@group(0) @binding(1) var layer_in: texture_2d<u32>;
@group(0) @binding(2) var image_out: texture_storage_2d<rgba8unorm, write>;

@compute @workgroup_size(8, 8)
fn over_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let size = vec2<i32>(textureDimensions(image_in));
    let p = vec2<i32>(gid.xy);
    if (any(p >= size)) {
        return;
    }
    let l = textureLoad(layer_in, p, 0);
    let drop = unpack4x8unorm(l.x);
    let off = unpack2x16snorm(l.y);
    var c = textureLoad(image_in, p, 0).rgb;
    if (l.y != 0u) {
        // Through a drop on the lens: four pixels, each its share.
        let at = clamp(vec2<f32>(p) + off * f32(size.y), vec2<f32>(0.0), vec2<f32>(size - 1));
        let i = vec2<i32>(floor(at));
        let f = at - floor(at);
        let j = min(i + 1, size - 1);
        let a = mix(textureLoad(image_in, i, 0).rgb, textureLoad(image_in, vec2<i32>(j.x, i.y), 0).rgb, f.x);
        let b = mix(textureLoad(image_in, vec2<i32>(i.x, j.y), 0).rgb, textureLoad(image_in, j, 0).rgb, f.x);
        c = mix(a, b, f.y);
    }
    textureStore(image_out, p, vec4<f32>(drop.rgb + c * (1.0 - drop.a), 1.0));
}
