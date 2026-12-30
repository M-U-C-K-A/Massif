//! A house: its storeys one over another on the four sides of a rectangle,
//! each part of a facade a rule of its own.

use super::{Dir, Site, Wall};

/// What a house is built of, all of it blocks of one mod: one stone, one
/// plaster, one timber, one roof, and few accents.
#[derive(Clone, Copy)]
pub struct Look {
    pub stone: &'static str,
    /// The stone's worn or damp sister, for a wall's foot and under sills.
    pub worn: &'static str,
    /// What the damp has made of the lowest courses, and the walls inside.
    pub foot: &'static str,
    /// Dressed stone: quoins, piers, caps (it has slabs and the like).
    pub dressed: &'static str,
    pub quoin: &'static str,
    /// The cornice's piece (`_model`, `_model_quarter`).
    pub cornice: &'static str,
    /// The brick of the arches (`_round_arch`, `_facade_segmental_arch`).
    pub arch: &'static str,
    pub plaster: &'static str,
    /// The same, its bricks or stones showing.
    pub bare: &'static str,
    /// Timber panels: the start of the name (`clay_brick_with_tudor`).
    pub panel: &'static str,
    /// A whole beam (it has an axis), and the wood its slabs, posts and
    /// stairs are cut from.
    pub log: &'static str,
    pub beam: &'static str,
    pub planks: &'static str,
    /// A close row of balusters under a rail, for a balcony between its
    /// piers.
    pub baluster: &'static str,
    pub shutters: &'static str,
    /// A whole block of leaded panes in their frame.
    pub glass: &'static str,
    pub roof: &'static str,
    /// Tiles laid later or gone brown, in patches of the same roof.
    pub mended: &'static str,
}

/// A storey of a facade.
#[derive(Clone, Copy, PartialEq)]
pub enum Storey {
    /// Large worn stone, with an arcade where `arcade` is, else windows and
    /// a door; a cornice on top.
    Stone,
    /// Plaster behind a balcony of piers and balusters, set back `1`.
    Balcony,
    /// Plaster with windows, flush.
    Plaster,
    /// Half-timber, jettied out by one over beam ends.
    Timber,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Top {
    /// A roof whose gables look north and south.
    GablesNorthSouth,
    GablesEastWest,
}

#[derive(Clone)]
pub struct House {
    /// Its north-west corner, and its size east and south.
    pub corner: [i32; 2],
    pub size: [i32; 2],
    /// The first course above the street, at its lowest corner.
    pub ground: i32,
    pub storeys: Vec<(Storey, i32)>,
    pub top: Top,
    pub look: Look,
    /// The sides with an arcade on the ground.
    pub arcade: Vec<Dir>,
    /// The sides that face a street: the others are plain, a neighbour or a
    /// yard against them.
    pub fronts: Vec<Dir>,
    pub dormers: i32,
    /// Lanterns at its door and its jetties, light in some of its rooms.
    pub lit: bool,
    /// What makes it more than a front: rooms one walks into. None: scenery,
    /// dark behind its panes.
    pub lived: Option<Lived>,
}

/// A house one enters, by the first of its fronts.
#[derive(Clone, Default)]
pub struct Lived {
    /// The sides against a neighbour: nothing of it goes past them.
    pub party: Vec<Dir>,
    /// How deep its arcade is, the wall behind it included.
    pub porch: i32,
    /// Whether that door is its own (a wing's is the house's).
    pub door: bool,
    /// Where no window is wanted: boxes, both ends in.
    pub shut: Vec<[[i32; 3]; 2]>,
}

/// Where the bays of a facade are: `width` blocks shared between openings
/// `open` wide, with at least `pier` between and `end` at the corners; the
/// left end of each opening. Always symmetric.
fn bays(width: i32, open: i32, pier: i32, end: i32) -> Vec<i32> {
    let n = ((width - 2 * end + pier) / (open + pier)).max(0);
    if n == 0 {
        return if width >= open + 2 { vec![(width - open) / 2] } else { Vec::new() };
    }
    let used = n * open;
    let spare = width - 2 * end - used;
    (0..n)
        .map(|k| if n == 1 { (width - open) / 2 } else { end + k * open + (spare * k + (n - 1) / 2 * i32::from(2 * k >= n)) / (n - 1) })
        .collect()
}

impl House {
    /// The wall of a side, `inset` blocks behind the house's outline.
    pub fn wall(&self, out: Dir, inset: i32) -> Wall {
        let [x0, z0, x1, z1] = self.box_of(inset);
        let (left, width) = match out {
            Dir::South => ([x0, z1], x1 - x0 + 1),
            Dir::East => ([x1, z1], z1 - z0 + 1),
            Dir::North => ([x1, z0], x1 - x0 + 1),
            Dir::West => ([x0, z0], z1 - z0 + 1),
        };
        Wall { left, out, width }
    }

