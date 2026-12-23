//! The map as the player walking in a 3D view meets it ([`crate::player`]),
//! and where they come down in it: the same in the 3D View, in 3D Sculpt and
//! in the Render Viewport.

use crate::nav::Land;
use crate::nav_land::{MapLand, Trunks};
use crate::player::{Blocks, Boxes, HEIGHT, MapBlocks, WIDTH};
use massif_core::world::Dimension;

/// The ground, the caves, the structures and the trunks of the trees near
/// the player. (Leaves let them through: a wood can be walked.)
pub struct PlayerLand<'a> {
    blocks: MapBlocks<'a>,
    trunks: Option<&'a Trunks>,
}

impl<'a> PlayerLand<'a> {
    pub fn new(dim: &'a Dimension, trunks: Option<&'a Trunks>) -> Self {
        Self { blocks: MapBlocks::new(dim), trunks }
    }

    fn free(&mut self, feet: [f64; 3]) -> bool {
        let w = WIDTH / 2.0;
        !crate::player::overlaps(self, [feet[0] - w, feet[1], feet[2] - w], [feet[0] + w, feet[1] + HEIGHT, feet[2] + w])
    }

    /// The trees are found a moment after the player comes near: one that
    /// turns out to stand where they are is stepped aside of, not climbed.
    pub fn beside_trunk(&mut self, feet: [f64; 3]) -> [f64; 3] {
        let Some(trunks) = self.trunks.take() else { return feet };
        let clear = self.free(feet);
        self.trunks = Some(trunks);
        if !clear || self.free(feet) {
            return feet;
        }
        for ring in 1..=12 {
            for k in 0..16 {
                let (s, c) = (k as f64 * std::f64::consts::TAU / 16.0).sin_cos();
                let at = [feet[0] + c * ring as f64 * 0.25, feet[1], feet[2] + s * ring as f64 * 0.25];
                if self.free(at) {
                    return at;
                }
            }
        }
        feet
    }
}

impl Blocks for PlayerLand<'_> {
    fn solid(&mut self, x: i32, y: i32, z: i32) -> bool {
        self.blocks.solid(x, y, z) || self.trunks.is_some_and(|t| t.solid([x, y, z]))
    }

    fn fluid(&mut self, x: i32, y: i32, z: i32) -> bool {
        self.blocks.fluid(x, y, z)
    }

    fn boxes(&mut self, x: i32, y: i32, z: i32) -> Option<Boxes> {
        self.blocks.boxes(x, y, z)
    }

    fn bottom(&self) -> i32 {
        self.blocks.bottom()
    }
}

/// Where a player looked down to along the ray from `o` along `d` stands:
/// on the ground there, on a roof, before a wall, under a ceiling. `None`
/// over nothing.
pub fn landing(dim: &Dimension, o: [f64; 3], d: [f64; 3]) -> Option<[f64; 3]> {
    const FAR: f64 = 100_000.0;
    let ground = massif_core::voxel::raycast_out(dim, o, d, FAR);
    let mut land = MapLand::new(dim, None, false, false);
    // A structure before it: on what is under the point there.
    if !dim.structures.is_empty()
        && let Some(t) = land.cast(o, d, FAR)
        && ground.is_none_or(|g| t < g.distance - 1e-3)
    {
        let back = WIDTH / 2.0 + 0.05;
        // (Down onto a roof, at the point; against a wall, before it.)
        for t in [t - 0.02, t - back / d[0].hypot(d[2]).max(1e-3)] {
            let p: [f64; 3] = std::array::from_fn(|i| o[i] + d[i] * t.max(0.0));
            let mut blocks = PlayerLand::new(dim, None);
            // (Up the steps of a roof of stairs beside it, or under what was
            // seen from below; then down onto what is there.)
            for up in [0.02, 0.52, 1.02, 1.52, -HEIGHT - 0.05] {
                let feet = [p[0], p[1] + up, p[2]];
                if blocks.free(feet) {
                    let (w, most) = (WIDTH / 2.0, feet[1] - dim.min_y as f64);
                    let down = crate::player::sweep(&mut blocks, [feet[0] - w, feet[1], feet[2] - w], [feet[0] + w, feet[1] + HEIGHT, feet[2] + w], 1, -most.max(0.0));
                    return Some(if -down < most - 1e-3 { [feet[0], feet[1] + down, feet[2]] } else { feet });
                }
            }
        }
    }
    match ground {
        Some(hit) => {
            let (n, p) = (hit.normal, hit.point);
            let y = if n.1 < 0 { p[1] - HEIGHT - 0.05 } else { p[1] + 0.02 };
            Some([p[0] + n.0 as f64 * 0.35, y, p[2] + n.2 as f64 * 0.35])
        }
        None => None,
    }
}
