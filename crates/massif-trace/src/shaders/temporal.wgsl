// The light of this frame laid over what the frames before found at the
// same places: each point is looked for where it was in the last image,
// and its light taken from there when that was the same surface.

@group(1) @binding(2) var seen: texture_2d<u32>;
@group(1) @binding(3) var seen_before: texture_2d<u32>;
@group(1) @binding(4) var direct_in: texture_2d<f32>;
@group(1) @binding(5) var indirect_in: texture_2d<f32>;
@group(1) @binding(6) var direct_before: texture_2d<f32>;
@group(1) @binding(7) var indirect_before: texture_2d<f32>;
@group(1) @binding(8) var counts_before: texture_2d<f32>;
@group(1) @binding(9) var direct_out: texture_storage_2d<rgba32float, write>;
@group(1) @binding(10) var indirect_out: texture_storage_2d<rgba32float, write>;
@group(1) @binding(11) var counts_out: texture_storage_2d<rgba16float, write>;

fn lum(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let id = placed(gid);
    let px = vec2<i32>(id);
    let size = vec2<f32>(F.size.xy);
    if (any(id >= F.size.xy)) {
        return;
    }
    let g = textureLoad(seen, px, 0);
    if (g.x == 0u) {
        textureStore(direct_out, px, vec4<f32>(0.0));
        textureStore(indirect_out, px, vec4<f32>(0.0));
        textureStore(counts_out, px, vec4<f32>(0.0));
        return;
    }
    let e = unpack_seen(g);
    let x = P.eye.xyz + ray_of(vec2<f32>(id) + F.jitter.xy, size) * e.z;
    let d = textureLoad(direct_in, px, 0);
    let i = textureLoad(indirect_in, px, 0);
    var old_d = vec4<f32>(0.0);
    var old_i = vec4<f32>(0.0);
    var old_n = vec2<f32>(0.0);
    var weight = 0.0;
    if (F.counts.w == 1u) {
        let at = place_before(x, size);
        // How far the pixel went, whatever this frame's sample is in it: a
        // still view reads each pixel's own history, which never blurs.
        let q = at.xy - F.jitter.xy;
        let corner = floor(q);
        let f = q - corner;
        let foot = e.z * P.eye.w * 2.0 / size.y;
        if (at.z > 0.0) {
            // The four around it; failing them, the wider ring.
            for (var ring = 0; ring < 2 && weight < 0.02; ring++) {
                let from_k = -ring;
                let to_k = 1 + ring;
                for (var dy = from_k; dy <= to_k; dy++) {
                    for (var dx = from_k; dx <= to_k; dx++) {
                        let p = vec2<i32>(corner) + vec2<i32>(dx, dy);
                        if (any(p < vec2<i32>(0)) || any(p >= vec2<i32>(F.size.xy))) {
                            continue;
                        }
                        let b = textureLoad(seen_before, p, 0);
                        if (b.x == 0u || is_water(b) != e.water) {
                            continue;
                        }
                        let bn = oct_decode(unpack2x16snorm(b.y));
                        let bx = F.eye.xyz + ray_before(vec2<f32>(p) + F.jitter.zw, size) * bitcast<f32>(b.x);
                        let leaf = e.leaf && (b.w >> 31u) == 1u;
                        let away = select(abs(dot(e.n, bx - x)), distance(bx, x) * 0.25, leaf);
                        if (away > 0.05 + 2.0 * foot || (!leaf && dot(bn, e.n) < 0.9)) {
                            continue;
                        }
                        var w = 0.05;
                        if (ring == 0) {
                            w = select(1.0 - f.x, f.x, dx == 1) * select(1.0 - f.y, f.y, dy == 1) + 1e-3;
                        }
                        old_d += w * textureLoad(direct_before, p, 0);
                        old_i += w * textureLoad(indirect_before, p, 0);
                        old_n += w * textureLoad(counts_before, p, 0).xy;
                        weight += w;
                    }
                }
            }
        }
    }
    // Light moved from pixel to pixel smears where the surfaces are finer
    // than those: there, and once the view stops, less of it is kept.
    var most = f32(F.counts.z);
    if (F.counts.y == 0u && (e.leaf || e.water || weight < 0.98)) {
        most = min(most, 10.0);
    } else if (F.counts.y == 1u) {
        most = min(most, 3.0);
    }
    var nd = 1.0;
    var ni = i.w;
    if (weight >= 0.02) {
        old_d /= weight;
        old_i /= weight;
        old_n /= weight;
        nd = min(old_n.x + 1.0, most);
        ni = min(old_n.y + i.w, most);
    }
    let ld = lum(d.rgb);
    let li = lum(i.rgb);
    textureStore(direct_out, px, mix(old_d, vec4<f32>(d.rgb, ld * ld), 1.0 / nd));
    textureStore(indirect_out, px, mix(old_i, vec4<f32>(i.rgb, li * li), i.w / max(ni, 1.0)));
    textureStore(counts_out, px, vec4<f32>(nd, ni, 0.0, 0.0));
}