    /// Its outline, `inset` blocks in: out, never past a neighbour's wall.
    fn box_of(&self, inset: i32) -> [i32; 4] {
        let by = |d: Dir| if inset < 0 && self.party(d) { 0 } else { inset };
        let ([x, z], [w, l]) = (self.corner, self.size);
        [x + by(Dir::West), z + by(Dir::North), x + w - 1 - by(Dir::East), z + l - 1 - by(Dir::South)]
    }

    fn party(&self, d: Dir) -> bool {
        self.lived.as_ref().is_some_and(|l| l.party.contains(&d))
    }

    fn shut(&self, p: [i32; 3]) -> bool {
        self.lived.as_ref().is_some_and(|l| l.shut.iter().any(|b| (0..3).all(|a| (b[0][a]..=b[1][a]).contains(&p[a]))))
    }

    fn front(&self, out: Dir) -> bool {
        self.fronts.contains(&out)
    }

    /// Build it. `street` is the height of the ground in front of a wall, in
    /// blocks, whatever stands on it: no opening is cut below it.
    pub fn build(&self, site: &mut Site, street: &dyn Fn([i32; 3]) -> i32) {
        let mut y = self.ground;
        let mut inset = 0;
        if self.lived.is_some() {
            self.floor(site, y - 1, 0);
        }
        for (k, &(storey, height)) in self.storeys.iter().enumerate() {
            // (One jetty, over a village's lane.)
            let above = self.storeys.get(k + 1).map(|s| s.0).filter(|_| self.lived.is_none() || inset >= 0);
            match storey {
                Storey::Stone => self.stone(site, y, height, street),
                Storey::Balcony => {
                    self.plaster(site, y, height, 1, above == Some(Storey::Timber));
                    self.parapet(site, y);
                    inset = 1;
                }
                Storey::Plaster => self.plaster(site, y, height, inset, above == Some(Storey::Timber)),
                Storey::Timber => {
                    inset = (inset - 1).min(0);
                    if self.lived.is_some() {
                        inset = inset.max(-1);
                    }
                    self.timber(site, y, height, inset, k as u64, above == Some(Storey::Timber));
                }
            }
            self.floor(site, y + height - 1, inset);
            if self.lived.is_some() && self.lit {
                let [x0, z0, x1, z1] = self.box_of(inset);
                for (x, z) in (x0 + 2..x1 - 1).step_by(4).flat_map(|x| (z0 + 2..z1 - 1).step_by(4).map(move |z| (x, z))) {
                    if self.awake(site, [x, y + 1, z]) {
                        site.fill([x, y + height - 2, z], LANTERN);
                    }
                }
            }
            y += height;
        }
        self.roof(site, y, inset);
    }

    fn floor(&self, site: &mut Site, y: i32, inset: i32) {
        let [x0, z0, x1, z1] = self.box_of(inset);
        for x in x0..=x1 {
            for z in z0..=z1 {
                site.fill([x, y, z], if y < self.ground { self.look.foot.to_owned() } else { self.look.planks.to_owned() + "s" });
            }
        }
    }

    // ---- Stone

    fn stone(&self, site: &mut Site, y0: i32, h: i32, street: &dyn Fn([i32; 3]) -> i32) {
        let l = &self.look;
        for out in Dir::ALL {
            let w = self.wall(out, 0);
            for i in 0..w.width {
                for y in y0 - 4..y0 + h {
                    let p = w.at(i, y, 0);
                    // Damp and wear rise from the ground, in patches.
                    let foot = (y - street(w.at(i, y, 1))) as f64;
                    let worn = site.patch(p, 3.0, 1) > 0.52 + 0.12 * foot;
                    // The foot stands in the wet: its courses have gone dark.
                    let wet = site.patch(p, 2.4, 11) + site.chance(p, 12) * 0.3 > 0.52 + 0.17 * foot && foot < 3.0;
                    site.put(p, if wet { l.foot } else if worn { l.worn } else { l.stone });
                }
            }
        }
        // The corners' dressed stones, long and short in turn.
        for out in Dir::ALL {
            let w = self.wall(out, 0);
            for y in y0 - 1..y0 + h - 1 {
                site.put(w.at(0, y, 0), l.quoin);
                if (y - y0).rem_euclid(4) < 2 {
                    site.put(w.at(1, y, 0), l.quoin);
                } else {
                    site.put(w.at(w.width - 2, y, 0), l.quoin);
                }
            }
        }
        for &out in &self.fronts {
            let w = self.wall(out, 0);
            if self.arcade.contains(&out) {
                let porch = self.lived.as_ref().map_or(8, |l| l.porch);
                let at = bays(w.width, 3, 2, 2);
                for &i in &at {
                    if street(w.at(i + 1, y0, 1)) <= y0 {
                        self.arch(site, &w, i, y0, 3, h - 3, porch);
                    } else {
                        self.slit(site, &w, i + 1, y0, h, street);
                    }
                }
                // Behind the piers, one deep room.
                let open: Vec<i32> = at.iter().copied().filter(|&i| street(w.at(i + 1, y0, 1)) <= y0).collect();
                if let (Some(&first), Some(&last)) = (open.first(), open.last()) {
                    for i in first..last + 3 {
                        for y in y0..y0 + h - 3 {
                            site.put(w.at(i, y, -1), "");
                        }
                        for d in 2..porch {
                            for y in y0..y0 + h - 2 {
                                site.put(w.at(i, y, -d), "");
                            }
                            site.put(w.at(i, y0 - 1, -d), l.foot);
                            site.put(w.at(i, y0 + h - 2, -d), l.foot);
                        }
                        for y in y0..y0 + h - 2 {
                            site.put(w.at(i, y, -porch), l.foot);
                        }
                    }
                    // The door behind it, a window on each side.
                    if self.lived.is_some() {
                        let i = (first + last + 2) / 2;
                        self.leaves(site, &w, i, y0, -porch);
                        for i in [i - 3, i + 3].into_iter().filter(|i| (first..last + 3).contains(i)) {
                            for y in y0 + 1..y0 + 3 {
                                site.put(w.at(i, y, -porch), pane(&w));
                            }
                        }
                        for y in y0..y0 + 2 {
                            for k in -1..=1 {
                                site.put(w.at(i + k, y, -porch - 1), "");
                            }
                        }
                        if self.lit {
                            for &i in at.iter().filter(|&&k| (k - i).abs() > 1) {
                                site.fill(w.at(i + 1, y0 + h - 3, -porch / 2), LANTERN);
                            }
                        }
                    }
                }
            } else {
                self.stone_openings(site, &w, y0, h, street);
            }
            // The plinth: a course that stands out at the foot, where the
            // street leaves it room.
            self.cornice(site, &w, y0 + h - 1);
        }
    }

