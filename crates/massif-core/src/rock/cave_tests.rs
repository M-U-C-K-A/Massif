use super::cave::{CaveShape, Cut, cut};
use super::field::{Field, Land};
use super::voxels::place;
use super::*;
use crate::compose::TileStack;
use crate::coords::{TilePos, local_index};
use crate::generate::{GenParams, Landform, generate};
use crate::history::History;
use crate::world::{Dimension, World};
use std::collections::{HashSet, VecDeque};

fn beds() -> Beds {
    let bed = |t: u16, a: f32, b: f32, hard: f32| Bed { terrain: TerrainId(t), thick: (a, b), hard };
    Beds { beds: vec![bed(201, 3.0, 5.0, 0.9), bed(202, 2.0, 3.0, 0.2), bed(203, 4.0, 6.0, 0.6)], dip: [0.08, 0.03], waver: 1.0, round: 1.0, from: None, seed: None }
}

fn land(sea: i32) -> World {
    generate(&GenParams { tiles_x: 3, tiles_z: 3, landform: Landform::Hills, seed: 3, relief: 30.0, level: Some(90.0), sea_level: sea, ..GenParams::default() })
}

fn surface(dim: &Dimension, x: i32, z: i32) -> f32 {
    TileStack::new(dim, TilePos::containing(x, z), false).unwrap().surface(local_index(x, z), &mut Vec::new()).unwrap().0
}

/// What the box holds: solid or not, wet or not.
struct Seen {
    lo: [i32; 3],
    size: [i32; 3],
    solid: Vec<bool>,
    wet: Vec<bool>,
}

impl Seen {
    fn of(dim: &Dimension, lo: [i32; 3], hi: [i32; 3]) -> Self {
        let size = [0, 1, 2].map(|k| hi[k] - lo[k]);
        let n = (size[0] * size[1] * size[2]) as usize;
        let mut s = Seen { lo, size, solid: vec![false; n], wet: vec![false; n] };
        let (mut spans, mut fluids) = (Vec::new(), Vec::new());
        let mut stacks = std::collections::HashMap::new();
        for x in lo[0]..hi[0] {
            for z in lo[2]..hi[2] {
                let t = TilePos::containing(x, z);
                let stack = stacks.entry(t).or_insert_with(|| TileStack::new(dim, t, false).unwrap());
                stack.spans(local_index(x, z), &mut spans);
                stack.fluids(local_index(x, z), &spans, &mut fluids);
                for y in lo[1]..hi[1] {
                    let i = s.i([x, y, z]).unwrap();
                    s.solid[i] = spans.iter().any(|p| p.y0 <= y && y < p.y1);
                    s.wet[i] = fluids.iter().any(|p| p.0 <= y && y < p.1);
                }
            }
        }
        s
    }

    fn i(&self, v: [i32; 3]) -> Option<usize> {
        let q = [0, 1, 2].map(|k| v[k] - self.lo[k]);
        (0..3).all(|k| (0..self.size[k]).contains(&q[k])).then(|| ((q[1] * self.size[2] + q[2]) * self.size[0] + q[0]) as usize)
    }

    fn all(&self) -> impl Iterator<Item = [i32; 3]> + '_ {
        let (lo, s) = (self.lo, self.size);
        (0..s[1]).flat_map(move |y| (0..s[2]).flat_map(move |z| (0..s[0]).map(move |x| [lo[0] + x, lo[1] + y, lo[2] + z])))
    }

    fn solid(&self, v: [i32; 3]) -> bool {
        self.i(v).is_none_or(|i| self.solid[i])
    }

    fn stands(&self, v: [i32; 3]) -> bool {
        self.solid([v[0], v[1] - 1, v[2]]) && !self.solid(v) && !self.solid([v[0], v[1] + 1, v[2]])
    }

    /// Where one walks to from `from`, up a block at a time and down three.
    fn walked(&self, from: [i32; 3]) -> HashSet<[i32; 3]> {
        let mut seen = HashSet::from([from]);
        let mut queue = VecDeque::from([from]);
        while let Some(v) = queue.pop_front() {
            for (i, k) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                for up in [1, 0, -1, -2, -3] {
                    let n = [v[0] + i, v[1] + up, v[2] + k];
                    if self.i(n).is_some() && self.stands(n) && (up < 1 || !self.solid([v[0], v[1] + 2, v[2]])) && seen.insert(n) {
                        queue.push_back(n);
                    }
                }
            }
        }
        seen
    }
}

