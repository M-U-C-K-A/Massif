//! The ways up inside a house drawn by its town's rules: a flight of steps
//! along a wall where the room is long enough for one, a ladder on a wall
//! where it is not. The floor over it is opened, with a rail round the
//! hole, and what stood in the way is taken out of it.

use super::cells::{Cells, Kind};
use super::{Dir, Site};
use std::collections::{BTreeMap, BTreeSet};

type Blocks = BTreeMap<[i32; 3], String>;

/// What stands in a room and can stand elsewhere.
fn light(s: &str) -> bool {
    ["bed[", "barrel", "furnace", "crafting_table", "lantern", "lamp", "basket", "urn", "cushion", "stool"].iter().any(|k| s.contains(k)) && !s.contains("wall")
}

/// A way up looked at: its first and last columns to stand on, what it lays
/// and what it takes away.
struct Climb {
    from: [i32; 2],
    to: [i32; 2],
    lays: Vec<([i32; 3], String)>,
    clears: Vec<[i32; 3]>,
    score: i32,
}

impl Cells {
    /// A way from each storey to the next.
    pub(super) fn climbs(&self, site: &mut Site) {
        let ch = self.size[1];
        let top = self.at.iter().filter(|(_, u)| u.kind == Kind::Room).map(|(c, _)| c[1]).max().unwrap_or(0);
        if top == 0 || ch < 4 {
            return;
        }
        self.unscreen(site, top);
        // The ground is entered from before the house.
        let reached = self.reach(site, 0, [-2, -2]);
        if let Some((blocks, _)) = self.climb(site, 0, top, &reached, &BTreeSet::new()) {
            site.blocks = blocks;
        }
    }

    /// The house with its ways up from storey `f`, and how many: `held` is
    /// where the way up to it arrives. Of a few ways, the first that leaves
    /// room for those over it.
    fn climb(&self, site: &Site, f: i32, top: i32, reached: &BTreeSet<[i32; 2]>, held: &BTreeSet<[i32; 2]>) -> Option<(Blocks, i32)> {
        let ch = self.size[1];
        // The rooms, by their cells, some column of which is one of these.
        let [px, pz] = self.pitch();
        let rooms = |of: &BTreeSet<[i32; 2]>| -> BTreeSet<[i32; 2]> { of.iter().filter(|c| c[0].rem_euclid(px) > 0 && c[1].rem_euclid(pz) > 0).map(|c| [c[0].div_euclid(px), c[1].div_euclid(pz)]).collect() };
        let mut ways = Vec::new();
        for mut some in [self.flights(site, f, reached, held), self.ladders(site, f, reached, held)] {
            some.sort_by_key(|c| std::cmp::Reverse(c.score));
            some.truncate(80);
            ways.extend(some);
        }
        let mut best: Option<(Blocks, i32)> = None;
        let mut tried = 0;
        for way in ways {
            let mut to = Site { seed: site.seed, blocks: site.blocks.clone() };
            for p in &way.clears {
                to.blocks.remove(p);
            }
            for (p, s) in &way.lays {
                to.put(*p, s.as_str());
            }
            // Nothing under it is cut off, and it leads to a room.
            let under = self.reach(&to, f, if f == 0 { [-2, -2] } else { way.from });
            let over = self.reach(&to, f + 1, way.to);
            let lost = reached.iter().filter(|c| !under.contains(*c)).count();
            if !under.contains(&way.from) || over.len() < 6 || lost > ch as usize + 3 || !rooms(reached).is_subset(&rooms(&under)) || !held.is_subset(&under) {
                continue;
            }
            let (blocks, n) = if f + 1 < top { self.climb(&to, f + 1, top, &over, &BTreeSet::from([way.to])).unwrap_or((to.blocks, 0)) } else { (to.blocks, 0) };
            if best.as_ref().is_none_or(|b| n + 1 > b.1) {
                best = Some((blocks, n + 1));
            }
            tried += 1;
            if tried == 12 || best.as_ref().is_some_and(|b| b.1 == top - f) {
                break;
            }
        }
        best
    }