    /// A round arch over an opening `open` wide (1 to 3) from its left end
    /// `i`, its crown in the course `y0 + top`, `deep` blocks deep and
    /// closed behind.
    #[allow(clippy::too_many_arguments)]
    fn arch(&self, site: &mut Site, w: &Wall, i: i32, y0: i32, open: i32, top: i32, deep: i32) {
        let l = &self.look;
        let (right, left) = (w.along().name(), w.along().back().name());
        for k in -1..=open {
            for y in y0..=y0 + top + 1 {
                for d in 1..=deep {
                    site.put(w.at(i + k, y, -d), if d == deep || k < 0 || k == open || y > y0 + top { if deep > 2 && self.lived.is_none() { l.foot } else { l.worn } } else { "" });
                }
            }
        }
        for k in 0..open {
            for y in y0..y0 + top {
                site.put(w.at(i + k, y, 0), "");
            }
            for d in 0..deep {
                site.put(w.at(i + k, y0 - 1, -d), if d == 0 || deep <= 2 { l.dressed } else { l.foot });
            }
            let (shape, facing) = match (open, k) {
                (1, _) => ("one", right),
                (2, 0) => ("two", right),
                (2, _) => ("two", left),
                (_, 0) => ("three", right),
                (_, 1) => ("three_middle", right),
                _ => ("three", left),
            };
            for d in 0..2 {
                site.put(w.at(i + k, y0 + top, -d), format!("{}_round_arch[facing={facing},shape={shape}]", l.arch));
            }
        }
        // The jambs' dressed stones, one of two standing out into the wall.
        for y in y0..y0 + top - 1 {
            if (y - y0) % 2 == 0 {
                site.put(w.at(i - 1, y, 0), l.quoin);
                site.put(w.at(i + open, y, 0), l.quoin);
            }
        }
    }

    /// Small windows under brick heads, and a door where the street is
    /// level with a floor.
    fn stone_openings(&self, site: &mut Site, w: &Wall, y0: i32, h: i32, street: &dyn Fn([i32; 3]) -> i32) {
        let at = bays(w.width, 1, 3, 3);
        // The door where the street is lowest, past the first bay.
        let door = (1..at.len()).min_by_key(|&k| (street(w.at(at[k], y0, 1)), (2 * k as i32 - at.len() as i32).abs())).unwrap_or(0);
        for (k, &i) in at.iter().enumerate() {
            let floor = street(w.at(i, y0, 1)).max(y0);
            if k == door && self.enters(w.out) && floor + 4 < y0 + h {
                self.portal(site, w, i, floor, (y0 + h - 2 - floor).min(4));
                continue;
            }
            self.slit(site, w, i, y0, h, street);
        }
    }

    /// A small window two high under a brick head, above the street, if the
    /// storey has room for one there.
    fn slit(&self, site: &mut Site, w: &Wall, i: i32, y0: i32, h: i32, street: &dyn Fn([i32; 3]) -> i32) {
        let l = &self.look;
        let sill = (y0 + 2).max(street(w.at(i, y0, 1)) + 1);
        if sill + 2 > y0 + h - 2 || self.shut(w.at(i, sill, 0)) {
            return;
        }
        self.window(site, w, i, sill, [1, 2], 1);
        site.put(w.at(i, sill + 2, 1), format!("{}_facade_segmental_arch[facing={},shape=one,type=bottom]", l.arch, w.out.name()));
        site.put(w.at(i, sill - 1, 0), l.worn);
    }