// (Numbers no terrain of the land has.)
const RUBBLE: TerrainId = TerrainId(209);

/// A way down from the land, a chamber, a chimney over it, a branch.
fn cave(seed: u64, dim: &Dimension) -> (CaveShape, [i32; 3]) {
    let at = [0, surface(dim, 0, 0) as i32 - 42, 0];
    let up = |x: i32, z: i32| surface(dim, x, z) - at[1] as f32;
    let mouth = up(-78, 0);
    let c = CaveShape::new(seed, 12.0, beds(), RUBBLE)
        .way_in(&[[-84.0, mouth + 5.0, 0.0], [-70.0, mouth - 5.0, 3.0], [-48.0, mouth * 0.55, -6.0], [-26.0, 10.0, 2.0], [-8.0, 8.0, 0.0]], 11.0, 10.0)
        .chamber([8.0, 11.0, 0.0], [24.0, 11.0, 17.0])
        .chimney([12.0, 16.0, 2.0], [16.0, up(16, 4) + 6.0, 4.0], 5.0)
        .gallery(&[[20.0, 8.0, 4.0], [38.0, 9.0, 18.0], [52.0, 12.0, 40.0]], 9.0, 8.0);
    (c, at)
}

fn bored(world: &mut World, cave: &CaveShape, at: [i32; 3]) -> (Cut, History) {
    let mut history = History::new(10);
    history.begin("Cave", 0);
    let c = cut(&mut history.edit(world, 0), cave, at);
    history.commit();
    (c, history)
}

const LO: [i32; 3] = [-110, 20, -60];
const HI: [i32; 3] = [90, 150, 80];

#[test]
fn a_cave_is_walked_from_its_mouth_to_the_end_of_its_branch() {
    for seed in [1, 2, 3, 4] {
        let mut world = land(0);
        let (cave, at) = cave(seed, &world.dims[0]);
        let (cut, mut history) = bored(&mut world, &cave, at);
        let after = Seen::of(&world.dims[0], LO, HI);
        assert!(cut.blocks > 15_000, "{cut:?}");
        // What is left hangs together.
        let mut held: HashSet<[i32; 3]> = HashSet::new();
        let mut queue: Vec<[i32; 3]> = (LO[0]..HI[0]).flat_map(|x| (LO[2]..HI[2]).map(move |z| [x, LO[1], z])).collect();
        held.extend(&queue);
        while let Some(v) = queue.pop() {
            for (k, s) in [(0, 1), (0, -1), (1, 1), (1, -1), (2, 1), (2, -1)] {
                let mut n = v;
                n[k] += s;
                if after.i(n).is_some() && after.solid(n) && held.insert(n) {
                    queue.push(n);
                }
            }
        }
        assert_eq!(after.all().filter(|v| after.solid(*v) && !held.contains(v)).count(), 0, "seed {seed}: blocks in the air");
        let top = surface(&world.dims[0], -100, 0) as i32;
        let walked = after.walked([-100, top, 0]);
        let gets = |x: i32, z: i32, r: i32, y: (f32, f32)| walked.iter().any(|v| (v[0] - x).abs() <= r && (v[2] - z).abs() <= r && (y.0..y.1).contains(&((v[1] - at[1]) as f32)));
        assert!(gets(8, 0, 6, (-4.0, 16.0)), "seed {seed}: the chamber; as far as {:?}", walked.iter().max_by_key(|v| v[0].min(at[0] + 8)).map(|v| [v[0], v[1] - at[1], v[2]]));
        assert!(gets(48, 36, 6, (0.0, 20.0)), "seed {seed}: the end of the branch");
        assert!(history.undo(&mut world).is_some());
        assert!(world.dims[0].voxels.is_empty());
    }
}

/// No block of a cave cut under a sea touches its water, and none of it
/// fills, its chimney's foot under the level of the sea.
#[test]
fn a_cave_under_the_sea_stays_dry() {
    let mut world = land(96);
    let (cave, at) = cave(2, &world.dims[0]);
    let before = Seen::of(&world.dims[0], LO, HI);
    assert!(before.wet.iter().any(|&w| w), "a sea");
    let (cut, _) = bored(&mut world, &cave, at);
    let after = Seen::of(&world.dims[0], LO, HI);
    assert!(cut.dammed > 0, "{cut:?}");
    let mut empty = 0;
    for v in before.all() {
        let i = before.i(v).unwrap();
        assert!(before.wet[i] == after.wet[i], "water moved at {v:?}");
        if before.solid[i] && !after.solid[i] {
            empty += 1;
            for (k, s) in [(0, 1), (0, -1), (1, 1), (1, -1), (2, 1), (2, -1)] {
                let mut n = v;
                n[k] += s;
                assert!(after.i(n).is_none_or(|n| !after.wet[n]), "water beside {v:?}");
            }
        }
    }
    assert!(empty > 8_000, "{empty}");
}

