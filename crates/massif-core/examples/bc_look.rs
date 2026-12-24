//! (A bench of the trees of a habit, not committed.) `plans <set> <list>
//! <file>`: smooth trees laid in the set of a file, then in the game's
//! blocks. A line of the list is a habit, a height, a seed, how many stems
//! and how many quarters of a turn; or a habit, a height, a seed and
//! `fallen`, `dead` or `stump`.

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    assert_eq!(a[0], "plans");
    use massif_core::treegen::{self, Engine, Form, TreeParams, TreePreset, TreeScale, habit};
    let set: massif_core::blockset::BlockSet = serde_json::from_slice(&std::fs::read(&a[1]).unwrap()).unwrap();
    let mut out = String::new();
    for l in std::fs::read_to_string(&a[2]).unwrap().lines() {
        let v: Vec<&str> = l.split(' ').collect();
        let (h, seed): (f64, u64) = (v[1].parse().unwrap(), v[2].parse().unwrap());
        let form = match v[3] {
            "fallen" => Form::Fallen,
            "dead" => Form::Dead,
            "stump" => Form::Stump,
            _ => Form::Alive,
        };
        let start = std::time::Instant::now();
        let (plan, game) = if form == Form::Alive {
            let look = &massif_core::blockset::BlockSet::vanilla(true).looks[v[0]];
            let plan = habit::plan(&habit::named(v[0]).expect("a habit"), h, seed, v[3].parse().unwrap(), v[4].parse().unwrap());
            (plan, TreeParams { engine: Engine::Habit, habit: v[0].into(), wood: look.wood.clone(), leaves: look.leaves.clone(), height: h as f32, seed, ..TreePreset::Oak.params_at(TreeScale::Game) })
        } else {
            let p = TreeParams { form, seed, stems: 1, ..massif_core::species::of_habit(v[0], h as f32, None).expect("a habit") };
            (habit::plan_of(&p).expect("a plan"), p)
        };
        let drawn = start.elapsed().as_secs_f64();
        for p in [&TreeParams { block_set: Some(std::sync::Arc::new(set.clone())), ..game.clone() }, &game] {
            let start = std::time::Instant::now();
            let d = treegen::lay(&plan, p, v[0]);
            out += &format!("{{\"line\":{l:?},\"size\":{:?},\"anchor\":{:?},\"palette\":{:?},\"blocks\":{:?},\"time\":[{drawn},{}]}}\n", d.size, d.anchor, d.palette, d.blocks, start.elapsed().as_secs_f64());
        }
    }
    std::fs::write(&a[3], out).unwrap();
}
