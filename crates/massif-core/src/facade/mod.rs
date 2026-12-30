//! Buildings by rules, for the blocks of a mod that has more than cubes: a
//! house is storeys, bays and corners, and each part of a facade (an arcade,
//! a cornice, a balcony, a jetty on its beam ends, a timber panel, a window,
//! a gable, a dormer) is a small rule that takes its size, its side and the
//! house's seed. Nothing here is a drawing pasted in.

mod cells;
pub mod desert;
mod desert_cells;
mod desert_town;
pub mod town;
mod desert_scene;
mod medieval_town;
pub mod medieval_works;
pub mod homes;
mod house;
pub mod japan;
mod japan_scene;
mod japan_town;
mod rue;
mod stairs;
mod street;

pub use cells::{Cells, Kind, STYLES, Unit, cells, plans};
pub use desert_scene::desert_town;
pub use desert_town::desert_town_on;
pub use homes::{Home, turn_state};
pub use medieval_town::medieval_town_on;
pub use house::{House, Look, Storey, Top};
pub use japan_scene::{machi, yashiki};
pub use japan_town::japanese_town_on;
pub use rue::rue;
pub use street::{corner_house, terrace};

use std::collections::BTreeMap;

/// Blocks by their place, and the views to look at them from (name, eye,
/// what is looked at, field of view in degrees).
#[derive(Default)]
pub struct Scene {
    pub blocks: BTreeMap<[i32; 3], String>,
    pub views: Vec<(String, [f64; 3], [f64; 3], f32)>,
}

impl Scene {
    /// As text: a view a line (`@name x y z x y z fov`), then a block a line
    /// (`x y z state`).
    pub fn write(&self) -> String {
        let mut out = String::new();
        for (name, e, t, fov) in &self.views {
            out += &format!("@{name} {} {} {} {} {} {} {fov}\n", e[0], e[1], e[2], t[0], t[1], t[2]);
        }
        for ([x, y, z], s) in &self.blocks {
            out += &format!("{x} {y} {z} {s}\n");
        }
        out
    }

    /// What [`Scene::write`] wrote.
    pub fn read(text: &str) -> Scene {
        let mut scene = Scene::default();
        for line in text.lines() {
            let w: Vec<&str> = line.split(' ').collect();
            if let Some(name) = w[0].strip_prefix('@') {
                let v: Vec<f64> = w[1..].iter().map(|n| n.parse().unwrap()).collect();
                scene.views.push((name.to_owned(), [v[0], v[1], v[2]], [v[3], v[4], v[5]], v[6] as f32));
            } else if w.len() == 4 {
                scene.blocks.insert([w[0].parse().unwrap(), w[1].parse().unwrap(), w[2].parse().unwrap()], w[3].to_owned());
            }
        }
        scene
    }
}


/// A side of the compass.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dir {
    North,
    East,
    South,
    West,
}

impl Dir {
    pub const ALL: [Dir; 4] = [Dir::North, Dir::East, Dir::South, Dir::West];

    pub fn step(self) -> [i32; 2] {
        match self {
            Dir::North => [0, -1],
            Dir::East => [1, 0],
            Dir::South => [0, 1],
            Dir::West => [-1, 0],
        }
    }

    pub fn name(self) -> &'static str {
        ["north", "east", "south", "west"][self as usize]
    }

    /// Turned a quarter clockwise, seen from above.
    pub fn right(self) -> Dir {
        Dir::ALL[(self as usize + 1) % 4]
    }

    pub fn left(self) -> Dir {
        Dir::ALL[(self as usize + 3) % 4]
    }

    pub fn back(self) -> Dir {
        Dir::ALL[(self as usize + 2) % 4]
    }

    /// The axis it runs along.
    pub fn axis(self) -> &'static str {
        if matches!(self, Dir::East | Dir::West) { "x" } else { "z" }
    }
}

/// What is being built, and the seed it is built with.
#[derive(Default)]
pub struct Site {
    pub blocks: BTreeMap<[i32; 3], String>,
    pub seed: u64,
}

impl Site {
    /// A state of the mod's, its name without the mod's.
    pub fn put(&mut self, p: [i32; 3], state: impl AsRef<str>) {
        let s = state.as_ref();
        if s.is_empty() {
            self.blocks.remove(&p);
        } else {
            self.blocks.insert(p, if s.contains(':') { s.to_owned() } else { format!("conquest:{s}") });
        }
    }