    /// Whether there is a light in the room at `p`: a room is about four
    /// blocks wide.
    fn awake(&self, site: &Site, p: [i32; 3]) -> bool {
        self.lit && site.chance([p[0].div_euclid(4), (p[1] - self.ground).div_euclid(5), p[2].div_euclid(4)], 95) < 0.5
    }

    /// What one sees behind a window's panes.
    fn room(&self, site: &Site, p: [i32; 3]) -> &'static str {
        if self.awake(site, p) { "minecraft:glowstone" } else { "minecraft:black_concrete" }
    }

    /// A window's panes: leads against the light where there is one.
    fn panes(&self, site: &Site, w: &Wall, p: [i32; 3]) -> String {
        if self.awake(site, p) { rail("minecraft:iron_bars", w) } else { self.look.glass.to_owned() }
    }

    /// A window `wide` blocks across: its panes `deep` behind the face, a
    /// sill that stands out.
    fn window(&self, site: &mut Site, w: &Wall, i: i32, y: i32, [wide, high]: [i32; 2], deep: i32) {
        let l = &self.look;
        for u in y - 1..=y + high {
            for a in -1..=wide {
                let open = (0..wide).contains(&a) && (y..y + high).contains(&u);
                for d in 0..=if self.lived.is_some() && !open { deep } else { deep + 1 } {
                    let p = w.at(i + a, u, -d);
                    if open && d == deep {
                        site.put(p, self.panes(site, w, p));
                    } else if open {
                        site.put(p, if d > deep && self.lived.is_none() { self.room(site, p) } else { "" });
                    } else if d > 0 {
                        site.put(p, if u < y { l.dressed } else { l.plaster });
                    }
                }
            }
        }
        for a in 0..wide {
            site.put(w.at(i + a, y - 1, 1), format!("{}_quarter_slab[facing={},layer=1,type=top]", l.dressed, w.out.name()));
        }
    }

    /// A door under a round arch, between two columns that carry a hood.
    fn portal(&self, site: &mut Site, w: &Wall, i: i32, y: i32, high: i32) {
        let l = &self.look;
        self.arch(site, w, i, y, 1, high - 1, 2);
        self.leaves(site, w, i, y, -1);
        if self.lived.is_some() {
            for (k, u) in (-1..=1).flat_map(|k| (0..=high).map(move |u| (k, u))) {
                site.put(w.at(i + k, y + u, -2), "");
            }
        }
        for u in 2..high - 1 {
            site.put(w.at(i, y + u, -1), l.dressed);
        }
        // Jambs in relief against the wall, and a hood that sheds the rain.
        let out = w.out.name();
        for side in [-1, 1] {
            for u in 0..high {
                let base = if u == 0 { 3 } else { 2 };
                site.put(w.at(i + side, y + u, 1), format!("{}_vertical_slab[facing={out},layer={base}]", l.dressed));
            }
        }
        for a in -1..=1 {
            site.put(w.at(i + a, y + high, 1), format!("{}_stairs[facing={},half=top,shape=straight]", l.dressed, w.out.back().name()));
        }
        if self.lit {
            site.put(w.at(i, y + high - 1, 1), LANTERN);
        }
    }

    fn leaves(&self, site: &mut Site, w: &Wall, i: i32, y: i32, d: i32) {
        for (u, half) in [(0, "lower"), (1, "upper")] {
            site.put(w.at(i, y + u, d), format!("minecraft:spruce_door[facing={},half={half},hinge=left,open=false,powered=false]", w.out.back().name()));
        }
    }

    /// Whether it has a door on a side.
    fn enters(&self, out: Dir) -> bool {
        self.lived.as_ref().is_none_or(|l| l.door && self.fronts.first() == Some(&out) && !self.arcade.contains(&out))
    }

    /// The course of moulded stone that ends a storey, in front of a wall
    /// and round its corners.
    fn cornice(&self, site: &mut Site, w: &Wall, y: i32) {
        let l = &self.look;
        for i in 0..w.width {
            site.put(w.at(i, y, 0), l.dressed);
            // (Not into the wall of a house next door.)
            site.fill(w.at(i, y, 1), format!("{}[facing={}]", l.cornice, w.out.name()));
        }
        if !self.party(w.along()) {
            site.fill(w.at(w.width, y, 1), format!("{}_quarter[facing={}]", l.cornice, w.out.name()));
        }
        if !self.party(w.along().back()) {
            site.fill(w.at(-1, y, 1), format!("{}_quarter[facing={}]", l.cornice, w.out.right().name()));
        }
    }

    /// A board that hangs at right angles to the wall.
    pub fn sign(&self, site: &mut Site, w: &Wall, i: i32, y: i32) {
        let l = &self.look;
        // (The board's edge is on the wall, its top on the end of a beam.)
        site.put(w.at(i, y, 1), format!("{}_quarter_slab[facing={},layer=1,type=bottom]", l.beam, w.out.name()));
        site.put(w.at(i, y - 1, 1), format!("carved_oak_wood_vertical_slab[facing={},layer=1]", w.along().name()));
    }