/// A cave cut in a shape has its beds, whatever each one's place.
#[test]
fn beds_run_on_from_a_shape_into_its_cave() {
    let laid = beds().laid_from([5, 60, -9], 77);
    let shape = RockShape::column(1, 50.0, 14.0, laid.clone());
    let cave = CaveShape::new(2, 10.0, laid, RUBBLE).gallery(&[[-20.0, 0.0, 0.0], [20.0, 0.0, 0.0]], 8.0, 8.0);
    let flat = || Land { x0: 0, z0: 0, w: 1, h: 1, top: vec![-50.0] };
    let (a, b) = (Field::new(&shape, [10, 70, 0], flat()), Field::new(&cave.void, [3, 88, 7], flat()));
    for k in 0..300 {
        let w = [(k * 7 % 31 - 5) as f32, (k * 3 % 40 + 70) as f32 + 0.5, (k * 5 % 23 - 11) as f32];
        let from = |at: [f32; 3]| sub(w, at);
        assert_eq!(a.bed(from([10.0, 70.0, 0.0])), b.bed(from([3.0, 88.0, 7.0])), "{w:?}");
    }
}

#[test]
fn a_cave_goes_through_a_shape_and_shows_its_beds() {
    let mut world = land(0);
    let y = surface(&world.dims[0], 0, 0) as i32;
    let laid = beds().laid_from([0, y, 0], 5);
    let mut history = History::new(10);
    history.begin("Rock", 0);
    place(&mut history.edit(&mut world, 0), &RockShape::ribbon(5, &[[-50.0, 0.0], [0.0, 4.0], [55.0, 0.0]], 44.0, 24.0, 6.0, laid.clone()), 0, 0);
    history.commit();
    let solid = |w: &World, z: i32| Seen::of(&w.dims[0], [0, y + 12, z], [1, y + 13, z + 1]).solid[0];
    assert!((-3..9).all(|z| solid(&world, z)));
    let whole = world.dims[0].voxels.encode();
    history.begin("Cave", 0);
    let cave = CaveShape::new(2, 10.0, laid, RUBBLE).gallery(&[[0.0, 13.0, -30.0], [0.0, 13.0, 34.0]], 10.0, 10.0);
    cut(&mut history.edit(&mut world, 0), &cave, [0, y, 0]);
    history.commit();
    assert!((-20..25).all(|z| !solid(&world, z)), "through");
    // Its walls: beds, and rubble on its floor.
    let (mut rock, mut rubble) = (0, 0);
    for (p, c) in world.dims[0].voxels.iter() {
        let _ = p;
        for i in 0..4096 {
            match c.terrain(i & 15, i >> 8, i >> 4 & 15) {
                Some(TerrainId(201..=203)) => rock += 1,
                Some(RUBBLE) => rubble += 1,
                _ => {}
            }
        }
    }
    assert!(rock > 1000 && rubble > 30, "{rock} {rubble}");
    history.undo(&mut world);
    assert!(world.dims[0].voxels.encode() == whole);
}

#[test]
fn a_cave_is_the_same_on_one_thread_or_many() {
    let cut = || {
        let mut world = land(96);
        let (cave, at) = cave(2, &world.dims[0]);
        let c = bored(&mut world, &cave, at).0;
        (c, world.dims[0].voxels.encode())
    };
    assert!(rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap().install(cut) == cut());
}

/// The beds round a cave stay round it: the land over its roof keeps its
/// terrain, what is deep under its floor is plain rock, not a bed's colour
/// down to the bottom of the world.
#[test]
fn the_lining_of_a_cave_neither_runs_down_nor_is_lost() {
    let mut world = land(0);
    let (cave, at) = cave(1, &world.dims[0]);
    bored(&mut world, &cave, at);
    let dim = &world.dims[0];
    let (mut roofs, mut columns) = (0, 0);
    let mut spans = Vec::new();
    for x in -10..26 {
        for z in -12..12 {
            let stack = TileStack::new(dim, TilePos::containing(x, z), false).unwrap();
            stack.spans(local_index(x, z), &mut spans);
            assert!(!matches!(spans[0].terrain, TerrainId(201..=203) | RUBBLE), "{x} {z}: {:?}", spans[0]);
            let Some(gap) = spans.windows(2).position(|w| w[0].y1 < w[1].y0) else { continue };
            columns += 1;
            roofs += matches!(spans[gap + 1].terrain, TerrainId(201..=203)) as usize;
        }
    }
    assert!(columns > 300 && roofs * 10 > columns * 9, "{roofs} of {columns} roofs in beds");
}

