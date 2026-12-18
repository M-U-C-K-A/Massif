// The slow change of the ground's shade across a field, shared by the 3D
// views and the path tracer so that both draw it the same: the tops of
// grass, dirt, sand, stone, cobblestone, stone bricks and the like a few
// percent lighter or darker, greener or yellower, in soft patches of 40 to
// 90 blocks fading away with distance, so that a wide field or a paved
// square does not show one texture repeated.

fn ground_hash(c: vec2<i32>) -> f32 {
    var h = u32(c.x) * 0x8da6b343u ^ u32(c.y) * 0xd8163841u;
    h = (h ^ (h >> 15u)) * 0x2c1b3c6du;
    h = (h ^ (h >> 12u)) * 0x297a2d39u;
    h = h ^ (h >> 15u);
    return f32(h >> 8u) / 16777216.0;
}

// Smooth value noise, 0 to 1, a lattice a unit apart, with a quintic
// fade so that no crease shows along the lattice.
fn ground_noise(p: vec2<f32>) -> f32 {
    let i = vec2<i32>(floor(p));
    let f = fract(p);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let a = ground_hash(i);
    let b = ground_hash(i + vec2<i32>(1, 0));
    let c = ground_hash(i + vec2<i32>(0, 1));
    let d = ground_hash(i + vec2<i32>(1, 1));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

// How much of the ground's shade is left `dist` blocks from the eye: all
// of it close by, none past 320 blocks, where it would only show as
// blotches over a whole map.
fn ground_fade(dist: f32) -> f32 {
    return 1.0 - smoothstep(96.0, 320.0, dist);
}

// What multiplies the colour of a natural top at `xz` (in blocks), seen
// from `dist` blocks: brightness ±4.5 %, a hue shift of ±2 % between
// green and yellow, in soft patches of 40 to 90 blocks. Each octave reads
// the noise turned by its own angle, so that its lattice never lines up
// with the blocks.
fn ground_patch(xz: vec2<f32>, dist: f32) -> vec3<f32> {
    let r1 = mat2x2<f32>(0.8, 0.6, -0.6, 0.8);
    let r2 = mat2x2<f32>(0.28, -0.96, 0.96, 0.28);
    let light = 0.65 * ground_noise(r1 * xz / 90.0) + 0.35 * ground_noise(r2 * xz / 40.0 + vec2<f32>(17.3, 5.1)) - 0.5;
    let hue = ground_noise(r2 * xz / 110.0 + vec2<f32>(-41.7, 23.9)) - 0.5;
    let k = ground_fade(dist);
    return (1.0 + 0.09 * k * light) * vec3<f32>(1.0 + 0.04 * k * hue, 1.0, 1.0 - 0.04 * k * hue);
}

// Where the texture of a natural top that the game turns by position
// (grass, dirt, sand, stone…) starts in the block at `cell`: shifted by
// sixteenths of the block (whole texels from 16x up), so that a pack's
// grass with clumps one picks out from close by does not repeat block
// after block; the texture tiles, so it stays seamless within the block.
fn ground_shift(cell: vec2<i32>) -> vec2<f32> {
    let h = ground_hash(cell + vec2<i32>(7919, -3331));
    let k = u32(h * 256.0);
    return vec2<f32>(f32(k & 15u), f32(k >> 4u)) / 16.0;
}

// Each natural top a little lighter or darker than its neighbours, ±2 %,
// seen from `dist` blocks: gone by 160 blocks, where blocks are pixels.
fn ground_jitter(cell: vec2<i32>, dist: f32) -> f32 {
    return 1.0 + 0.04 * (1.0 - smoothstep(48.0, 160.0, dist)) * (ground_hash(cell + vec2<i32>(-1201, 4409)) - 0.5);
}