    /// Piers of dressed stone under their caps, balusters between.
    fn parapet(&self, site: &mut Site, y: i32) {
        let l = &self.look;
        for &out in &self.fronts {
            let w = self.wall(out, 0);
            let piers = bays(w.width, 1, 3, 0);
            for i in 0..w.width {
                let p = w.at(i, y, 0);
                // A low course, so that the balusters show over the cornice
                // from the street.
                site.put(p, l.dressed);
                if piers.contains(&i) {
                    site.put(w.at(i, y + 1, 0), l.dressed);
                    site.put(w.at(i, y + 2, 0), format!("{}_capital[facing=flat,type=bottom]", l.dressed));
                } else {
                    site.put(w.at(i, y + 1, 0), format!("{}[facing={},half=bottom,open=true,powered=false]", l.baluster, w.out.back().name()));
                }
            }
        }
    }

    // ---- Plaster

    fn plaster(&self, site: &mut Site, y0: i32, h: i32, inset: i32, jetty: bool) {
        let l = &self.look;
        for out in Dir::ALL {
            let w = self.wall(out, inset);
            for i in 0..w.width {
                for y in y0..y0 + h {
                    let p = w.at(i, y, 0);
                    // Bare masonry in patches, more under the sills and at
                    // the foot, where the rain runs.
                    let low = 0.10 - 0.05 * (y - y0) as f64;
                    site.put(p, if site.patch(p, 2.2, 9) > 0.55 - low { l.bare } else { l.plaster });
                }
            }
            for y in y0..y0 + h - 1 {
                if (y - y0) % 3 != 2 {
                    site.put(w.at(0, y, 0), l.dressed);
                    site.put(w.at(w.width - 1, y, 0), l.dressed);
                }
            }
        }
        for &out in &self.fronts {
            let w = self.wall(out, inset);
            let at = bays(w.width, 2, 3, 3);
            let door = at.iter().copied().min_by_key(|i| (2 * i + 1 - w.width).abs()).filter(|_| self.lived.is_some() && y0 == self.ground && self.enters(out));
            if y0 == self.ground {
                for i in 0..w.width {
                    let p = w.at(i, y0, 0);
                    site.put(p, if site.patch(p, 2.4, 11) > 0.5 { l.foot } else { l.stone });
                }
            }
            if let Some(i) = door {
                self.portal(site, &w, i, y0, (h - 2).min(4));
            }
            for i in at.into_iter().filter(|i| Some(*i) != door && !self.shut(w.at(*i, y0 + 1, 0))) {
                self.window(site, &w, i, y0 + 1, [2, h - 3], 1);
                // Its lintel, a beam let into the plaster, and its shutters
                // folded back.
                for a in -1..=2 {
                    site.put(w.at(i + a, y0 + h - 2, 0), format!("{}[axis={}]", l.log, w.along().axis()));
                }
                for y in y0 + 1..y0 + h - 2 {
                    for a in [-1, 2] {
                        site.put(w.at(i + a, y, 1), format!("oak_wood_shutters[facing={},hinge=left,toggle=1]", out.back().name()));
                    }
                }
            }
            if jetty {
                self.beam_ends(site, &w, y0 + h - 1);
            }
        }
    }

    /// The row of beam ends that carries the storey above, one block out.
    fn beam_ends(&self, site: &mut Site, w: &Wall, y: i32) {
        let l = &self.look;
        for i in -1..=w.width {
            if i.rem_euclid(2) == 0 && (0..w.width).contains(&i) {
                site.put(w.at(i, y, 1), format!("{}_stairs[facing={},half=top,shape=straight]", l.beam, w.out.back().name()));
                site.put(w.at(i, y, 2), format!("{}_eighth_slab[facing={},type=top]", l.beam, w.out.name()));
                if self.lit && self.front(w.out) && (1..w.width - 1).contains(&i) && site.chance(w.at(i, y, 1), 96) < 0.16 {
                    site.fill(w.at(i, y - 1, 1), LANTERN);
                }
            }
            if (0..w.width).contains(&i) && site.blocks.get(&w.at(i, y, 0)).is_none_or(|s| !s.contains("_log")) {
                site.put(w.at(i, y, 0), l.plaster);
            }
        }
    }

    // ---- Timber