/// The land round a chimney and before a mouth keeps its surface.
#[test]
fn the_land_round_a_cave_keeps_its_surface() {
    let mut world = land(0);
    let (cave, at) = cave(1, &world.dims[0]);
    let tops = |w: &World| -> Vec<(f32, TerrainId)> { (-100..60).step_by(2).flat_map(|x| (-30..60).step_by(2).map(move |z| (x, z))).map(|(x, z)| TileStack::new(&w.dims[0], TilePos::containing(x, z), false).unwrap().surface(local_index(x, z), &mut Vec::new()).unwrap()).collect() };
    let before = tops(&world);
    bored(&mut world, &cave, at);
    let after = tops(&world);
    let opened = before.iter().zip(&after).filter(|(a, b)| b.0 < a.0 - 0.5).count();
    assert!((20..600).contains(&opened), "{opened} columns opened");
    assert!(before.iter().zip(&after).all(|(a, b)| b.0 < a.0 - 0.5 || a.1 == b.1));
}

/// A plateau over a cliff, a shape of rock standing against it.
fn cliff() -> (World, [i32; 3], Beds) {
    let mut world = land(0);
    let ground = world.dims[0].ground_mut();
    for p in ground.positions().collect::<Vec<TilePos>>() {
        let (_, z0) = p.origin();
        let tile = ground.tile_mut(p).unwrap();
        for i in 0..crate::TILE_AREA {
            let up = ((-4 - z0 - (i / 128) as i32) as f32 / 9.0).clamp(0.0, 1.0);
            tile.top.set(i, 90.0 + 45.0 * up);
        }
    }
    let laid = beds().laid_from([0, 90, 0], 5);
    let mut history = History::new(10);
    history.begin("Rock", 0);
    place(&mut history.edit(&mut world, 0), &RockShape::ribbon(5, &[[-60.0, -18.0], [0.0, -20.0], [65.0, -18.0]], 46.0, 24.0, 6.0, laid.clone()), 0, 14);
    history.commit();
    (world, [0, 90, 0], laid)
}

/// Every block one sees in a cave is of its beds or of its floor: none of
/// the land's own rock where a shape stands against it, at the foot of a
/// steep slope.
#[test]
fn no_block_of_the_land_shows_in_a_cave() {
    let (mut world, at, laid) = cliff();
    let before = Seen::of(&world.dims[0], [-40, 80, -70], [60, 140, 40]);
    let cave = CaveShape::new(2, 12.0, laid, RUBBLE).way_in(&[[0.0, 6.0, 12.0], [2.0, 6.0, -8.0], [-6.0, 7.0, -30.0], [4.0, 8.0, -50.0]], 13.0, 12.0);
    bored(&mut world, &cave, at);
    let dim = &world.dims[0];
    let after = Seen::of(dim, before.lo, [60, 140, 40]);
    let mut spans = Vec::new();
    let (mut seen, mut strange) = (0, Vec::new());
    for v in before.all() {
        let i = before.i(v).unwrap();
        if !after.solid[i] || ![[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]].iter().any(|d| before.i([v[0] + d[0], v[1] + d[1], v[2] + d[2]]).is_some_and(|n| before.solid[n] && !after.solid[n])) {
            continue;
        }
        let stack = TileStack::new(dim, TilePos::containing(v[0], v[2]), false).unwrap();
        let cell = local_index(v[0], v[2]);
        if v[1] as f32 > stack.surface(cell, &mut spans).unwrap().0 - 4.0 {
            continue;
        }
        stack.spans(cell, &mut spans);
        let t = spans.iter().find(|s| s.y0 <= v[1] && v[1] < s.y1).unwrap().terrain;
        seen += 1;
        if !matches!(t, TerrainId(201..=203) | RUBBLE) {
            strange.push((v, t));
        }
    }
    assert!(seen > 2000 && strange.is_empty(), "{} of {seen}: {:?}", strange.len(), &strange[..strange.len().min(12)]);
}

