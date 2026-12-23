//! (A bench of the hand-laid trees, not committed: draws each at the place
//! of the same tree on a reference sheet.) args: pos.txt textures out.ppm
//! x0 y0 w h [ids], or dump <file> [shuffles]
use massif_core::objects::ObjectDef;
use std::collections::HashMap;

type Tex = Vec<[f32; 4]>;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    // (`dump <file>`: every tree, a line of JSON each.)
    if a[0] == "dump" {
        let mut out = String::new();
        let n: u64 = a.get(2).map_or(1, |n| n.parse().unwrap());
        for (name, d) in (0..n).flat_map(|k| massif_core::species::british_columbia_trees(&[], k)) {
            out += &format!("{{\"species\":{name:?},\"size\":{:?},\"label\":{:?},\"anchor\":{:?},\"palette\":{:?},\"blocks\":{:?}}}\n", d.size, d.name, d.anchor, d.palette, d.blocks);
        }
        std::fs::write(&a[1], out).unwrap();
        return;
    }
    // (`grow <set> <list> <file>`: trees of a mod's block set, one a line:
    // its species, and the settings that differ from the species'.)
    if a[0] == "grow" {
        let set: massif_core::blockset::BlockSet = serde_json::from_slice(&std::fs::read(&a[1]).unwrap()).unwrap();
        let kinds = massif_core::species::conquest(&set);
        let mut out = String::new();
        for l in std::fs::read_to_string(&a[2]).unwrap().lines() {
            let v: serde_json::Value = serde_json::from_str(l).unwrap();
            let s = kinds.iter().find(|s| v["species"] == s.id.as_str()).expect("a species of the set");
            let massif_core::species::Recipe::Grown(p) = &s.recipe else { continue };
            let mut q = serde_json::to_value(p).unwrap();
            for (k, w) in v["with"].as_object().unwrap() {
                q[k] = w.clone();
            }
            let d = massif_core::treegen::grow(&serde_json::from_value(q).unwrap(), &s.name);
            out += &format!("{{\"species\":{:?},\"size\":{:?},\"label\":{:?},\"anchor\":{:?},\"palette\":{:?},\"blocks\":{:?}}}\n", s.id, d.size, d.name, d.anchor, d.palette, d.blocks);
        }
        std::fs::write(&a[3], out).unwrap();
        return;
    }
    // (`plans <set> <list> <file>`: smooth trees laid in the set of a file,
    // then in the game's blocks. A line of the list is a habit, a height, a
    // seed, how many stems and how many quarters of a turn.)
    if a[0] == "plans" {
        use massif_core::treegen::{self, Engine, TreeParams, TreePreset, TreeScale, habit};
        let set: massif_core::blockset::BlockSet = serde_json::from_slice(&std::fs::read(&a[1]).unwrap()).unwrap();
        let mut out = String::new();
        for l in std::fs::read_to_string(&a[2]).unwrap().lines() {
            let v: Vec<&str> = l.split(' ').collect();
            let (h, seed, stems, turn): (f64, u64, usize, usize) = (v[1].parse().unwrap(), v[2].parse().unwrap(), v[3].parse().unwrap(), v[4].parse().unwrap());
            let start = std::time::Instant::now();
            let plan = habit::plan(&habit::named(v[0]).expect("a habit"), h, seed, stems, turn);
            let drawn = start.elapsed().as_secs_f64();
            let look = &massif_core::blockset::BlockSet::vanilla(true).looks[v[0]];
            let game = TreeParams { engine: Engine::Hand, habit: v[0].into(), wood: look.wood.clone(), leaves: look.leaves.clone(), height: h as f32, seed, ..TreePreset::Oak.params_at(TreeScale::Game) };
            for p in [&TreeParams { block_set: Some(Box::new(set.clone())), ..game.clone() }, &game] {
                let start = std::time::Instant::now();
                let d = treegen::lay(&plan, p, v[0]);
                out += &format!("{{\"line\":{l:?},\"size\":{:?},\"anchor\":{:?},\"palette\":{:?},\"blocks\":{:?},\"time\":[{drawn},{}]}}\n", d.size, d.anchor, d.palette, d.blocks, start.elapsed().as_secs_f64());
            }
        }
        std::fs::write(&a[3], out).unwrap();
        return;
    }
    let pos: Vec<[i32; 2]> = std::fs::read_to_string(&a[0]).unwrap().lines().map(|l| { let mut v = l.split(' ').map(|v| v.parse().unwrap()); [v.next().unwrap(), v.next().unwrap()] }).collect();
    let dir = &a[1];
    let n = |i: usize| a[i].parse::<i32>().unwrap();
    let (x0, y0, w, h) = (n(3), n(4), n(5), n(6));
    let only: Vec<&str> = a.get(7).map(|s| s.split(',').collect()).unwrap_or_default();
    let shuffle = std::env::var("SHUFFLE").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let trees = massif_core::species::british_columbia_trees(&[], shuffle);
    assert_eq!(trees.len(), pos.len(), "trees and places");
    let wanted: Vec<String> = massif_core::species::british_columbia().into_iter().filter(|s| only.is_empty() || only.contains(&s.id.as_str())).map(|s| s.name).collect();
    let mut img = vec![[0x18 as f32, 0x1A as f32, 0x20 as f32]; (w * h) as usize];
    let mut texs: HashMap<String, Option<(Tex, [f32; 3])>> = HashMap::new();
    for ((name, def), p) in trees.iter().zip(&pos) {
        if !wanted.contains(name) || p[0] < x0 - 200 || p[0] > x0 + w + 200 || p[1] < y0 || p[1] > y0 + h + 60 {
            continue;
        }
        draw(def, dir, &mut texs, &mut img, w, h, p[0] - x0, p[1] - y0);
    }
    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    for c in img {
        out.extend(c.map(|v| v.min(255.0) as u8));
    }
    std::fs::write(&a[2], out).unwrap();
}

