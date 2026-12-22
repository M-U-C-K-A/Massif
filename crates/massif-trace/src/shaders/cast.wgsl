// A ray through the tree of the scene's chunks, one walk with a memory:
// the chunk, the section and the brick it is in stay at hand, and only
// what a step leaves is read again. Empty space goes by the widest box
// known to be empty: squares of chunks above the land, sections, bricks,
// and the 2 × 2 × 2 groups of a brick's blocks or of a section's bricks.

const MOST_STEPS: i32 = 1536;

// Whether rays go through water, as those from under it do, or stop there.
var<private> UNDER_WATER: bool;

struct Hit {
    found: bool,
    t: f32,
    mat: u32,
    // The face's axis on a cube; -1 on a model, whose face is quad.
    axis: i32,
    quad: u32,
    cell: vec3<i32>,
    // The blocks of water gone through.
    wet: f32,
}

// Whether the 2 × 2 × 2 group of cell w (0 to 3 each) of a 64-bit mask is
// empty.
fn group_empty(lo: u32, hi: u32, w: vec3<i32>) -> bool {
    let half = select(lo, hi, w.y >= 2);
    return ((half >> u32((w.x & 2) + (w.z & 2) * 4)) & 0x00330033u) == 0u;
}

fn walk(ro: vec3<f32>, rd: vec3<f32>, tmax: f32) -> Hit {
    var h: Hit;
    h.found = false;
    h.t = tmax;
    h.axis = 1;
    let dims = vec3<i32>(P.grid.x * 16, P.grid.z, P.grid.y * 16);
    let safe = select(rd, select(vec3<f32>(-1e-12), vec3<f32>(1e-12), rd >= vec3<f32>(0.0)), abs(rd) < vec3<f32>(1e-12));
    let inv = 1.0 / safe;
    let positive = rd > vec3<f32>(0.0);
    let a0 = -ro * inv;
    let a1 = (vec3<f32>(dims) - ro) * inv;
    let near = min(a0, a1);
    let far = max(a0, a1);
    let t_in = max(max(near.x, near.y), near.z);
    let t_out = min(min(min(far.x, far.y), far.z), tmax);
    var t = max(t_in, 0.0);
    if (t >= t_out) {
        return h;
    }
    var axis = -1;
    if (t_in > 0.0) {
        axis = select(select(2, 1, near.y >= near.z), 0, near.x >= near.y && near.x >= near.z);
    }
    var v = clamp(vec3<i32>(floor(ro + rd * t)), vec3<i32>(0), dims - 1);
    // How much of what is at hand stands: 0 nothing, 1 the chunk, 2 the
    // section, 3 the brick.
    var kept = 0u;
    var top = 0;
    var rec = 0u;
    var base = 0u;
    var entry = 0u;
    var section = vec2<u32>(0u);
    var bricks = 0u;
    var brick = vec2<u32>(0u);
    var data = 0u;
    var level = 0u;
    for (var i = 0; i < MOST_STEPS; i++) {
        let cx = v.x >> 4u;
        let cz = v.z >> 4u;
        if (kept == 0u) {
            top = top_at(0u, cx, cz);
        }
        var lo = v;
        var size = vec3<i32>(1);
        var mat = 0u;
        var wet = false;
        if (v.y >= top) {
            // From the level the last step was at, up or down.
            var high = top;
            if (level > 0u) {
                high = top_at(level, cx, cz);
                while (v.y < high) {
                    level -= 1u;
                    high = top_at(level, cx, cz);
                }
            }
            while (level + 1u < P.info.y) {
                let up = top_at(level + 1u, cx, cz);
                if (v.y < up) {
                    break;
                }
                level += 1u;
                high = up;
            }
            let wide = 16 << level;
            lo = vec3<i32>(((cx >> level) << level) * 16, high, ((cz >> level) << level) * 16);
            size = vec3<i32>(wide, dims.y - high, wide);
            kept = 0u;
        } else {
            level = 0u;
            if (kept == 0u) {
                rec = (grid[u32(cz) * u32(P.grid.x) + u32(cx)] - 1u) * P.info.x;
                base = records[rec + 1u];
                kept = 1u;
            }
            if (kept == 1u) {
                entry = records[rec + 4u + u32(v.y >> 4u)];
                if (entry != 0u && (entry & UNIFORM) == 0u) {
                    let root = base + entry - 1u;
                    section = vec2<u32>(tree[root], tree[root + 1u]);
                    bricks = base + tree[root + 2u];
                }
                kept = 2u;
            }
            if (entry == 0u) {
                lo = v & vec3<i32>(-16);
                size = vec3<i32>(16);
            } else if ((entry & UNIFORM) != 0u) {
                mat = entry & 0xffffu;
            } else {
                let b = (v & vec3<i32>(15)) >> vec3<u32>(2u);
                let bi = u32(b.x + b.z * 4 + b.y * 16);
                if (kept == 2u && has_bit(section.x, section.y, bi)) {
                    let at = bricks + rank(section.x, section.y, bi) * 3u;
                    brick = vec2<u32>(tree[at], tree[at + 1u]);
                    data = tree[at + 2u];
                    kept = 3u;
                }
                if (kept == 2u) {
                    let wide = select(4, 8, group_empty(section.x, section.y, b));
                    lo = v & vec3<i32>(-wide);
                    size = vec3<i32>(wide);
                } else {
                    let w = v & vec3<i32>(3);
                    let vi = u32(w.x + w.z * 4 + w.y * 16);
                    if (has_bit(brick.x, brick.y, vi)) {
                        if ((data & UNIFORM) != 0u) {
                            mat = data & 0xffffu;
                        } else {
                            mat = voxel_material(records[rec + 2u] + data + rank(brick.x, brick.y, vi));
                        }
                    } else if (group_empty(brick.x, brick.y, w)) {
                        lo = v & vec3<i32>(-2);
                        size = vec3<i32>(2);
                    }
                }
            }
        }
        if (mat != 0u) {
            let m = materials[mat * 3u];
            let sort = class_of(m);
            var stops = axis >= 0 && sort != CLASS_BLADES;
            if (sort == CLASS_SHAPED) {
                stops = false;
                let exit = (select(vec3<f32>(v), vec3<f32>(v + 1), positive) - ro) * inv;
                let q = shaped_hit(mat, ro, rd, v, t, min(min(exit.x, exit.y), exit.z) + 1e-4);
                if (q.quad >= 0) {
                    h.found = true;
                    h.t = q.t;
                    h.mat = q.mat;
                    h.axis = -1;
                    h.quad = u32(q.quad);
                    h.cell = q.cell;
                    return h;
                }
            } else if (sort == CLASS_WATER && UNDER_WATER) {
                wet = true;
                stops = false;
            } else if (sort == CLASS_CUTOUT && stops) {
                let uvl = face_uv(m, ro + rd * t, axis, rd);
                stops = covers(textureSampleLevel(atlas, atlas_sampler, uvl.xy, i32(uvl.z), texture_lod(t, abs(rd[axis]))).a, v);
            }
            if (stops) {
                h.found = true;
                h.t = t;
                h.mat = mat;
                h.axis = axis;
                h.cell = v;
                return h;
            }
        }
        let bound = (select(vec3<f32>(lo), vec3<f32>(lo + size), positive) - ro) * inv;
        axis = select(select(2, 1, bound.y <= bound.z), 0, bound.x <= bound.y && bound.x <= bound.z);
        let on = max(t, bound[axis]);
        if (wet) {
            h.wet += min(on, t_out) - t;
        }
        t = on;
        if (t >= t_out) {
            break;
        }
        var nv = clamp(vec3<i32>(floor(ro + rd * t)), lo, lo + size - 1);
        nv[axis] = select(lo[axis] - 1, lo[axis] + size[axis], positive[axis]);
        if (nv[axis] < 0 || nv[axis] >= dims[axis]) {
            break;
        }
        let d = nv ^ v;
        if ((d.x | d.z) >= 16) {
            kept = 0u;
        } else if (d.y >= 16) {
            kept = min(kept, 1u);
        } else if ((d.x | d.y | d.z) >= 4) {
            kept = min(kept, 2u);
        }
        v = nv;
    }
    return h;
}