/// A shape placed over a cave leaves it empty: whichever came first, the
/// blocks are the same.
#[test]
fn a_cave_and_a_shape_give_the_same_in_either_order() {
    let laid = beds().laid_from([0, 90, 0], 5);
    let shape = RockShape::ribbon(5, &[[-50.0, 0.0], [0.0, 4.0], [55.0, 0.0]], 44.0, 24.0, 6.0, laid.clone());
    let mut cave = CaveShape::new(2, 12.0, laid, RUBBLE).gallery(&[[0.0, 13.0, -30.0], [0.0, 13.0, 34.0]], 12.0, 11.0);
    cave.floor.slabs = 0;
    let made = |shape_first: bool, fills: bool| {
        let mut world = land(0);
        let y = surface(&world.dims[0], 0, 0) as i32;
        let shape = RockShape { fills, ..shape.clone() };
        for step in [shape_first, !shape_first] {
            let mut history = History::new(4);
            history.begin("Step", 0);
            let mut edit = history.edit(&mut world, 0);
            if step {
                place(&mut edit, &shape, 0, 0);
            } else {
                cut(&mut edit, &cave, [0, y, 0]);
            }
        }
        Seen::of(&world.dims[0], [-40, y - 5, -45], [40, y + 50, 45]).solid
    };
    let (a, b) = (made(true, false), made(false, false));
    let apart = a.iter().zip(&b).filter(|(a, b)| a != b).count();
    assert!(apart < 40, "{apart} blocks apart");
    let filled = made(false, true).iter().zip(&b).filter(|(a, b)| a != b).count();
    assert!(filled > 2000, "{filled} blocks filled when asked");
}

/// Rock is left round lava too, and the lava stays where it is.
#[test]
fn a_cave_keeps_clear_of_lava() {
    use crate::voxel::{ChunkPos, Fluid, SOLID};
    let mut world = land(0);
    let at = [0, surface(&world.dims[0], 0, 0) as i32 - 40, 0];
    let pool = |v: [i32; 3]| (v[0] + 4).pow(2) + (v[1] - at[1] - 9).pow(2) + (v[2] - 9).pow(2) < 36;
    let mut history = History::new(4);
    history.begin("Lava", 0);
    let chunks: Vec<ChunkPos> = (-1..1).flat_map(|x| (0..2).flat_map(move |z| (at[1].div_euclid(16) - 1..at[1].div_euclid(16) + 2).map(move |y| ChunkPos::new(x, y, z)))).collect();
    history.edit(&mut world, 0).par_voxels(&chunks, |p, c| {
        let o = p.origin();
        for i in 0..4096 {
            let (x, y, z) = (i & 15, i >> 8, i >> 4 & 15);
            if pool([o.0 + x, o.1 + y, o.2 + z]) {
                c.set(x, y, z, 0);
                c.set_fluid(x, y, z, Some(Fluid::Lava));
            }
        }
    });
    history.commit();
    let (lo, hi) = ([-45, at[1] - 10, -25], [45, at[1] + 30, 30]);
    let before = Seen::of(&world.dims[0], lo, hi);
    let lava = before.wet.iter().filter(|&&w| w).count();
    assert!(lava > 500, "{lava}");
    let cave = CaveShape::new(3, 14.0, beds(), RUBBLE).gallery(&[[-36.0, 8.0, 0.0], [0.0, 8.0, 0.0], [36.0, 8.0, 0.0]], 14.0, 12.0);
    let (c, _) = bored(&mut world, &cave, at);
    let after = Seen::of(&world.dims[0], lo, hi);
    assert!(c.dammed > 20 && c.blocks > 4000, "{c:?}");
    assert!(before.wet == after.wet, "lava moved");
    for v in before.all().filter(|&v| pool(v)) {
        for d in 0..125 {
            let n = [v[0] + d % 5 - 2, v[1] + d / 5 % 5 - 2, v[2] + d / 25 - 2];
            let i = before.i(n).unwrap();
            assert!(!before.solid[i] || after.solid[i], "{n:?} emptied beside lava at {v:?}");
        }
    }
    assert!(world.dims[0].voxels.iter().any(|(_, c)| (0..4096).any(|i| c.fluid(i & 15, i >> 8, i >> 4 & 15) == Some(Fluid::Lava) && c.get(i & 15, i >> 8, i >> 4 & 15) < SOLID)));
}
