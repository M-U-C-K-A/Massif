//! A cave made where the map has none: one good hall in the rock under a
//! point, to dress. Its depth and its size are the ground's: as deep as asked
//! under the lowest land over it, a lake's bed and a sea's with it, and
//! smaller where there is no room for it whole.

use super::*;
use crate::rock::cave::{Cut, cut};
use crate::rock::{Bed, Beds, V3};
use crate::registry::TerrainId;

/// A hall to dig.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hall {
    /// The block its floor is laid at, in its middle.
    pub at: [i32; 3],
    /// Its three half-widths.
    pub half: V3,
    pub seed: u64,
}

/// Why none can be dug there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoHall {
    /// It would go past the edge of the map.
    Edge,
    /// It would go out of the columns allowed.
    Outside,
    /// The bottom of the world is too near.
    Shallow,
    /// A structure stands in the way.
    Built,
}

/// How much smaller than asked a hall may be, tried in turn.
const SCALES: [f32; 5] = [1.0, 0.85, 0.7, 0.55, 0.42];
/// How far its rock may break past its bodies, a large one's more.
fn torn(half: &V3) -> f32 {
    4.0 + half[1] * 0.8
}
/// The blocks left whole at the bottom of the world.
const BOTTOM: i32 = 8;

impl Hall {
    /// The hall under column `(x, z)`, its half-widths `half` or less, with
    /// `roof` blocks of rock or more over it, in the columns `within` only.
    pub fn under(dim: &Dimension, (x, z): (i32, i32), half: V3, roof: i32, within: impl Fn(i32, i32) -> bool, seed: u64) -> Result<Hall, NoHall> {
        let mut stacks: HashMap<TilePos, Option<TileStack>> = HashMap::new();
        let mut spans = Vec::new();
        let mut why = NoHall::Shallow;
        for (n, scale) in SCALES.into_iter().enumerate() {
            let half = half.map(|h| h * scale);
            // (Its bays go out of its own half-widths, see `chamber`, a little
            // farther than its roof breaks, and it lies whichever way.)
            let r = ((half[0] * 1.1).max(half[2] * 1.5) + torn(&half)) as i32 + 4;
            let (rx, rz) = (r, r);
            let mut low = i32::MAX;
            let mut no = None;
            // (Each of its border's columns, and one in two of its inside's.)
            for (i, j) in (-rx..=rx).flat_map(|i| (-rz..=rz).map(move |j| (i, j))).filter(|(i, j)| (i & 1) + (j & 1) == 0 || i.abs() == rx || j.abs() == rz) {
                let (cx, cz) = (x + i, z + j);
                let t = TilePos::containing(cx, cz);
                let Some(top) = stacks.entry(t).or_insert_with(|| TileStack::from_above(dim, t, false)).as_ref().and_then(|s| s.surface(crate::coords::local_index(cx, cz), &mut spans)) else {
                    no = Some(NoHall::Edge);
                    break;
                };
                if !within(cx, cz) {
                    no = Some(NoHall::Outside);
                    break;
                }
                low = low.min(block_top(top.0));
            }
            let high = (half[1] * 2.5 + torn(&half)).ceil() as i32;
            let floor = low.saturating_sub(roof + high);
            let no = no.or((floor < dim.min_y + BOTTOM).then_some(NoHall::Shallow)).or_else(|| {
                let own = crate::coords::BlockRect::new(x - rx - 2, z - rz - 2, x + rx + 3, z + rz + 3);
                dim.structures.iter().any(|s| s.min[1] <= floor + high + 3 && s.max[1] >= floor - 4 && !s.columns().intersect(&own).is_empty()).then_some(NoHall::Built)
            });
            match no {
                None => return Ok(Hall { at: [x, floor, z], half, seed }),
                // (Why the one asked for has no room.)
                Some(w) if n == 0 => why = w,
                Some(_) => {}
            }
        }
        Err(why)
    }

    /// A block of its air, in its middle.
    pub fn heart(&self) -> [i32; 3] {
        [self.at[0], self.at[1] + (self.half[1] * 1.15) as i32, self.at[2]]
    }

    fn shape(&self) -> CaveShape {
        // (In the rock that is there, of beds more and less hard: ledges, and
        // no other block.)
        let bed = |hard: f32, thick: (f32, f32)| Bed { terrain: TerrainId::ROCK, thick, hard };
        let beds = Beds { beds: vec![bed(0.9, (3.0, 6.0)), bed(0.3, (2.0, 4.0)), bed(0.7, (3.0, 5.0))], dip: [0.05, 0.02], waver: 1.0, round: 1.0, from: None, seed: None };
        let mut c = CaveShape::new(self.seed, self.half[1], beds, TerrainId::ROCK).chamber([0.5, self.half[1], 0.5], self.half);
        c.floor.slabs = 0;
        // Its walls are broken in lumps of a few blocks: by whole blocks of
        // the joints, which run near the map's own directions, they would be
        // straight for forty.
        let k = (self.half[1] / 12.0).sqrt().clamp(0.5, 2.0);
        c.worn = 0.0;
        c.void.detail = crate::rock::Detail { joints: 3.0 * k, broken: k, cracks: 0.0, rough: 3.0 * k, rough_size: 5.0 * k, ..c.void.detail };
        c.void.blend = 1.5;
        // And it lies askew, for the same reason.
        let h = crate::caves::noise::hash3(self.seed ^ 0xA5CE, self.at[0], 0, self.at[2]);
        let turn = (35.0 + 20.0 * part_of(h, 0)).to_radians() * if h >> 63 == 0 { 1.0 } else { -1.0 };
        let (sin, cos) = turn.sin_cos();
        let turned = |v: V3| [v[0] * cos - v[2] * sin, v[1], v[0] * sin + v[2] * cos];
        for s in c.void.parts.iter_mut().chain(&mut c.void.hollows) {
            s.side = turned(s.side);
            for p in &mut s.handles {
                let at = turned([p.at[0] - 0.5, p.at[1], p.at[2] - 0.5]);
                p.at = [at[0] + 0.5, at[1], at[2] + 0.5];
            }
        }
        c
    }

    /// Digs it, as one more part of the step under way.
    pub fn dig(&self, edit: &mut Edit) -> Cut {
        cut(edit, &self.shape(), self.at)
    }
}