    /// The same, where nothing stands yet.
    pub fn fill(&mut self, p: [i32; 3], state: impl AsRef<str>) {
        if !self.blocks.contains_key(&p) {
            self.put(p, state);
        }
    }

    /// Where a house took a corner of its neighbour, what was joined to that
    /// corner goes too: a roof's bargeboard, a moulding.
    pub fn trim(&mut self) {
        let solid = |s: &String| ["_log", "tudor", "plank", "plaster", "masonry", "brick", "spolia", "stone"].iter().any(|k| s.contains(k)) && !s.contains("slab");
        let loose: Vec<_> = self.blocks.iter().filter(|(p, s)| {
            let by = |d: Dir| self.blocks.get(&[p[0] + d.step()[0], p[1], p[2] + d.step()[1]]).is_some_and(solid);
            if s.contains("beam_stairs") && s.contains("half=top") {
                !Dir::ALL.iter().any(|&d| by(d))
            } else if s.contains("beam_quarter_slab") && s.contains("type=bottom") {
                !Dir::ALL.iter().any(|&d| s.contains(&format!("facing={}", d.name())) && by(d.back()))
            } else {
                false
            }
        }).map(|(p, _)| *p).collect();
        for p in loose {
            self.blocks.remove(&p);
        }
    }

    /// Barrels, benches and carts stand on their ground: where it ends short
    /// of the top of its block, it is made up under them, or they go.
    pub fn settle(&mut self) {
        let loose = |s: &str| ["barrel", "bench", "cart"].iter().any(|k| s.contains(k));
        let on: Vec<_> = self.blocks.iter().filter(|(_, s)| loose(s)).map(|(p, _)| *p).collect();
        for p in on {
            let under = [p[0], p[1] - 1, p[2]];
            let Some((family, part)) = self.blocks.get(&under).and_then(|s| s.split_once("_slab[layers=")) else { continue };
            if part.starts_with(|c| c > '4') {
                // (Their whole blocks go by other names.)
                let whole = if family.ends_with("loamy_dirt") { "minecraft:dirt".to_owned() } else { format!("{family}s") };
                self.blocks.insert(under, whole);
            } else {
                self.blocks.remove(&p);
            }
        }
    }

    /// A number from 0 to 1 that belongs to a place, for the use `k`.
    pub fn chance(&self, p: [i32; 3], k: u64) -> f64 {
        let mut h = self.seed ^ k.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        for v in p {
            h = (h ^ v as u32 as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            h ^= h >> 29;
        }
        h = h.wrapping_mul(0x94d0_49bb_1331_11eb);
        ((h ^ h >> 32) & 0xffff_ffff) as f64 / 4_294_967_296.0
    }

    /// Smooth noise from 0 to 1 over `size` blocks, for what comes in
    /// patches: damp at a wall's foot, plaster fallen off.
    pub fn patch(&self, p: [i32; 3], size: f64, k: u64) -> f64 {
        let f = p.map(|v| v as f64 / size);
        let c = f.map(|v| v.floor() as i32);
        let t: [f64; 3] = std::array::from_fn(|a| { let t = f[a] - f[a].floor(); t * t * (3.0 - 2.0 * t) });
        let mut sum = 0.0;
        for n in 0..8 {
            let o = [n & 1, n >> 1 & 1, n >> 2];
            let w: f64 = (0..3).map(|a| if o[a] == 1 { t[a] } else { 1.0 - t[a] }).product();
            sum += w * self.chance([c[0] + o[0], c[1] + o[1], c[2] + o[2]], k);
        }
        sum
    }
}

/// A wall as someone in front of it sees it: `at(i, y, d)` is `i` blocks
/// from its left end, at height `y`, `d` in front of its face (0: the wall
/// itself, less than 0: behind it).
#[derive(Clone, Copy)]
pub struct Wall {
    pub left: [i32; 2],
    pub out: Dir,
    pub width: i32,
}

impl Wall {
    /// Toward the right of whoever looks at it.
    pub fn along(&self) -> Dir {
        self.out.left()
    }

    pub fn at(&self, i: i32, y: i32, d: i32) -> [i32; 3] {
        let (a, o) = (self.along().step(), self.out.step());
        [self.left[0] + a[0] * i + o[0] * d, y, self.left[1] + a[1] * i + o[1] * d]
    }

    /// The same wall `d` blocks further out, wider by as much at both ends.
    pub fn moved(&self, d: i32) -> Wall {
        let p = self.at(-d, 0, d);
        Wall { left: [p[0], p[2]], out: self.out, width: self.width + 2 * d }
    }
}
