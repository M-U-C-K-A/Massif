//! Houses of cells in the desert style: walls of mud under flat roofs, each
//! one a terrace behind its parapet for the rooms beside it; blind walls
//! below, lattices above; shades of dark slats and cloth over what is open.

use super::cells::{Bay, Cells, Columns, Kind, outline};
use super::desert::{BEAM, BROWN, CLOTHS, DARK, Earth, OCHRE, RED, ROSE, SAND, SIENNA, WHITE, arch, beam, door, palm, post, shade, sheet, slab, strip, stub, thing, walled};
use super::{Dir, Site, Wall};
use std::collections::BTreeMap;

impl Cells {
    /// One of `n`, for the use `k`, by the house's seed.
    fn draw(&self, k: u64, n: u64) -> u64 {
        (Site { seed: self.seed, ..Site::default() }.chance([0; 3], 560 + k) * n as f64) as u64 % n
    }

    fn earth(&self) -> Earth {
        if self.rule > 0 {
            return self.mud_of();
        }
        [BROWN, WHITE, SAND, RED, OCHRE, SIENNA, WHITE, ROSE][(self.seed % 8) as usize]
    }

    fn beams(&self) -> &'static str {
        if self.wealth >= 1.75 || self.draw(0, 2) == 0 { DARK } else { BEAM }
    }

    pub(super) fn of_mud(&self) -> BTreeMap<[i32; 3], String> {
        let mut site = Site { seed: self.seed, ..Site::default() };
        let highest = self.at.keys().map(|c| c[1]).max().unwrap();
        let ch = self.size[1];
        for f in 0..=highest {
            for [x, z] in self.rooms(f) {
                site.fill([x, f * ch, z], if f > 0 { "minecraft:jungle_planks" } else { "irregular_sandstone_tiles" });
            }
            for w in outline(&self.rooms(f)) {
                self.mud_wall(&mut site, &w, f);
            }
        }
        for f in 1..=highest + 1 {
            self.deck(&mut site, f);
        }
        for f in 0..=highest {
            for w in outline(&self.rooms(f)) {
                self.mud_openings(&mut site, &w, f);
            }
            self.mud_open_cells(&mut site, f);
        }
        for w in outline(&self.rooms(0)) {
            self.foot(&mut site, &w);
        }
        self.furnish(&mut site);
        for f in 1..=highest + 1 {
            self.on_the_roof(&mut site, f);
        }
        site.blocks
    }

    /// The columns of the flat roofs at the foot of storey `f`, over the
    /// rooms and the passages of the one below: terraces all.
    pub(super) fn decks(&self, f: i32) -> Columns {
        let [px, pz] = self.pitch();
        let over = |c: &[i32; 3]| matches!(self.kind([c[0], f, c[2]]), None | Some(Kind::Terrace | Kind::Garden));
        let roofs = self.at.iter().filter(|(c, u)| c[1] == f - 1 && matches!(u.kind, Kind::Room | Kind::Arch) && over(c)).map(|(c, _)| *c);
        let own = self.at.iter().filter(|(c, u)| c[1] == f && u.kind == Kind::Terrace).map(|(c, _)| *c);
        let rooms = self.rooms(f);
        roofs.chain(own).flat_map(|c| (0..=px).flat_map(move |x| (0..=pz).map(move |z| [c[0] * px + x, c[2] * pz + z]))).filter(|p| !rooms.contains(p)).collect()
    }

    fn mud(&self, site: &Site, p: [i32; 3], asked: u8) -> &'static str {
        let e = self.earth();
        match asked {
            1 => return e.lime,
            3 => return e.foot,
            _ => {}
        }
        let n = site.patch(p, 3.0, 530) + (site.chance(p, 531) - 0.5) * 0.16;
        if p[1] < 3 && n > 0.76 + 0.07 * p[1] as f64 {
            e.foot
        } else if site.patch([p[0], p[1] * 2, p[2]], 4.5, 532) > 0.6 {
            e.worn
        } else {
            e.wall
        }
    }

    fn mud_wall(&self, site: &mut Site, w: &Wall, f: i32) {
        let (_, bays) = self.bays(w, f);
        for i in 0..w.width {
            let cell = bays.iter().min_by_key(|b| (b.from - i).max(i - b.to)).map_or([0; 3], |b| b.cell);
            let asked = self.at.get(&cell).map_or(0, |u| u.wall);
            for r in 0..self.size[1] {
                let p = w.at(i, f * self.size[1] + r, 0);
                site.put(p, self.mud(site, p, asked));
            }
        }
    }

    /// The flat roofs at the foot of storey `f`, their parapets, the ends of
    /// their beams.
    fn deck(&self, site: &mut Site, f: i32) {
        let e = self.earth();
        let deck = self.decks(f);
        let rooms = self.rooms(f);
        let y = f * self.size[1];
        for &[x, z] in &deck {
            site.put([x, y, z], if site.patch([x, 7, z], 3.0, 533) > 0.56 { e.worn } else { e.roof });
        }
        let all: Columns = deck.union(&rooms).copied().collect();
        let coped = self.wealth >= 1.75 && self.draw(1, 2) == 0;
        for w in outline(&all) {
            // The beams of the roof come through its wall in a row, or not at
            // all; a gutter throws the rain clear.
            let row = self.draw(2, 3) > 0 && (1..w.width - 1).all(|i| !site.blocks.contains_key(&w.at(i, y, 1)));
            for i in 0..w.width {
                let p = w.at(i, y, 0);
                if !deck.contains(&[p[0], p[2]]) {
                    continue;
                }
                site.put(p, self.mud(site, p, 0));
                let up = w.at(i, y + 1, 0);
                site.put(up, self.mud(site, up, 0));
                let cap = w.at(i, y + 2, 0);
                let end = i == 0 || i == w.width - 1;
                if coped {
                    site.fill(cap, slab("rustic_spruce_wood_plank", 2, "bottom"));
                } else if end && self.wealth >= 1.75 {
                    site.put(cap, e.wall);
                } else {
                    site.fill(cap, slab(e.wall, 2 + 2 * i32::from(site.patch(cap, 2.6, 543) > 0.62), "bottom"));
                }
                if row && !end {
                    site.fill(w.at(i, y, 1), stub(self.beams(), w.out));
                }
            }
            let i = 1 + (site.chance(w.at(0, y, 0), 544) * (w.width - 2) as f64) as i32;
            let p = w.at(i, y + 1, 0);
            if w.width > 4 && deck.contains(&[p[0], p[2]]) && (1..=2).all(|d| !site.blocks.contains_key(&w.at(i, y + 1, d))) {
                site.put(w.at(i, y + 1, 1), format!("{}_horizontal[activated=1,facing={},type=bottom]", self.beams(), w.out.name()));
            }
        }
    }

    fn mud_openings(&self, site: &mut Site, w: &Wall, f: i32) {
        let e = self.earth();
        let y0 = f * self.size[1];
        let (_, bays) = self.bays(w, f);
        let decks = self.decks(f);
        for b in &bays {
            let u = self.at.get(&b.cell).copied().unwrap_or_default();
            let i = *b.middle().start();
            // A door to the roof beside it, one a room, or the house's own.
            let to_roof = |d: Dir| {
                let [px, pz] = self.pitch();
                let [x, z] = [(b.cell[0] * px * 2 + px) / 2 + d.step()[0] * px, (b.cell[2] * pz * 2 + pz) / 2 + d.step()[1] * pz];
                decks.contains(&[x, z]) && self.kind([b.cell[0] + d.step()[0], f, b.cell[2] + d.step()[1]]).is_none_or(|k| k != Kind::Room)
            };
            let first = Dir::ALL.into_iter().find(|&d| to_roof(d)) == Some(w.out);
            if f == 0 && self.door(w, b) {
                self.gate(site, w, i, y0);
            } else if f > 0 && first {
                for u in 1..=2 {
                    site.put(w.at(i, y0 + u, 0), door("simple_worn_wooden_door", w.out.back(), if u == 1 { "lower" } else { "upper" }, "left"));
                }
                self.lintel(site, w, i, i, y0 + 3);
            } else if u.windows == 1 || b.wide() < 3 && f == 0 {
            } else if f == 0 && u.windows != 3 {
                // Blind to the lane but for a small light under the ceiling.
                if (u.windows == 2 || site.chance(w.at(i, y0, 0), 548) < 0.55) && Cells::free(site, w, i, y0 + 3) {
                    site.put(w.at(i, y0 + 3, 0), format!("{}_small_window[down=false,up=false,waterlogged=false]", e.arch));
                }
            } else if b.middle().all(|i| (1..=4).all(|r| Cells::free(site, w, i, y0 + r))) {
                self.lattice(site, w, b, y0 + if u.windows == 3 { 1 } else { 2 }, y0 + 3);
            }
        }
    }

    /// Whether the wall is whole at a place and nothing stands before it.
    fn free(site: &Site, w: &Wall, i: i32, y: i32) -> bool {
        site.blocks.get(&w.at(i, y, 0)).is_some_and(|s| walled(s)) && !site.blocks.contains_key(&w.at(i, y, 1))
    }

    /// A beam over an opening from `a` to `b`, that rests on the wall on
    /// either side.
    fn lintel(&self, site: &mut Site, w: &Wall, a: i32, b: i32, y: i32) {
        if (a - 1..=b + 1).all(|i| Cells::free(site, w, i, y)) {
            for i in a - 1..=b + 1 {
                site.put(w.at(i, y, 1), format!("{}_quarter_slab[facing={},layer=1,type=bottom,waterlogged=false]", self.beams(), w.out.name()));
            }
        }
    }

    fn lattice(&self, site: &mut Site, w: &Wall, b: &Bay, low: i32, high: i32) {
        let (e, out) = (self.earth(), w.out.name());
        let (a, z) = (*b.middle().start(), *b.middle().end());
        // Some have a band of lime round them.
        if site.chance(w.at(a, 0, 0), 545) < 0.3 {
            for i in a - 1..=z + 1 {
                for y in low - 1..=high + 1 {
                    if Cells::free(site, w, i, y) {
                        site.put(w.at(i, y, 0), e.lime);
                    }
                }
            }
        }
        self.lintel(site, w, a, z, high + 1);
        for i in a..=z {
            for y in low..=high {
                site.put(w.at(i, y, 0), format!("oak_wood_trellis[facing={out}]"));
            }
            if low - 1 > high - 3 {
                site.fill(w.at(i, low - 1, 1), format!("{}_quarter_slab[facing={out},layer=1,type=top,waterlogged=false]", self.beams()));
            }
        }
        if a == z && self.wealth >= 1.75 && [-1, 1].iter().all(|k| (low..=high).all(|y| Cells::free(site, w, a + k, y))) {
            for (k, hinge) in [(-1, "right"), (1, "left")] {
                for y in low..=high {
                    site.put(w.at(a + k, y, 1), format!("spruce_wood_panel_shutters[facing={},hinge={hinge},toggle=1,waterlogged=false]", w.out.back().name()));
                }
            }
        }
    }

    /// The door on the lane, deep in the wall under a pointed arch, framed
    /// in dark wood where its owner can pay.
    fn gate(&self, site: &mut Site, w: &Wall, i: i32, y0: i32) {
        let e = self.earth();
        for u in 1..=2 {
            let half = if u == 1 { "lower" } else { "upper" };
            site.put(w.at(i, y0 + u, 0), "");
            site.put(w.at(i, y0 + u, -1), door("fancy_oak_door", w.out.back(), half, "left"));
        }
        arch(site, e.arch, w, i, y0 + 3, 1, 0);
        for a in [-1, 1] {
            for u in 1..=3 {
                site.fill(w.at(i + a, y0 + u, -1), e.wall);
            }
        }
        site.fill(w.at(i, y0 + 3, -1), e.wall);
        if self.wealth >= 1.75 {
            for u in 1..=3 {
                for a in [-1, 1] {
                    site.fill(w.at(i + a, y0 + u, 1), sheet(DARK, w.out, 1));
                }
            }
            if self.size[1] > 4 {
                for a in -1..=1 {
                    site.fill(w.at(i + a, y0 + 4, 1), sheet(DARK, w.out, 1));
                }
            }
        }
        for a in -1..=1 {
            site.put(w.at(i + a, y0, 1), slab("tan_sandstone_cobble", 4, "bottom"));
        }
        if i + 2 < w.width && !site.blocks.contains_key(&w.at(i + 2, y0 + 3, 1)) {
            site.put(w.at(i + 2, y0 + 3, 1), format!("copper_candle_lantern[facing={},light=3,toggle=2,waterlogged=false]", w.out.name()));
        }
    }

    /// The foot of the walls is thicker: sheets of mud against them.
    fn foot(&self, site: &mut Site, w: &Wall) {
        let e = self.earth();
        for i in 0..w.width {
            for y in 0..3 {
                let of = site.blocks.get(&w.at(i, y, 0)).and_then(|s| [e.wall, e.worn, e.foot].into_iter().find(|k| s.strip_prefix("conquest:") == Some(*k)));
                if let Some(of) = of {
                    site.fill(w.at(i, y, 1), sheet(of, w.out, if y == 0 { 2 } else { 1 }));
                }
            }
        }
        for y in 0..3 {
            for (i, q, d) in [(-1, 0, w.out.right()), (w.width, w.width - 1, w.out)] {
                let thick = |p: [i32; 3]| site.blocks.get(&p).filter(|s| s.contains("_vertical_slab[") && !s.contains(DARK)).and_then(|s| s.split("layer=").nth(1)).and_then(|s| s[..1].parse::<i32>().ok());
                if let (Some(a), Some(b)) = (thick(w.at(q, y, 1)), thick(w.at(i, y, 0))) {
                    site.fill(w.at(i, y, 1), format!("{}_vertical_quarter[facing={},layer={},waterlogged=false]", e.wall, d.name(), a.min(b)));
                }
            }
        }
    }

    fn mud_open_cells(&self, site: &mut Site, f: i32) {
        let e = self.earth();
        let ch = self.size[1];
        let y0 = f * ch;
        let [px, pz] = self.pitch();
        let rooms = self.rooms(f);
        // A shade: a post at each corner, beams between, slats or cloth.
        let canopy = self.columns(f, |k| k == Kind::Canopy);
        let above = self.columns(f + 1, |_| true);
        for w in outline(&canopy) {
            for i in 0..w.width {
                let p = w.at(i, 0, 0);
                if rooms.contains(&[p[0], p[2]]) {
                    continue;
                }
                if p[0].rem_euclid(px) == 0 && p[2].rem_euclid(pz) == 0 {
                    for r in 1..ch {
                        site.put([p[0], y0 + r, p[2]], post(self.beams(), 2));
                    }
                } else if !site.blocks.get(&[p[0], y0 + ch - 1, p[2]]).is_some_and(|s| s.contains("pillar")) {
                    site.put([p[0], y0 + ch - 1, p[2]], beam(self.beams(), w.along()));
                }
            }
        }
        let cloth = (self.draw(3, 2) == 0).then(|| CLOTHS[self.draw(4, 5) as usize]);
        for &[x, z] in &canopy {
            site.fill([x, y0, z], if f == 0 { "irregular_sandstone_tiles" } else { "minecraft:jungle_planks" });
            if above.contains(&[x, z]) {
                site.fill([x, y0 + ch, z], e.roof);
            } else if !rooms.contains(&[x, z]) {
                match cloth {
                    Some(c) => site.fill([x, y0 + ch, z], slab(strip(c, x), 1, "bottom")),
                    None if x.rem_euclid(px) % 2 == 0 => site.fill([x, y0 + ch, z], format!("{}_horizontal[activated=1,facing=south,type=bottom]", self.beams())),
                    None => {}
                }
            }
        }
        // A passage: walls with an arch in each side that is open.
        let passage = self.columns(f, |k| k == Kind::Arch);
        for &[x, z] in &passage {
            site.fill([x, y0, z], "irregular_sandstone_tiles");
            if self.decks(f + 1).contains(&[x, z]) || self.rooms(f + 1).contains(&[x, z]) {
                continue;
            }
            site.fill([x, y0 + ch, z], e.roof);
        }
        for w in outline(&passage) {
            let pitch = if w.along().axis() == "x" { px } else { pz };
            for i in 0..w.width {
                let p = w.at(i, 0, 0);
                if rooms.contains(&[p[0], p[2]]) {
                    continue;
                }
                for r in 1..ch {
                    let q = [p[0], y0 + r, p[2]];
                    site.put(q, self.mud(site, q, 0));
                }
            }
            for k in 0..w.width / pitch {
                let open = (pitch - 1).min(3);
                let from = k * pitch + 1 + (pitch - 1 - open) / 2;
                let p = w.at(from, 0, 0);
                if rooms.contains(&[p[0], p[2]]) {
                    continue;
                }
                for i in from..from + open {
                    for r in 1..ch - 2 {
                        site.put(w.at(i, y0 + r, 0), "");
                    }
                }
                arch(site, e.arch, &w, from, y0 + ch - 2, open, 0);
            }
        }
        // A yard: beaten earth behind a low wall, a palm, jars.
        let yard = self.columns(f, |k| k == Kind::Garden);
        let edge: Columns = outline(&yard).iter().flat_map(|w| (0..w.width).map(|i| { let p = w.at(i, 0, 0); [p[0], p[2]] }).collect::<Vec<_>>()).collect();
        let north = yard.iter().map(|p| p[1]).min().unwrap_or(0);
        for &[x, z] in yard.iter().filter(|p| !rooms.contains(*p) && !canopy.contains(*p) && !passage.contains(*p)) {
            site.fill([x, y0, z], if site.patch([x, 0, z], 3.0, 535) > 0.6 { "light_cracked_dirt" } else { "fine_yellow_dirt" });
            if edge.contains(&[x, z]) {
                if !(z == north && x.rem_euclid(px) == px / 2) {
                    let p = [x, y0 + 1, z];
                    site.put(p, self.mud(site, p, 0));
                    site.fill([x, y0 + 2, z], slab(e.wall, 2 + 2 * i32::from(site.patch(p, 2.6, 543) > 0.6), "bottom"));
                }
            } else if site.chance([x, 1, z], 403) < 0.14 && z > north + 1 {
                let what = ["large_amphora", "clay_pot", "desert_shrub[layers=8,waterlogged=false]", "terracotta_urn"][(site.chance([x, 2, z], 404) * 4.0) as usize % 4];
                site.fill([x, y0 + 1, z], if what.contains('[') { what.to_owned() } else { thing(what, Dir::North) });
            }
        }
        for (c, _) in self.at.iter().filter(|(c, u)| c[1] == f && u.kind == Kind::Garden && !self.at.contains_key(&[c[0], f + 1, c[2]])) {
            if site.chance(*c, 405) < 0.6 {
                let at = [c[0] * px + px / 2, y0 + 1, c[2] * pz + pz / 2];
                site.put(at, "");
                palm(site, at, 6 + (site.chance(*c, 406) * 4.0) as i32);
            }
        }
    }

    /// What people keep on their roofs: a shade, jars, a rug to sit on.
    fn on_the_roof(&self, site: &mut Site, f: i32) {
        let [px, pz] = self.pitch();
        let y = f * self.size[1] + 1;
        let decks = self.decks(f);
        let of: Vec<[i32; 3]> = self.at.keys().filter(|c| c[1] == f - 1 || c[1] == f).map(|c| [c[0], f, c[2]]).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        for c in of {
            let [x0, z0] = [c[0] * px + 1, c[2] * pz + 1];
            let open = |site: &Site, r: [i32; 4]| (r[0]..=r[2]).all(|x| (r[1]..=r[3]).all(|z| decks.contains(&[x, z]) && (0..4).all(|u| !site.blocks.contains_key(&[x, y + u, z]))));
            let mut r = [x0, z0, x0 + px - 2, z0 + pz - 2];
            if !open(site, r) {
                continue;
            }
            // (Over two small cells rather than one.)
            for (k, by) in [(2, px), (3, pz)] {
                let mut more = r;
                more[k] += by;
                if (r[2] - r[0]).max(r[3] - r[1]) < 4 && open(site, more) {
                    r = more;
                }
            }
            // (Never before a door.)
            let near = (r[0] - 1..=r[2] + 1).any(|x| (r[1] - 1..=r[3] + 1).any(|z| site.blocks.get(&[x, y, z]).is_some_and(|s| s.contains("door"))));
            let k = site.chance(c, 407);
            if k < 0.4 && !near && (r[2] - r[0]).max(r[3] - r[1]) > 3 && (r[2] - r[0]).min(r[3] - r[1]) > 1 {
                shade(site, r, y, self.beams(), (k < 0.25).then(|| CLOTHS[(site.chance(c, 408) * 5.0) as usize % 5]));
            } else if k < 0.85 {
                site.put([r[0], y, r[3]], thing(["large_amphora", "large_clay_pot", "tall_woven_basket", "clay_pot"][(site.chance(c, 409) * 4.0) as usize % 4], Dir::South));
            }
        }
    }
}
