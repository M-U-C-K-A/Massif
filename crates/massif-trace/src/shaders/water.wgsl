// Water: its waves, what it lets through, what it mirrors. As in the first
// engine, but that a sample sees both what is mirrored and what is below,
// each in its share: no lot is drawn between them, and so little noise.

fn value_noise(p: vec3<f32>) -> f32 {
    let i = vec3<i32>(floor(p));
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = mix(hash3(i), hash3(i + vec3<i32>(1, 0, 0)), u.x);
    let b = mix(hash3(i + vec3<i32>(0, 1, 0)), hash3(i + vec3<i32>(1, 1, 0)), u.x);
    let c = mix(hash3(i + vec3<i32>(0, 0, 1)), hash3(i + vec3<i32>(1, 0, 1)), u.x);
    let d = mix(hash3(i + vec3<i32>(0, 1, 1)), hash3(i + vec3<i32>(1, 1, 1)), u.x);
    return mix(mix(a, b, u.y), mix(c, d, u.y), u.z);
}

fn wave_height(p: vec2<f32>) -> f32 {
    let q = p * P.water.y;
    let t = P.water.z;
    return value_noise(vec3<f32>(q.x + t * 0.3, t * 0.25, q.y)) * 0.65 + value_noise(vec3<f32>(q.x * 2.7 - t * 0.5, t * 0.4 + 7.0, q.y * 2.7 + 3.1)) * 0.35;
}

// What is left of the waves where a pixel is `foot` blocks wide: far off
// they are smaller than it, and only make the water less of a mirror.
fn waves_left(foot: f32) -> f32 {
    let k = foot * P.water.y * 2.0;
    return 1.0 / (1.0 + k * k);
}

fn wave_normal(p: vec2<f32>, foot: f32) -> vec3<f32> {
    if (P.water.y <= 1e-5 || P.water.x <= 0.0) {
        return vec3<f32>(0.0, 1.0, 0.0);
    }
    let e = 0.1 / P.water.y;
    let h = wave_height(p);
    let dx = (wave_height(p + vec2<f32>(e, 0.0)) - h) / e;
    let dz = (wave_height(p + vec2<f32>(0.0, e)) - h) / e;
    let k = P.water.x / P.water.y * waves_left(foot);
    return normalize(vec3<f32>(-dx * k, 1.0, -dz * k));
}

// How much of light gets through d blocks of water: red goes first.
fn water_through(d: f32) -> vec3<f32> {
    return exp(-vec3<f32>(0.45, 0.11, 0.075) * P.water.w * max(d, 0.0));
}

// The light water scatters toward the eyes over d blocks.
fn water_glow(d: f32) -> vec3<f32> {
    let lit = sky(vec3<f32>(0.0, 1.0, 0.0)) * 0.6 + sun_at(P.media.y) * max(P.sun.y, 0.0) * 0.08;
    return (vec3<f32>(1.0) - water_through(d)) * vec3<f32>(0.035, 0.13, 0.15) * lit;
}

// Fresnel's reflectance of a smooth surface between two media, eta the
// first's index over the second's.
fn fresnel(cos_i: f32, eta: f32) -> f32 {
    let sin_t2 = eta * eta * max(1.0 - cos_i * cos_i, 0.0);
    if (sin_t2 >= 1.0) {
        return 1.0;
    }
    let cos_t = sqrt(1.0 - sin_t2);
    let rs = (eta * cos_i - cos_t) / (eta * cos_i + cos_t);
    let rp = (cos_i - eta * cos_t) / (cos_i + eta * cos_t);
    return 0.5 * (rs * rs + rp * rp);
}

// The water met `t` along rd at p, on its face of normal n.
fn water_seen(p: vec3<f32>, n: vec3<f32>, t: f32, rd: vec3<f32>) -> Surface {
    var s: Surface;
    let foot = t * P.up.w / sqrt(max(abs(dot(n, rd)), 0.02));
    s.albedo = vec3<f32>(1.0);
    s.metal = 1.0;
    s.n = n;
    if (n.y > 0.5) {
        let w = wave_normal(p.xz, foot);
        if (dot(rd, w) < 0.0) {
            s.n = w;
        }
    }
    s.rough = mix(sqrt(clamp(P.water.x, 0.0, 0.5)), 0.12, waves_left(foot));
    s.water = true;
    return s;
}