    /// The upper storeys of a town house of the Japanese are each one room:
    /// the screens that close the view behind their windows would cut them in
    /// closets no one gets into. Those right behind a window stay.
    fn unscreen(&self, site: &mut Site, top: i32) {
        // (A large house has none, and its storeys are higher: what is there
        // is the beams its lamps hang from.)
        if self.has(super::homes::VERANDA) {
            return;
        }
        let (ch, [w, d], b) = (self.size[1], self.across(), self.bounds());
        for f in (1..=top).filter(|f| self.style == 2 && (b[0]..=b[2]).all(|x| (b[1]..=b[3]).all(|z| self.at.contains_key(&[x, *f, z])))) {
            for (x, z) in (2..w - 2).flat_map(|x| (2..d - 2).map(move |z| (x, z))) {
                for y in f * ch + 1..f * ch + 3 {
                    if site.blocks.get(&[x, y, z]).is_some_and(|s| !light(s)) {
                        site.blocks.remove(&[x, y, z]);
                    }
                }
            }
        }
    }

    /// Whether column `c` is under the rooms of storey `f`.
    fn roomed(&self, f: i32, c: [i32; 2]) -> bool {
        let ([px, pz], b) = (self.pitch(), self.bounds());
        self.at.get(&[c[0].div_euclid(px) + b[0], f, c[1].div_euclid(pz) + b[1]]).is_some_and(|u| u.kind == Kind::Room) && c[0] > 0 && c[1] > 0
    }

    /// The columns one walks to on storey `f` from `from`.
    fn reach(&self, site: &Site, f: i32, from: [i32; 2]) -> BTreeSet<[i32; 2]> {
        let (y, [w, d]) = (f * self.size[1], self.across());
        let through = |s: &String| ["door", "_cover", "carpet", "layers=", "curtain", "horizontal_spruce_wood_railing", "ladder"].iter().any(|k| s.contains(k));
        let stands = |c: [i32; 2]| (1..3).all(|u| site.blocks.get(&[c[0], y + u, c[1]]).is_none_or(through)) && (f == 0 || site.blocks.get(&[c[0], y, c[1]]).is_some_and(|s| !s.contains("ladder")));
        let mut open = vec![from];
        let mut seen: BTreeSet<[i32; 2]> = open.iter().copied().filter(|c| stands(*c)).collect();
        open.retain(|c| seen.contains(c));
        while let Some(c) = open.pop() {
            for s in Dir::ALL.map(Dir::step) {
                let q = [c[0] + s[0], c[1] + s[1]];
                if (-2..w + 2).contains(&q[0]) && (-2..d + 2).contains(&q[1]) && !seen.contains(&q) && stands(q) {
                    seen.insert(q);
                    open.push(q);
                }
            }
        }
        seen
    }

    /// A wall whole enough to lean on: its face is flat and full.
    fn leans(site: &Site, p: [i32; 3]) -> bool {
        site.blocks.get(&p).is_some_and(|s| !light(s) && !s.contains("shoji") && s.split_once('[').is_none_or(|(_, rest)| rest.starts_with("axis=")))
    }

    /// The rail round the hole of a way up in the floor at `y`, but on the
    /// sides that are walls and before `to`.
    fn rail(site: &Site, y: i32, hole: &[[i32; 2]], keep: &[[i32; 2]], clears: &mut Vec<[i32; 3]>) -> Option<Vec<([i32; 3], String)>> {
        let mut out = Vec::new();
        for c in hole {
            for d in Dir::ALL {
                let q = [c[0] + d.step()[0], c[1] + d.step()[1]];
                let p = [q[0], y + 1, q[1]];
                if hole.contains(&q) || keep.contains(&q) || !site.blocks.contains_key(&[q[0], y, q[1]]) || !Self::clear(site, p, clears) {
                    continue;
                }
                if out.iter().any(|(o, _): &([i32; 3], String)| *o == p) {
                    return None;
                }
                out.push((p, format!("horizontal_spruce_wood_railing[facing={},half=bottom,open=true,powered=false,waterlogged=false]", d.name())));
            }
        }
        Some(out)
    }