    /// Half-timber: a sill beam, braced panels, tall framed bays with the
    /// windows between posts, panels whose braces meet in arches, a plate.
    fn timber(&self, site: &mut Site, y0: i32, h: i32, inset: i32, k: u64, jetty: bool) {
        let l = &self.look;
        let full = |axis: &str| format!("{}[axis={axis}]", l.log);
        for out in Dir::ALL {
            let w = self.wall(out, inset);
            let along = w.along().axis();
            let windows: Vec<i32> = if self.front(out) { bays(w.width, 1, 5, 3).into_iter().filter(|&i| !self.shut(w.at(i, y0 + 2, 0))).collect() } else { Vec::new() };
            // The braces of a whole bay, from post to post.
            let rows = h - 2;
            let mut posts = vec![0];
            if windows.is_empty() {
                posts.extend((5..w.width - 3).step_by(5));
            }
            posts.extend(windows.iter().copied());
            posts.push(w.width - 1);
            for i in 0..w.width {
                site.put(w.at(i, y0, 0), full(along));
                site.put(w.at(i, y0 + h - 1, 0), full(along));
                for y in y0 + 1..y0 + h - 1 {
                    site.put(w.at(i, y, 0), format!("{}_box_frame_1", l.panel));
                }
            }
            for (n, p) in posts.windows(2).enumerate() {
                let glazed = |i: i32| i32::from(windows.contains(&i));
                let (from, to) = (p[0] + 1 + glazed(p[0]), p[1] - 1 - glazed(p[1]));
                // A brace from the head of each of its posts down to the sill,
                // in the frame's own plane; where two have no room, a course
                // of saltires on the sill.
                let wide = to - from + 1;
                for row in 0..rows {
                    if wide >= 2 * rows - 1 {
                        for (i, k) in [(from + rows - 1 - row, "frame_1"), (to - rows + 1 + row, "frame_2")] {
                            site.put(w.at(i, y0 + 1 + row, 0), format!("{}_diagonal_{k}", l.panel));
                        }
                    }
                }
                if wide >= 2 * rows - 1 && (wide - 2 * rows) % 2 != 0 {
                    // (They meet on the sill.)
                    site.put(w.at(from + rows - 1, y0 + 1, 0), format!("{}_diagonal_downwards_frame", l.panel));
                } else if wide < 2 * rows - 1 && (n as u64 + k).is_multiple_of(2) {
                    for i in from..=to {
                        site.put(w.at(i, y0 + 1, 0), format!("{}_cross_frame", l.panel));
                    }
                }
            }
        }
        for out in Dir::ALL {
            let w = self.wall(out, inset);
            for y in y0 + 1..y0 + h - 1 {
                site.put(w.at(0, y, 0), full("y"));
            }
        }
        for &out in &self.fronts {
            let w = self.wall(out, inset);
            // The sill and the plate stand out, moulded.
            for i in 0..w.width {
                site.put(w.at(i, y0, 1), format!("{}_quarter_slab[facing={},layer=2,type=bottom]", l.beam, out.name()));
                if !jetty {
                    site.put(w.at(i, y0 + h - 1, 1), format!("{}_quarter_slab[facing={},layer=1,type=bottom]", l.beam, out.name()));
                }
            }
            if !self.party(w.along()) {
                site.put(w.at(w.width, y0, 1), format!("{}_eighth_slab[facing={},type=bottom]", l.beam, out.name()));
            }
            for i in bays(w.width, 1, 5, 3).into_iter().filter(|&i| !self.shut(w.at(i, y0 + 2, 0))) {
                site.put(w.at(i, y0 + 1, 0), format!("{}_cross_frame", l.panel));
                for y in y0 + 2..y0 + h - 1 {
                    site.put(w.at(i, y, -1), self.panes(site, &w, w.at(i, y, -1)));
                    site.put(w.at(i, y, -2), if self.lived.is_some() { "" } else { self.room(site, w.at(i, y, -2)) });
                    for side in [-1, 1] {
                        site.put(w.at(i + side, y, -1), l.planks.to_owned() + "s");
                    }
                    site.put(w.at(i, y, 0), "");
                    site.put(w.at(i, y, 1), format!("{}[activated=5,facing={}]", l.shutters, out.name()));
                }
                site.put(w.at(i, y0 + 1, 1), format!("{}_lintel[facing={},toggle=1,type=top]", l.beam, out.name()));
            }
        }
        // The storey above stands on this one's joists, on every side.
        if jetty {
            for out in Dir::ALL.into_iter().filter(|&d| !self.party(d)) {
                self.beam_ends(site, &self.wall(out, inset), y0 + h - 1);
            }
        }
    }

    // ---- Roof