fn texture<'a>(texs: &'a mut HashMap<String, Option<(Tex, [f32; 3])>>, dir: &str, id: &str) -> &'a Option<(Tex, [f32; 3])> {
    texs.entry(id.to_owned()).or_insert_with(|| {
        let b = std::fs::read(format!("{dir}/{id}.rgba")).map_err(|e| eprintln!("no texture {id}: {e}")).ok()?;
        let tint = match id {
            "spruce_leaves" => [97.0, 153.0, 97.0],
            "birch_leaves" => [128.0, 167.0, 85.0],
            "azalea_leaves" | "cherry_leaves" => [255.0; 3],
            l if l.ends_with("_leaves") => [119.0, 171.0, 47.0],
            _ => [255.0; 3],
        };
        let t: Tex = b.chunks(4).map(|p| [p[0] as f32 * tint[0] / 255.0, p[1] as f32 * tint[1] / 255.0, p[2] as f32 * tint[2] / 255.0, p[3] as f32]).collect();
        let solid: Vec<_> = t.iter().filter(|p| p[3] >= 128.0).collect();
        let mean = [0, 1, 2].map(|k| solid.iter().map(|p| p[k]).sum::<f32>() / solid.len().max(1) as f32);
        Some((t, mean))
    })
}

#[allow(clippy::too_many_arguments)]
fn draw(def: &ObjectDef, dir: &str, texs: &mut HashMap<String, Option<(Tex, [f32; 3])>>, img: &mut [[f32; 3]], w: i32, h: i32, cx: i32, gy: i32) {
    const FINE: i32 = 3;
    const PPB: f32 = 10.9;
    let env = |n: &str, d: f32| std::env::var(n).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    #[allow(non_snake_case)]
    let (EYE, NEAR, AWAY) = (env("EYE", 0.47), env("NEAR", 15.0), env("AWAY", 0.9));
    let [bw, bh, bl] = def.size.map(|s| s as i32);
    let foot = def.anchor.map(|v| v as i32);
    let ids: Vec<String> = def.palette.iter().map(|s| s.split('[').next().unwrap().trim_start_matches("minecraft:").replace("_wood", "_log")).collect();
    let axes: Vec<u8> = def.palette.iter().map(|s| if s.contains("axis=x") { 0 } else if s.contains("axis=z") { 2 } else { 1 }).collect();
    let looks: Vec<Option<(Tex, [f32; 3])>> = ids.iter().enumerate().map(|(k, id)| if k == 0 || id == "air" { None } else { texture(texs, dir, id).clone() }).collect();
    let get = |c: [i32; 3]| -> usize {
        let [x, y, z] = [c[0] + foot[0], c[1] + foot[1], c[2] + foot[2]];
        if x >= 0 && y >= 0 && z >= 0 && x < bw && y < bh && z < bl { def.at(x as usize, y as usize, z as usize) as usize } else { 0 }
    };
    let filled = |c: [i32; 3]| get(c) != 0;
    let tall = (bh - foot[1]) as f32;
    let (eye_y, away) = (tall * EYE, NEAR + tall * AWAY);
    let px = PPB * FINE as f32;
    let project = |p: [f32; 3]| { let q = 1.0 / (away - (p[2] - 0.5)); let s = away * q; [(p[0] - 0.5) * s * px, -(eye_y + (p[1] - eye_y) * s) * px, q] };
    // The picture's window round it.
    let half = (bw.max(bl) + 3) as f32 * PPB;
    let (ox, oy) = (-(half as i32) * FINE, -((tall + 3.0) * PPB) as i32 * FINE);
    let (fw, fh) = ((2 * half as i32 + 2) * FINE, (((tall + 5.0) * PPB) as i32) * FINE);
    let mut near = vec![0.0f32; (fw * fh) as usize];
    let mut fine = vec![[0.0f32; 3]; (fw * fh) as usize];
    for y in 0..bh - foot[1] {
        for z in -foot[2]..bl - foot[2] {
            for x in -foot[0]..bw - foot[0] {
                let id = get([x, y, z]);
                let Some((tex, mean)) = &looks[id] else { continue };
                let leafy = ids[id].ends_with("leaves");
                let shade = env("TOP", 1.0);
                let gap = mean.map(|v| v * 0.38);
                for (k, dir) in [(2usize, 1i32), (0, if x < 0 { 1 } else { -1 }), (1, if (y as f32) < eye_y { 1 } else { -1 })] {
                    let mut c = [x, y, z];
                    c[k] += dir;
                    if filled(c) {
                        continue;
                    }
                    let (i, j) = ((k + 1) % 3, (k + 2) % 3);
                    let past = |di: i32, dj: i32| { let mut c = c; c[i] += di; c[j] += dj; filled(c) };
                    let corner = |di: i32, dj: i32| { let (a, b) = (past(di, 0), past(0, dj)); 1.0 - 0.2 * (a as u8 + b as u8 + (a && b || past(di, dj)) as u8) as f32 };
                    let light = [[corner(-1, -1), corner(-1, 1)], [corner(1, -1), corner(1, 1)]];
                    let lit = 1.4 * match (k, dir) { (2, _) => 0.8, (0, _) => 0.6, (_, 1) => 1.0, _ => 0.5 };
                    let behind = if k == 2 && leafy { let b = [x, y, z - 1]; looks[get(b)].as_ref().filter(|_| !ids[get(b)].ends_with("leaves") && filled(b)).map(|l| l.1.map(|v| v * 0.34)) } else { None };
                    let plane = [x, y, z][k] as f32 + if dir > 0 { 1.0 } else { 0.0 };
                    let mk = |a: f32, b: f32| { let mut p = [0.0; 3]; p[k] = plane; p[i] = [x, y, z][i] as f32 + a; p[j] = [x, y, z][j] as f32 + b; p };
                    let quad = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
                    for t in [[0usize, 1, 2], [0, 2, 3]] {
                        let v = t.map(|q| { let s = project(mk(quad[q].0, quad[q].1)); [s[0] - ox as f32, s[1] - oy as f32, s[2]] });
                        let [a, b, d] = v;
                        let area = (b[0] - a[0]) * (d[1] - a[1]) - (b[1] - a[1]) * (d[0] - a[0]);
                        if area.abs() < 1e-6 { continue; }
                        let (xa, xb) = (a[0].min(b[0]).min(d[0]).floor().max(0.0) as i32, (a[0].max(b[0]).max(d[0]).ceil() as i32).min(fw));
                        let (ya, yb) = (a[1].min(b[1]).min(d[1]).floor().max(0.0) as i32, (a[1].max(b[1]).max(d[1]).ceil() as i32).min(fh));
                        for py in ya..yb {
                            for qx in xa..xb {
                                let (fx, fy) = (qx as f32 + 0.5, py as f32 + 0.5);
                                let w0 = ((b[0] - fx) * (d[1] - fy) - (b[1] - fy) * (d[0] - fx)) / area;
                                let w1 = ((d[0] - fx) * (a[1] - fy) - (d[1] - fy) * (a[0] - fx)) / area;
                                let w2 = 1.0 - w0 - w1;
                                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 { continue; }
                                let zz = w0 * a[2] + w1 * b[2] + w2 * d[2];
                                let at = (py * fw + qx) as usize;
                                if zz <= near[at] { continue; }
                                near[at] = zz;
                                let wt = [w0 * a[2] / zz, w1 * b[2] / zz, w2 * d[2] / zz];
                                let s = (0..3).map(|q| wt[q] * quad[t[q]].0).sum::<f32>().clamp(0.0, 0.999);
                                let r = (0..3).map(|q| wt[q] * quad[t[q]].1).sum::<f32>().clamp(0.0, 0.999);
                                // Texture coordinates by the face.
                                let (mut u, mut v) = match k { 2 => (s, 1.0 - r), 0 => (r, 1.0 - s), _ => (r, s) };
                                if !leafy && k == 2 && axes[id] == 0 { (u, v) = (v, u); }
                                let tx = tex[((v * 16.0) as usize).min(15) * 16 + ((u * 16.0) as usize).min(15)];
                                let c = if tx[3] >= 128.0 { [tx[0], tx[1], tx[2]] } else if leafy && k == 1 && dir > 0 { mean.map(|v| v * shade) } else { behind.unwrap_or(gap) };
                                let l = (light[0][0] * (1.0 - r) + light[0][1] * r) * (1.0 - s) + (light[1][0] * (1.0 - r) + light[1][1] * r) * s;
                                fine[at] = c.map(|v| v * lit * l);
                            }
                        }
                    }
                }
            }
        }
    }
    for y in 0..fh / FINE {
        for x in 0..fw / FINE {
            let (mut sum, mut n) = ([0.0f32; 3], 0.0f32);
            for a in 0..FINE {
                for b in 0..FINE {
                    let i = ((y * FINE + a) * fw + x * FINE + b) as usize;
                    if near[i] > 0.0 { n += 1.0; for k in 0..3 { sum[k] += fine[i][k]; } }
                }
            }
            let (ix, iy) = (cx + ox / FINE + x, gy + oy / FINE + y);
            if n > 0.0 && ix >= 0 && iy >= 0 && ix < w && iy < h {
                let o = &mut img[(iy * w + ix) as usize];
                let f = n / (FINE * FINE) as f32;
                for k in 0..3 { o[k] = o[k] * (1.0 - f) + (sum[k] / n).min(255.0) * f; }
            }
        }
    }
}