    /// Whether `p` is open, or holds only what can be taken out: then it is
    /// put on the list.
    fn clear(site: &Site, p: [i32; 3], clears: &mut Vec<[i32; 3]>) -> bool {
        match site.blocks.get(&p) {
            None => true,
            Some(s) if light(s) => {
                clears.push(p);
                // (Both ends of a bed: its foot is south of its head.)
                if s.contains("bed[") {
                    clears.push([p[0], p[1], p[2] + if s.contains("part=head") { 1 } else { -1 }]);
                }
                true
            }
            _ => false,
        }
    }

    fn flights(&self, site: &Site, f: i32, reached: &BTreeSet<[i32; 2]>, held: &BTreeSet<[i32; 2]>) -> Vec<Climb> {
        let (ch, stair) = (self.size[1], "norway_spruce_wood_plank");
        let (y0, y1) = (f * ch, (f + 1) * ch);
        let mut out = Vec::new();
        for &from in reached.iter().filter(|c| self.roomed(f, **c) && !held.contains(*c)) {
            'way: for d in Dir::ALL {
                let s = d.step();
                let at = |k: i32| [from[0] + k * s[0], from[1] + k * s[1]];
                let to = at(ch + 1);
                if !self.roomed(f + 1, to) || !Self::leans(site, [to[0], y1, to[1]]) {
                    continue;
                }
                let (mut clears, mut lays, mut hole) = (Vec::new(), Vec::new(), Vec::new());
                for k in 1..=ch {
                    let c = at(k);
                    if held.contains(&c) || !self.roomed(f, c) || !site.blocks.contains_key(&[c[0], y0, c[1]]) {
                        continue 'way;
                    }
                    // The step, the head of who climbs it, the board under it.
                    for y in y0 + (k - 1).max(1)..=(y0 + k + 3).min(y1 + 2) {
                        let p = [c[0], y, c[1]];
                        if y == y1 {
                            if !Self::boards(site, p) {
                                continue 'way;
                            }
                            clears.push(p);
                        } else if !Self::clear(site, p, &mut clears) {
                            continue 'way;
                        }
                    }
                    lays.push(([c[0], y0 + k, c[1]], format!("{stair}_stairs[facing={},half=bottom,shape=straight]", d.name())));
                    if k > 1 {
                        lays.push(([c[0], y0 + k - 1, c[1]], format!("{stair}_stairs[facing={},half=top,shape=straight]", d.back().name())));
                    }
                    if k + 3 >= ch && k < ch {
                        hole.push(c);
                    }
                }
                if !(1..=2).all(|u| Self::clear(site, [to[0], y1 + u, to[1]], &mut clears)) || !(1..=4).all(|u| Self::clear(site, [from[0], y0 + u, from[1]], &mut clears)) {
                    continue;
                }
                let Some(rail) = Self::rail(site, y1, &hole, &[at(ch)], &mut clears) else { continue };
                // Along a wall on one side of it, away from the way in.
                let beside = [d.left(), d.right()].map(|e| (1..=ch).filter(|&k| { let c = at(k); Self::leans(site, [c[0] + e.step()[0], y0 + k, c[1] + e.step()[1]]) }).count() as i32);
                let score = 10 * beside[0].max(beside[1]) - 4 * i32::from(at(1)[1] < 3 && f == 0) - clears.len() as i32 / 4 + (site.chance([from[0], f, from[1]], 460 + d as u64) * 4.0) as i32;
                lays.extend(rail);
                out.push(Climb { from, to, lays, clears, score });
            }
        }
        out
    }

    fn ladders(&self, site: &Site, f: i32, reached: &BTreeSet<[i32; 2]>, held: &BTreeSet<[i32; 2]>) -> Vec<Climb> {
        let ch = self.size[1];
        let (y0, y1) = (f * ch, (f + 1) * ch);
        let mut out = Vec::new();
        for &c in reached.iter().filter(|c| self.roomed(f, **c) && !held.contains(*c)) {
            for d in Dir::ALL {
                // (Leaning on the wall behind it.)
                let b = d.back().step();
                if !(y0 + 1..=y1).all(|y| Self::leans(site, [c[0] + b[0], y, c[1] + b[1]])) || !Self::boards(site, [c[0], y1, c[1]]) {
                    continue;
                }
                let mut clears = vec![[c[0], y1, c[1]]];
                if !(y0 + 1..=y1 + 2).filter(|y| *y != y1).all(|y| Self::clear(site, [c[0], y, c[1]], &mut clears)) {
                    continue;
                }
                let near = |of: [i32; 2]| [c[0] + of[0], c[1] + of[1]];
                let from = near(d.step());
                let Some(to) = [d, d.left(), d.right()].into_iter().map(|e| near(e.step())).find(|q| self.roomed(f + 1, *q) && Self::leans(site, [q[0], y1, q[1]]) && (1..=2).all(|u| Self::clear(site, [q[0], y1 + u, q[1]], &mut clears))) else { continue };
                if !reached.contains(&from) {
                    continue;
                }
                let Some(rail) = Self::rail(site, y1, &[c], &[to], &mut clears) else { continue };
                let mut lays: Vec<([i32; 3], String)> = (y0 + 1..=y1).map(|y| ([c[0], y, c[1]], format!("minecraft:ladder[facing={},waterlogged=false]", d.name()))).collect();
                let score = 4 - rail.len() as i32 - 4 * i32::from(c[1] < 3 && f == 0) - clears.len() as i32;
                lays.extend(rail);
                out.push(Climb { from, to, lays, clears, score });
            }
        }
        out
    }

    /// Boards one walks on, that can be opened.
    fn boards(site: &Site, p: [i32; 3]) -> bool {
        site.blocks.get(&p).is_some_and(|s| s.contains("plank") && !s.contains('['))
    }
}

