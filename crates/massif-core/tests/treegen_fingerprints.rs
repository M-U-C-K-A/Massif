//! The generator's trees in the game's blocks stay the same, block for
//! block: every preset at both scales, Survival and Detailed, over a few
//! seeds and woods, against fingerprints taken before the generator laid
//! roles rather than blocks. Maps saved before grow the trees they had.
//! The same for the trees it laid in Conquest Reforged's blocks before
//! species had habits. `MASSIF_BLESS=1` writes the fingerprints anew (only
//! for a change meant to alter the trees).

use massif_core::blockset::BlockSet;
use massif_core::objects::ObjectDef;
use massif_core::treegen::{Engine, Form, TreePreset, TreeScale, grow};

/// FNV-1a over the box, the anchor and every block's state.
fn fingerprint(def: &ObjectDef) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |bytes: &[u8]| {
        for &b in bytes {
            h ^= b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    for s in def.size.iter().chain(def.anchor.iter()) {
        eat(&s.to_le_bytes());
    }
    for &k in def.blocks.iter() {
        eat(def.palette[k as usize].as_bytes());
        eat(b";");
    }
    h
}

fn cases() -> Vec<(String, u64)> {
    let mut out = Vec::new();
    for preset in TreePreset::BEFORE_1_5_2 {
        for scale in TreeScale::ALL {
            for survival in [true, false] {
                let seeds = if scale == TreeScale::Grand && matches!(preset, TreePreset::GiantSequoia | TreePreset::GreatOak) { 1 } else { 4 };
                for seed in 0..seeds {
                    let mut p = preset.params_at(scale);
                    p.seed = seed;
                    p.survival = survival;
                    let name = format!("{} {} {} {seed}", preset.name(), scale.name(), if survival { "survival" } else { "detailed" });
                    out.push((name, fingerprint(&grow(&p, "t"))));
                }
            }
        }
    }
    // Other woods and leaves: the trims, walls, stems and mixes.
    for (wood, leaves) in [("birch", "birch"), ("crimson", "warped_wart_block"), ("mangrove", "mangrove"), ("pale_oak", "pale_oak"), ("acacia", "azalea"), ("cherry", "cherry"), ("dark_oak", "oak"), ("jungle", "jungle")] {
        for survival in [true, false] {
            let mut p = TreePreset::Oak.params_at(TreeScale::Grand);
            p.wood = wood.into();
            p.leaves = leaves.into();
            p.survival = survival;
            p.seed = 7;
            out.push((format!("Oak {wood}/{leaves} {}", if survival { "survival" } else { "detailed" }), fingerprint(&grow(&p, "t"))));
        }
    }
    out
}

/// The trees of a map played with Conquest Reforged: every preset by both
/// engines, in the mod's woods and leaves.
fn modded() -> Vec<(String, u64)> {
    let set: BlockSet = serde_json::from_str(include_str!("../../massif-app/assets/workshop/conquest_trees.json")).unwrap();
    let blocks = [
        ("oak", "oak"),
        ("beech", "conquest:beech_tree_leaves"),
        ("horse_chestnut", "conquest:horse_chestnut_leaves"),
        ("norway_spruce", "conquest:dark_spruce_needles"),
        ("aspen", "conquest:aspen_leaves"),
        ("olive", "conquest:cypress_leaves"),
        ("willow", "conquest:weeping_willow_leaves"),
        ("orange_pine", "conquest:pine_needles"),
        ("birch", "birch"),
        ("larch", "conquest:larch_needles"),
        ("palm", "conquest:palm_leaves"),
    ];
    let mut out = Vec::new();
    for (i, preset) in TreePreset::ALL.into_iter().enumerate() {
        for (j, engine) in [Engine::Rules, Engine::Growth].into_iter().enumerate() {
            for (k, scale) in TreeScale::ALL.into_iter().enumerate() {
                for seed in 0..2 {
                    let (wood, leaves) = blocks[(i + 3 * j + 5 * k + 7 * seed) % blocks.len()];
                    let mut p = preset.params_at(scale);
                    (p.engine, p.seed, p.wood, p.leaves, p.survival) = (engine, seed as u64, wood.into(), leaves.into(), false);
                    p.block_set = Some(set.clone().into());
                    (p.moss, p.form) = (0.4 * seed as f32, if i % 5 == 4 && seed == 1 { Form::Dead } else { p.form });
                    let name = format!("{} {engine:?} {} {wood}/{leaves} {seed}", preset.name(), scale.name());
                    out.push((name, fingerprint(&grow(&p, "t"))));
                }
            }
        }
    }
    out
}

#[test]
fn vanilla_trees_are_the_same_block_for_block() {
    the_same("treegen_fingerprints.txt", cases());
}

#[test]
fn trees_of_before_habits_are_the_same_in_conquest_reforgeds_blocks() {
    the_same("treegen_fingerprints_conquest.txt", modded());
}

/// One tree has two shapes: the file holds the one GitHub's Linux grows, this
/// the one the Mac does, most likely as their sines and powers differ in the
/// last digit. Both are right: with the same mathematics everywhere, trees of
/// maps that exist would change.
const ALSO: [&str; 1] = ["Giant sequoia Growth Game orange_pine/conquest:pine_needles 1\t5bfa19628ec98b1b"];

fn the_same(file: &str, now: Vec<(String, u64)>) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(file);
    let text: String = now.iter().map(|(n, h)| format!("{n}\t{h:016x}\n")).collect();
    if std::env::var("MASSIF_BLESS").is_ok() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        return;
    }
    let before = std::fs::read_to_string(&path).expect(file);
    let wrong: Vec<String> = before.lines().zip(text.lines()).filter(|(a, b)| a != b && !ALSO.contains(b)).map(|(a, b)| format!("{a}  →  {b}")).collect();
    assert_eq!(before.lines().count(), text.lines().count());
    assert!(wrong.is_empty(), "{} of {} trees changed:\n{}", wrong.len(), now.len(), wrong.join("\n"));
}