    fn roof(&self, site: &mut Site, y0: i32, inset: i32) {
        let l = &self.look;
        // The two long sides, the eaves; the two others, the gables.
        let (eaves, gables) = match self.top {
            Top::GablesNorthSouth => ([Dir::East, Dir::West], [Dir::South, Dir::North]),
            Top::GablesEastWest => ([Dir::South, Dir::North], [Dir::East, Dir::West]),
        };
        let gable = self.wall(gables[0], inset);
        let span = gable.width;
        let rise = (span + 1) / 2;
        // The gables, framed as the storey under them, a course jettied
        // over a moulding.
        for out in gables {
            let w = self.wall(out, inset);
            for y in 0..rise {
                for i in y..span - y {
                    let edge = i == y || i == span - 1 - y;
                    let from = (i - span / 2).abs();
                    // Braces three courses high on both sides of a post, their
                    // heads on it, in the frame's own plane.
                    let kind = if from % 4 > 0 && y % 4 == 3 - from % 4 && !(self.front(out) && from < 4) { if i < span / 2 { "diagonal_frame_2" } else { "diagonal_frame_1" } } else { "box_frame_1" };
                    site.put(w.at(i, y0 + y, 0), if y % 4 == 3 || edge { format!("{}[axis={}]", l.log, w.along().axis()) } else { format!("{}_{kind}", l.panel) });
                    if y % 4 == 3 && self.front(out) && !edge {
                        site.put(w.at(i, y0 + y, 1), format!("{}_quarter_slab[facing={},layer=2,type=bottom]", l.beam, out.name()));
                    }
                }
            }
            if self.front(out) {
                for (y, i) in [(1, span / 2 - 2), (1, span / 2 + 2), (5, span / 2)] {
                    if i > y + 1 && i < span - 2 - y {
                        for u in y..y + 2 {
                            site.put(w.at(i, y0 + u, 0), pane(&w));
                            site.put(w.at(i, y0 + u, -1), if self.awake(site, w.at(i, y0 + u, -1)) { "minecraft:glowstone" } else { "minecraft:black_stained_glass" });
                            site.put(w.at(i, y0 + u, 1), format!("{}[activated=5,facing={}]", l.shutters, out.name()));
                        }
                    }
                }
            }
        }
        // The slopes: tiles a block past the eaves and the gables.
        let long = self.wall(eaves[0], inset).width;
        for out in eaves {
            let w = self.wall(out, inset);
            let toward = w.out.back().name();
            for k in -1..rise {
                for i in -1..=long {
                    if k == -1 && self.party(out) || i == -1 && self.party(w.along().back()) || i == long && self.party(w.along()) {
                        continue;
                    }
                    let p = w.at(i, y0 + k, -k);
                    let ridge = 2 * k + 1 == span;
                    let tiles = if site.patch(p, 3.0, 3) > 0.62 { l.mended } else { l.roof };
                    let tile = if ridge { ridge_of(tiles) } else { format!("{tiles}_stairs[facing={toward},half=bottom,shape=straight]") };
                    // Past its own walls a roof stops at its neighbour's.
                    if i == -1 || i == long || k == -1 { site.fill(p, tile) } else { site.put(p, tile) }
                    if (0..long).contains(&i) && k >= 0 && 2 * k + 3 <= span && k < rise - 1 {
                        // (Two deep: each course of boards lies on the last.)
                        for d in 1..=2 {
                            site.fill(w.at(i, y0 + k, -k - d), l.planks.to_owned() + "s");
                        }
                    }
                }
            }
            // The rafters' feet under the eaves.
            for i in (0..long).step_by(2) {
                if self.party(out) || site.blocks.get(&w.at(i, y0 - 2, 0)).is_none_or(|s| s.contains("glass") || s.contains("arch")) {
                    continue;
                }
                site.fill(w.at(i, y0 - 2, 1), format!("wooden_fancy_corbel[facing={},toggle=1]", out.name()));
            }
            if self.front(out) {
                for i in bays(long, 3, 3, 3).into_iter().take(self.dormers.max(0) as usize) {
                    dormer(l, site, &w, i, y0, rise);
                }
            }
        }
        // A bargeboard under the edge of the tiles, on the gable's frame.
        for out in eaves {
            let w = self.wall(out, inset);
            for k in 0..rise {
                for (i, end) in [(-1, 0), (long, long - 1)] {
                    if !self.party(if i < 0 { w.along().back() } else { w.along() }) && 2 * k + 1 != span && site.blocks.get(&w.at(end, y0 + k, -k - 1)).is_some_and(|s| !s.contains("tiles") && !s.contains("thatch")) {
                        site.fill(w.at(i, y0 + k, -k - 1), format!("{}_stairs[facing={},half=top,shape=straight]", l.beam, out.name()));
                    }
                }
            }
        }
        // A chimney through the ridge's back slope.
        let c = self.wall(eaves[0], inset);
        for y in y0 + 1..y0 + rise + 1 {
            for (a, b) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                site.put(c.at(long / 4 + a, y, -(rise / 2) - b), l.worn);
            }
        }
        for (a, b) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            site.put(c.at(long / 4 + a, y0 + rise + 1, -(rise / 2) - b), format!("{}_slab[layers=3,type=bottom]", l.dressed));
        }
    }
}

impl Wall {
    /// A climbing plant from the ground up, thinner the higher it goes: a
    /// mass of leaves, and shoots round it.
    pub fn climb(&self, site: &mut Site, plant: &str, i: i32, y0: i32, high: i32, wide: i32) {
        let leaves = if plant.contains("ivy") { "holly_leaves" } else { "wisteria_leaves" };
        for a in i - wide..=i + wide {
            for y in y0..y0 + high {
                let p = self.at(a, y, 1);
                let edge = (a - i).abs() as f64 / (wide + 1) as f64 + (y - y0) as f64 / high as f64;
                let whole = site.blocks.get(&self.at(a, y, 0)).is_some_and(|s| !["pane", "arch", "slab", "fence", "stairs", "log"].iter().any(|k| s.contains(k)));
                if !whole || site.blocks.contains_key(&p) {
                    continue;
                }
                // Dense at its heart, a few shoots at its edge.
                let dense = site.patch(p, 2.2, 60) * 0.9 + 0.75 - edge;
                if dense > 0.62 {
                    site.put(p, format!("{leaves}[distance=1,persistent=true]"));
                } else if dense > 0.42 + site.chance(p, 61) * 0.3 {
                    let side = |d: Dir| if d == self.out.back() { "true" } else { "false" };
                    let up = site.chance(p, 62) < 0.5;
                    site.put(p, format!("{plant}[east={},north={},south={},up={up},west={}]", side(Dir::East), side(Dir::North), side(Dir::South), side(Dir::West)));
                }
            }
        }
    }
}