#[cfg(test)]
mod tests {
    use super::super::homes::{RULE, plain_plan};
    use super::*;

    /// Every storey of a town house is climbed to: by steps in most of them, by a ladder in what is too
    /// small.
    #[test]
    fn every_storey_is_climbed_to() {
        let (mut steps, mut all, mut missed) = (0, 0, Vec::new());
        let plans: [(u8, [i32; 3], [i32; 2]); 10] = [(1, [6, 6, 6], [2, 3]), (1, [5, 5, 7], [3, 2]), (1, [7, 6, 6], [2, 2]), (1, [5, 5, 5], [2, 2]), (1, [6, 5, 5], [3, 3]), (2, [4, 5, 4], [2, 3]), (2, [4, 5, 4], [2, 4]), (2, [4, 5, 4], [3, 4]), (2, [4, 5, 4], [4, 4]), (2, [4, 5, 4], [3, 3])];
        for (style, size, n) in plans {
            for (seed, storeys) in (0..12u64).flat_map(|s| (2..4).map(move |k| (s * 977 + 5, k))) {
                let c = Cells { at: plain_plan(n, storeys, false), size, style, wealth: 2.0, jetty: true, dormer: false, stone: false, seed, rule: RULE | (seed as u32 % 8) << 1 };
                let site = c.by_rule().expect("a house");
                for f in 1..storeys {
                    all += 1;
                    let y = f * size[1];
                    let ladder = site.blocks.iter().find(|(p, s)| p[1] == y && s.contains("ladder")).map(|(p, _)| [p[0], p[2]]);
                    let stair = site.blocks.iter().find(|(p, s)| p[1] == y && s.contains("norway_spruce_wood_plank_stairs[") && s.contains("half=bottom")).map(|(p, _)| [p[0], p[2]]);
                    steps += usize::from(stair.is_some());
                    if ladder.or(stair).is_none_or(|c0| !Dir::ALL.iter().any(|d| c.reach(&site, f, [c0[0] + d.step()[0], c0[1] + d.step()[1]]).len() >= 6)) {
                        missed.push((style, size, n, seed, storeys, f));
                    }
                }
            }
        }
        println!("{steps} flights of {all}, {} missed", missed.len());
        // (Windows on all sides of a small third storey leave a ladder no wall.)
        assert!(missed.len() * 100 <= all && missed.iter().all(|m| m.4 == 3 && m.5 == 2), "{} of {all}: {:?}", missed.len(), &missed[..missed.len().min(12)]);
        assert!(steps * 2 >= all, "{steps} flights of {all}");
    }
}