/// A dormer three wide on a slope, its front over the second course: only
/// where the roof goes up past its top.
pub(super) fn dormer(l: &Look, site: &mut Site, w: &Wall, i: i32, y0: i32, rise: i32) {
    if rise < 5 {
        return;
    }
    let (right, left) = (w.along(), w.along().back());
    let at = |a: i32, y: i32, d: i32| w.at(i + a, y0 + y, d);
    for y in 1..=3 {
        for d in 1..(y + 1).min(rise) {
            for a in 0..3 {
                let s = if a == 1 && d == 1 && y < 3 { pane(w) } else if d == 1 { format!("{}_{}", l.panel, if a == 0 { "diagonal_upwards_frame" } else if a == 2 { "diagonal_downwards_frame" } else { "box_frame_2" }) } else if a == 1 { "minecraft:black_stained_glass".into() } else { l.planks.to_owned() + "s" };
                site.put(at(a, y, -d), s);
            }
        }
    }
    for d in 0..rise - 2 {
        for (a, y, facing) in [(-1, 3, right), (0, 4, right), (3, 3, left), (2, 4, left)] {
            if d < y {
                site.put(at(a, y, -d), format!("{}_stairs[facing={},half=bottom,shape=straight]", l.roof, facing.name()));
            }
        }
        if d < 5 {
            site.put(at(1, 5, -d), ridge_of(l.roof));
            if d < 4 {
                site.put(at(1, 4, -d), l.log.to_owned() + "[axis=" + w.out.axis() + "]");
            }
        }
    }
}

/// The course laid along a ridge of `tiles`, a quarter of a block high.
pub(super) fn ridge_of(tiles: &str) -> String {
    format!("{tiles}_slab[{}=2,type=bottom]", if tiles.contains("thatch") { "layers" } else { "layer" })
}

/// A lantern that hangs from what is over it.
pub(super) const LANTERN: &str = "minecraft:lantern[hanging=true,waterlogged=false]";

/// Leaded panes across a wall's opening.
pub(super) fn pane(w: &Wall) -> String {
    rail("minecraft:glass_pane", w)
}

/// A pane or a fence joined along a wall.
pub fn rail(of: &str, w: &Wall) -> String {
    let (x, z) = if w.along().axis() == "x" { ("true", "false") } else { ("false", "true") };
    format!("{of}[east={x},north={z},south={z},waterlogged=false,west={x}]")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nothing gets under the tiles from outside, not even between two
    /// blocks that touch by an edge.
    #[test]
    fn no_roof_has_a_hole() {
        for (n, top) in [Top::GablesNorthSouth, Top::GablesEastWest].into_iter().enumerate() {
            for (w, l) in [(10, 13), (11, 14), (13, 19), (16, 15), (17, 16), (19, 17)] {
                let house = House { corner: [0, 0], size: [w, l], ground: 0, storeys: vec![(Storey::Timber, 6)], top, look: crate::facade::street::ochre(), arcade: vec![], fronts: vec![Dir::South, Dir::West], dormers: 2, lit: true, lived: None };
                let mut site = Site { seed: n as u64, ..Site::default() };
                house.build(&mut site, &|_| 0);
                let solid = |p: [i32; 3]| site.blocks.contains_key(&p);
                let (lo, hi) = ([-4, 5, -4], [w + 4, 30, l + 4]);
                let mut seen = std::collections::BTreeSet::from([[-4, 29, -4]]);
                let mut next = vec![[-4, 29, -4]];
                while let Some(p) = next.pop() {
                    for x in -1..=1 {
                        for y in -1..=1i32 {
                            for z in -1..=1i32 {
                                let q = [p[0] + x, p[1] + y, p[2] + z];
                                if i32::abs(x) + y.abs() + z.abs() <= 2 && (0..3).all(|a| (lo[a]..=hi[a]).contains(&q[a])) && !solid(q) && seen.insert(q) {
                                    next.push(q);
                                }
                            }
                        }
                    }
                }
                let across = |x: i32, z: i32| if matches!(top, Top::GablesNorthSouth) { (x + 1).min(w - x) } else { (z + 1).min(l - z) };
                let holes: Vec<_> = seen.iter().filter(|p| (1..w - 1).contains(&p[0]) && (1..l - 1).contains(&p[2]) && p[1] >= 6 && p[1] - 6 < across(p[0], p[2]) - 1).collect();
                assert!(holes.is_empty(), "{w}x{l}: {} open, {:?}", holes.len(), &holes[..holes.len().min(8)]);
            }
        }
    }
}
