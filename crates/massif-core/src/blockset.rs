//! Block sets: which block the tree generator lays for each part of a
//! tree. The generator knows no block by name: it lays *roles* (the trunk,
//! a branch, a twig, a root, leaves…) with what each needs to know (its
//! axis, how far it is from wood, which way it faces, what it touches), and
//! a block set says which block state each role becomes. The game's blocks
//! are two built-in sets, [`BlockSet::vanilla`]: Survival (logs and leaves,
//! as a tree of the game) and Detailed (fences, walls, stairs and slabs as
//! the wood thins), the trees of before block for block. A mod's set is
//! plain data, read from JSON (a Workshop pack's): no mod is named in code.
//!
//! A set's blocks are templates: `{wood}` and `{leaves}` are the species'
//! wood and leaves, and any other `{name}` is one of the set's variables,
//! which a wood or a leaves may set otherwise (`woods`, `leaves`): the
//! game's crimson has stems where the others have logs. A species' leaves
//! with a namespace (`conquest:ash_tree_leaves`) are the leaves' block
//! itself, whatever the set's `leaves_block` says.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// A part of a tree, as the generator lays it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Role {
    /// The trunk, standing: logs along its axis.
    Trunk,
    /// The trunk's top where it is thinner than a block.
    TrunkThin,
    /// Wood seen from every side: a trunk that leans more than it stands,
    /// the thick of a limb.
    Bark,
    /// A branch a block wide.
    Branch,
    /// A branch thinner than a block (the game's walls in Detailed).
    BranchThin,
    /// A twig (the game's fences in Detailed).
    Twig,
    /// A root against the foot, going on into the ground.
    Root,
    /// The top of a trunk broken or cut.
    Stump,
    /// Dead wood: a broken limb of a dead tree.
    Deadwood,
    /// A step of the trunk's flare at its foot (stairs).
    Flare,
    /// The tip of a root at the foot (slabs).
    FlareSlab,
    /// The heart of a clump of leaves.
    Leaves,
    /// The thin rim of a clump.
    LeavesEdge,
    /// A conifer's plate of needles, facing out.
    Needles,
    /// A conifer's leader at the top.
    Top,
    /// The ground the roots turn under the foot.
    Ground,
    /// The ground around it, turned less.
    GroundLight,
    /// A vine hanging from the crown.
    Vine,
    /// Leaves fallen on the ground.
    Litter,
    /// Petals fallen on the ground.
    Petals,
    /// Moss over old wood near the ground.
    Moss,
    /// Snow lying on the tops of the leaves and limbs: layers, by a cell's
    /// count.
    Snow,
}

impl Role {
    pub const ALL: [Role; 22] = [
        Role::Trunk,
        Role::TrunkThin,
        Role::Bark,
        Role::Branch,
        Role::BranchThin,
        Role::Twig,
        Role::Root,
        Role::Stump,
        Role::Deadwood,
        Role::Flare,
        Role::FlareSlab,
        Role::Leaves,
        Role::LeavesEdge,
        Role::Needles,
        Role::Top,
        Role::Ground,
        Role::GroundLight,
        Role::Vine,
        Role::Litter,
        Role::Petals,
        Role::Moss,
        Role::Snow,
    ];

    /// The role whose block it takes in a set that gives it none.
    pub const fn parent(self) -> Option<Role> {
        match self {
            Role::TrunkThin | Role::Stump | Role::Bark => Some(Role::Trunk),
            Role::Twig => Some(Role::BranchThin),
            Role::BranchThin | Role::Deadwood | Role::Root => Some(Role::Branch),
            Role::Branch | Role::Flare => Some(Role::Bark),
            Role::FlareSlab => Some(Role::Flare),
            Role::LeavesEdge | Role::Needles | Role::Top => Some(Role::Leaves),
            Role::GroundLight => Some(Role::Ground),
            Role::Petals => Some(Role::Litter),
            Role::Trunk | Role::Leaves | Role::Ground | Role::Vine | Role::Litter | Role::Moss | Role::Snow => None,
        }
    }

    /// Whether it is wood: what leaves hold to and branches join.
    pub const fn wood(self) -> bool {
        matches!(self, Role::Trunk | Role::TrunkThin | Role::Bark | Role::Branch | Role::BranchThin | Role::Twig | Role::Root | Role::Stump | Role::Deadwood)
    }

    /// Whether it is leaves of the crown.
    pub const fn leaves(self) -> bool {
        matches!(self, Role::Leaves | Role::LeavesEdge | Role::Needles | Role::Top)
    }
}

/// How a role's block takes the state of where it lies: which properties
/// are written after its name. Properties go in the order of their names,
/// as the game writes them.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum Shape {
    /// The block as the template writes it, properties and all.
    #[default]
    Plain,
    /// `axis`: x, y or z, along the wood.
    Axis,
    /// `distance` from wood (1 to 7), `persistent=true`, `waterlogged=false`.
    Leaves,
    /// A fence: `east`, `north`, `south`, `west` joined to what is beside
    /// it (but stairs, slabs, walls, vines and litter), `waterlogged=false`.
    Fence,
    /// A wall: `east`, `north`, `south`, `west` low against wood and
    /// leaves, `up=true`, `waterlogged=false`.
    Wall,
    /// A branch of a mod's: each of `sides` (of `down`, `east`, `north`,
    /// `south`, `up`, `west`) joined to the wood beside it, and
    /// `waterlogged=false`.
    Connected { sides: Vec<String> },
    /// A stair: `facing` its high side, `half=bottom`, `shape=straight`,
    /// `waterlogged=false`.
    Stair,
    /// A vine: `east`, `north`, `south`, `west` on the face it hangs from,
    /// `up=false`.
    Vine,
    /// Things lying on the ground: `facing` and how many (`amount` names
    /// the property: `segment_amount`, `flower_amount`).
    Litter { amount: String },
    /// A thickness, in the property `prop`: its `values` from the thinnest
    /// to the thickest (a mod's are not always in order), with
    /// `waterlogged=false`.
    Thickness { prop: String, values: Vec<String> },
    /// `facing` away from the trunk.
    Facing,
    /// Layers of snow: `layers`, a cell's count (1 to 8).
    Layers,
}

/// A role's block in a set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoleBlock {
    /// The block, a template (`minecraft:{log}`, `{leaves_block}`).
    pub block: String,
    #[serde(default)]
    pub shape: Shape,
    /// Patches of another block among it, as hand-built crowns have.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mix: Option<Mix>,
    /// The block where moss has grown over it, a template: a mod's mossy
    /// logs and branches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mossy: Option<String>,
}

/// Patches of another block: where a smooth noise of the place, at `scale`
/// per block, passes `above` (0 to 1); or, with `below`, the lower part of
/// the tree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mix {
    /// The block, a template; empty for none.
    pub block: String,
    pub above: f32,
    pub scale: f32,
    /// The block below this share of the tree's height (0 to 1), its edge
    /// ragged, rather than in patches: a pine's thick grey bark under its
    /// orange. 0 for patches.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub below: f32,
}

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

/// A set of blocks for the tree generator.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlockSet {
    /// What species name it by: lower case, words joined by `_`.
    pub id: String,
    pub name: String,
    /// Said as Experimental where it is picked.
    #[serde(default)]
    pub experimental: bool,
    /// The namespaces of the mods its blocks come from.
    #[serde(default)]
    pub requires: Vec<String>,
    /// Whether it has blocks thinner than a block for the thin wood: the
    /// generator then thins twigs further, flares the trunk's foot and
    /// gives a palm its bulb. Off: trees as the game's, a block thick.
    #[serde(default)]
    pub fine: bool,
    /// The variables' values (templates themselves).
    #[serde(default)]
    pub vars: BTreeMap<String, String>,
    /// Variables set otherwise for a wood, by its name.
    #[serde(default)]
    pub woods: BTreeMap<String, BTreeMap<String, String>>,
    /// Variables set otherwise for a species' leaves, by their name.
    #[serde(default)]
    pub leaves: BTreeMap<String, BTreeMap<String, String>>,
    pub roles: BTreeMap<Role, RoleBlock>,
    /// The properties a block has, by its id, where they are not all those
    /// its shape writes (a mod's leaves with `age` and no `waterlogged`):
    /// the others are left out of its state.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub props: BTreeMap<String, Vec<String>>,
    /// Blocks whose `facing` names the side they hold to, towards the
    /// trunk, rather than the way they reach out (Conquest Reforged's
    /// spruce leaf branches, beside its pine needle edges).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub facing_in: Vec<String>,
    /// Pieces of wood laid by their shape rather than by role.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tubes: Option<Tubes>,
    /// What the trees of a habit are made of in this set, by its name (see
    /// [`crate::treegen::habit`]).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub looks: BTreeMap<String, Look>,
}

/// What the trees of a habit are made of in a set. Its wood and its leaves
/// go by the names [`BlockSet::resolve`] takes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Look {
    pub wood: String,
    /// The wood of its limbs' pieces, where it is not the one that the set
    /// gives with `wood`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub limbs: String,
    /// The bark changing up its stem, the lowest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bands: Vec<Band>,
    pub leaves: String,
    /// Leaves of a second kind among them: their block, none when empty, and
    /// their share, 0 to 1.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub second: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub share: f32,
    /// The sprays a conifer's boughs are laid in, by the leaves of their
    /// [`Plates`]: one kind, or two of which `light` is the share of the
    /// second. None: those of its own leaves.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sprays: Vec<String>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub light: f32,
}

/// The wood whose bark a stem has from the share `from` of the tree's height
/// up (see [`Look::bands`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Band {
    pub from: f32,
    pub wood: String,
}

/// Pieces of wood a set lays by their shape, not by role: a mod's diagonal
/// branches, quarter logs and pillars. A grown tree's trunk then stands in
/// one block, or in four quarters round a corner, as thin as a hand-built
/// tree's, and each block a limb crosses takes the piece whose tube runs
/// most as the limb does there. Blocks are templates as the roles' are; a
/// wood for which `{tube_wood}` comes out empty has none, and its trees are
/// laid by role.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Tubes {
    /// Pieces of limb through a block.
    pub pieces: Vec<Piece>,
    /// The ends of limbs: sprays of twigs.
    pub tips: Vec<Tip>,
    /// Columns standing in a block's middle, the thinnest first.
    pub pillars: Vec<Column>,
    /// Columns standing in a block's corner: four round a corner make a
    /// trunk.
    pub quarters: Vec<Quarter>,
    /// The whole log less a quarter of a block on one side, by the side: a
    /// trunk thins on one after the other.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slabs: Vec<Faced>,
    /// The whole log with a corner cut in, by the corner, the shallowest cut
    /// first: four round a corner make a great trunk that is round.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notches: Vec<Vec<Faced>>,
    /// The trunk's foot, the thinnest first.
    pub feet: Vec<Column>,
    /// Needles laid in pads rather than as leaves, by the leaves they go
    /// with.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needles: Vec<Needles>,
    /// Needles laid in sprays round the trunk rather than as leaves, by
    /// the leaves they go with (a spruce's, a larch's).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plates: Vec<Plates>,
    /// Steep pieces a slender stem leans through a block in, each from where
    /// it comes in under the block to where it goes out over it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steep: Vec<Piece>,
    /// Sprays of twigs that go on from a limb's last piece.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sprays: Vec<Spray>,
    /// The pieces' other forms: with a root, with twigs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub forms: Vec<Form>,
    /// What a trunk's foot steps down in, out along the ground.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roots: Option<Roots>,
    /// Leaves that hang in strands.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub strands: Vec<Strand>,
}

impl Tubes {
    /// Whether it has all that a smooth tree is laid with (see
    /// [`crate::treegen::habit`]): a set of before has not.
    pub fn lays_habits(&self) -> bool {
        !(self.pieces.is_empty() || self.pillars.is_empty() || self.quarters.is_empty() || self.sprays.is_empty() || self.forms.is_empty())
    }
}

/// Leaves that hang in strands: the state of a block of them with more under
/// it, and that of a strand's last.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Strand {
    /// The leaves they stand for.
    pub leaves: String,
    pub held: String,
    pub last: String,
    /// The one with none of them over it, where it is another: rounder, as
    /// a strand's own top is cut level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub over: Option<String>,
}

/// A spray of twigs that goes on from a limb's last piece: the point of its
/// block that piece ends at (outside the block for some), and the way the
/// twigs grow from there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spray {
    pub block: String,
    pub at: [f32; 3],
    pub way: [f32; 3],
    /// Where its fans of twigs stand, most of them outside its block.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub twigs: Vec<[f32; 3]>,
}

/// The other forms of a [`Piece`], by the block's `toggle`: the piece is
/// `block` (without its properties) at `toggle`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Form {
    pub block: String,
    pub toggle: u8,
    /// The one with a root that goes into the wood the limb leaves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<u8>,
    /// Those with twigs on their side.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub twigs: Vec<u8>,
    /// A level piece, whose `facing` looks away from the wood it leaves
    /// when it has its root.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub away: bool,
}

/// What a trunk's foot steps down in: each block faces `out`, away from the
/// trunk.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Roots {
    /// Low steps of bark, by their height, the lowest first.
    pub steps: Vec<Vec<Faced>>,
    /// Lumps in a corner between two roots.
    pub corners: Vec<Faced>,
    /// Planks of bark that stand against the trunk.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub walls: Vec<Faced>,
    /// Planks half a block thick, that a buttress is a wall of. (Without
    /// them its tree stands on the roots of any other.)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub planks: Vec<Faced>,
    /// Those that are half a block lower at one end.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stepped: Vec<Stepped>,
}

/// A plank that faces `out` (x, y), half a block lower at one end: `high` is
/// the way to the other.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stepped {
    pub block: String,
    pub out: [i8; 2],
    pub high: [i8; 2],
}

/// A spruce's or a larch's needles as a builder of the mod lays them: a
/// spray in each block round the trunk, facing out, short or long, needles
/// on the trunk itself between the sprays, a spike at the top and bare dead
/// twigs low down. Each block names `{facing}` (north, east, south, west)
/// and `{toggle}`, the long sprays `{type}` too.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Plates {
    /// The leaves they stand for.
    pub leaves: String,
    /// A short spray in the block beside the trunk (toggles 1 to 4).
    pub short: String,
    /// A long spray reaching out of its block (toggles 1 to 3 straight
    /// out, 4 swung forward and to the left, for a block at a corner of the
    /// trunk's; types top and bottom, the spray higher or lower).
    pub long: String,
    /// The spike over the top.
    pub top: String,
    /// Needles on the trunk, between the sprays.
    pub core: String,
    /// A pad of needles low or high in its block (`{type}` bottom or top),
    /// if the needles have one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pad: Option<String>,
    /// Bare dead twigs on the trunk under the crown (toggles 1 to 4), and
    /// longer ones (toggles 1 to 3).
    pub dead: String,
    pub dead_long: String,
}

/// Needles laid as a builder of the mod lays a pine's: pads of clumps, with
/// rims, needles standing up at their edges and twigs hanging under them,
/// each facing out from the trunk.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Needles {
    /// The leaves they stand for.
    pub leaves: String,
    pub pad: Vec<String>,
    /// Over the tree's top.
    pub top: Vec<String>,
    pub rim: Vec<Faced>,
    pub up: Vec<Faced>,
    pub under: Vec<Faced>,
}

/// A block facing `out` (x, y).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Faced {
    pub block: String,
    pub out: [i8; 2],
}

/// A piece of limb: the tube it draws through its block, from `a` to `b`
/// (x east, y south, z up, 0 to 1 across the block), and its radius.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    pub block: String,
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub r: f32,
}

/// A spray of twigs at a limb's end, and the way it reaches (x, y) from
/// its block.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tip {
    pub block: String,
    pub reach: [f32; 2],
}

/// A standing column: half its width, and its block where moss has grown
/// over it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Column {
    pub block: String,
    pub half: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mossy: Option<String>,
}

/// A column in the corner (x, y: −1 or 1) of its block, as wide as half
/// the trunk four of them make.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Quarter {
    pub block: String,
    pub corner: [i8; 2],
    pub half: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mossy: Option<String>,
}

/// What a role's block is told of where it lies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cell {
    /// Its axis: 0 x (east), 1 y (south), 2 up.
    pub axis: u8,
    /// How far from wood, through leaves (leaves).
    pub distance: u8,
    /// Which way it faces (dx, dy): a stair's high side, a needle plate's
    /// way out.
    pub facing: (i8, i8),
    /// A vine's face (0 east, 1 west, 2 south, 3 north), or how many lie on
    /// the ground.
    pub count: u8,
    /// How thick, 0 (the thinnest) to 1.
    pub thickness: f32,
    /// Whether moss grows over it.
    pub mossy: bool,
    /// Leaves of the set's warmer kind (below 0) or darker (above 0).
    pub tone: i8,
}

impl Default for Cell {
    fn default() -> Self {
        Cell { axis: 2, distance: 1, facing: (0, -1), count: 1, thickness: 1.0, mossy: false, tone: 0 }
    }
}

/// The six sides: east, west, south, north, up, down (x east, y south).
pub const SIDES: [(i32, i32, i32); 6] = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)];

/// Its name in a state: east, west, south, north.
pub(crate) fn facing_name(dx: i8, dy: i8) -> &'static str {
    match (dx, dy) {
        (1, _) => "east",
        (-1, _) => "west",
        (_, 1) => "south",
        _ => "north",
    }
}

impl BlockSet {
    /// The game's blocks: Survival (`survival`, logs and leaves) or
    /// Detailed.
    pub fn vanilla(survival: bool) -> &'static BlockSet {
        static SURVIVAL: LazyLock<BlockSet> = LazyLock::new(|| vanilla_set(true));
        static DETAILED: LazyLock<BlockSet> = LazyLock::new(|| vanilla_set(false));
        if survival { &SURVIVAL } else { &DETAILED }
    }

    /// The block of `role`, or of the nearest role it falls back to.
    pub fn role(&self, mut role: Role) -> Option<&RoleBlock> {
        loop {
            if let Some(b) = self.roles.get(&role) {
                return Some(b);
            }
            role = role.parent()?;
        }
    }

    /// What a tree of `habit` whose settings name `wood` and `leaves` is made
    /// of here: the habit's own look in this set where they name that, or
    /// its look in the game's blocks; otherwise the wood or the leaves they
    /// name.
    pub fn look(&self, habit: &str, wood: &str, leaves: &str) -> Look {
        let own = self.looks.get(habit);
        let known = [own, BlockSet::vanilla(true).looks.get(habit)];
        let mut look = own.cloned().unwrap_or_default();
        if own.is_none() || !known.iter().flatten().any(|l| l.wood == wood) {
            (look.wood, look.limbs, look.bands) = (wood.to_owned(), String::new(), Vec::new());
        }
        if own.is_none() || !known.iter().flatten().any(|l| l.leaves == leaves) {
            look = Look { wood: look.wood, limbs: look.limbs, bands: look.bands, leaves: leaves.to_owned(), ..Look::default() };
        }
        look
    }

    /// Its blocks for a species of `wood` and `leaves`, the templates
    /// filled in.
    pub fn resolve(&self, wood: &str, leaves: &str) -> Resolved {
        self.filled(wood, leaves, None)
    }

    /// Its blocks for a [`Look`], its trunk of `wood`: the look's own, or
    /// that of one of its bands.
    pub fn resolve_look(&self, look: &Look, wood: &str) -> Resolved {
        let given = || self.woods.get(&look.wood).and_then(|w| w.get("tube_wood")).or(self.vars.get("tube_wood")).cloned().unwrap_or_default();
        let limbs = if look.limbs.is_empty() { given() } else { look.limbs.clone() };
        self.filled(wood, &look.leaves, Some(&limbs))
    }

    /// `limbs`: the wood of the pieces of its limbs, the trunk's pieces then
    /// being of `wood` itself; none for those the set gives with `wood`.
    fn filled(&self, wood: &str, leaves: &str, limbs: Option<&str>) -> Resolved {
        let wood_name = if wood.is_empty() { "oak" } else { wood };
        let leaves_name = if leaves.is_empty() { "oak" } else { leaves };
        let lookup = |name: &str| -> Option<String> {
            match name {
                "wood" => Some(wood_name.to_owned()),
                "leaves" => Some(leaves_name.to_owned()),
                "leaves_block" if leaves.contains(':') => Some(leaves.to_owned()),
                "tube_wood" if limbs.is_some() => limbs.map(str::to_owned),
                "tube_log" if limbs.is_some() => Some(wood_name.to_owned()),
                _ => self.leaves.get(leaves).and_then(|m| m.get(name)).or_else(|| self.woods.get(wood_name).and_then(|m| m.get(name))).or_else(|| self.vars.get(name)).cloned(),
            }
        };
        let fill = |t: &str| expand(t, &lookup, 0);
        // (A block that comes out empty for this wood, one the mod does not
        // have, is the parent role's.)
        let roles = Role::ALL.map(|r| {
            let mut at = Some(r);
            while let Some(role) = at {
                if let Some(b) = self.roles.get(&role) {
                    let block = fill(&b.block);
                    if !block.is_empty() {
                        return Some(Filled { block, shape: b.shape.clone(), mix: b.mix.as_ref().map(|m| (fill(&m.block), m.above, m.scale, m.below)).filter(|m| !m.0.is_empty()), mossy: b.mossy.as_deref().map(fill).filter(|m| !m.is_empty()) });
                    }
                }
                at = role.parent();
            }
            None
        });
        // (A set without them, or a leaves without them: none.)
        let tone = |name: &str| lookup(name).map(|t| fill(&t)).filter(|b| !b.is_empty());
        // (A wood without the pieces: none.)
        let tubes = self.tubes.as_ref().filter(|_| !fill("{tube_wood}").is_empty()).map(|t| {
            let opt = |m: &Option<String>| m.as_deref().map(fill).filter(|m| !m.is_empty());
            // (A state of no block is one that this wood has not.)
            let faced = |v: &Vec<Faced>| -> Vec<Faced> { v.iter().map(|x| Faced { block: fill(&x.block), out: x.out }).filter(|x| !x.block.is_empty() && !x.block.starts_with('[')).collect() };
            Tubes {
                pieces: t.pieces.iter().map(|x| Piece { block: fill(&x.block), ..x.clone() }).collect(),
                tips: t.tips.iter().map(|x| Tip { block: fill(&x.block), ..x.clone() }).collect(),
                pillars: t.pillars.iter().map(|x| Column { block: fill(&x.block), half: x.half, mossy: opt(&x.mossy) }).collect(),
                quarters: t.quarters.iter().map(|x| Quarter { block: fill(&x.block), corner: x.corner, half: x.half, mossy: opt(&x.mossy) }).collect(),
                slabs: faced(&t.slabs),
                notches: t.notches.iter().map(faced).collect(),
                feet: t.feet.iter().map(|x| Column { block: fill(&x.block), half: x.half, mossy: opt(&x.mossy) }).collect(),
                needles: t.needles.clone(),
                plates: t.plates.clone(),
                steep: t.steep.iter().map(|x| Piece { block: fill(&x.block), ..x.clone() }).collect(),
                sprays: t.sprays.iter().map(|x| Spray { block: fill(&x.block), ..x.clone() }).collect(),
                forms: t.forms.iter().map(|x| Form { block: fill(&x.block), ..x.clone() }).collect(),
                roots: t.roots.as_ref().map(|r| Roots {
                    steps: r.steps.iter().map(faced).collect(),
                    corners: faced(&r.corners),
                    walls: faced(&r.walls),
                    planks: faced(&r.planks),
                    stepped: r.stepped.iter().map(|x| Stepped { block: fill(&x.block), ..x.clone() }).filter(|x| !x.block.is_empty() && !x.block.starts_with('[')).collect(),
                }),
                strands: t.strands.clone(),
            }
        });
        let one_wood = fill("{tube_log}") == fill("{tube_wood}");
        Resolved { roles, tones: [tone("warm_leaves"), tone("dark_leaves")], props: self.props.clone(), facing_in: self.facing_in.clone(), tubes, one_wood }
    }
}

/// `t` with its `{name}`s filled in, and theirs in turn.
fn expand(t: &str, lookup: &dyn Fn(&str) -> Option<String>, depth: u8) -> String {
    let mut out = String::with_capacity(t.len() + 16);
    let mut rest = t;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let Some(close) = rest[open..].find('}') else {
            out.push_str(&rest[open..]);
            return out;
        };
        let name = &rest[open + 1..open + close];
        match lookup(name) {
            Some(v) if depth < 4 => out.push_str(&expand(&v, lookup, depth + 1)),
            Some(v) => out.push_str(&v),
            None => {}
        }
        rest = &rest[open + close + 1..];
    }
    out.push_str(rest);
    out
}

/// A role's block, filled in.
#[derive(Debug, Clone)]
struct Filled {
    block: String,
    shape: Shape,
    mix: Option<(String, f32, f32, f32)>,
    mossy: Option<String>,
}

/// A block set's blocks for one species.
#[derive(Debug, Clone)]
pub struct Resolved {
    roles: [Option<Filled>; 22],
    /// The leaves' warmer (yellower) and darker kinds, by the set's
    /// `warm_leaves` and `dark_leaves`: a species' Leaf colour mixes them in.
    tones: [Option<String>; 2],
    props: BTreeMap<String, Vec<String>>,
    facing_in: Vec<String>,
    tubes: Option<Tubes>,
    one_wood: bool,
}

impl Resolved {
    fn get(&self, role: Role) -> Option<&Filled> {
        self.roles[role as usize].as_ref()
    }

    /// The pieces laid by their shape, filled in, where the set and this
    /// wood have them.
    pub fn tubes(&self) -> Option<&Tubes> {
        self.tubes.as_ref()
    }

    /// Whether the pieces of its limbs are of its trunk's wood: a stem may
    /// then go on in them.
    pub fn one_wood(&self) -> bool {
        self.one_wood
    }

    /// The block of its wood with bark on every side.
    pub fn bark(&self) -> Option<&str> {
        self.get(Role::Bark).map(|f| f.block.as_str())
    }

    /// The block of its leaves, or of their warmer kind (`tone` below 0) or
    /// darker (above 0) where the set has it.
    pub fn leaves(&self, tone: i8) -> Option<&str> {
        let toned = match tone.signum() {
            -1 => self.tones[0].as_deref(),
            1 => self.tones[1].as_deref(),
            _ => None,
        };
        toned.or(self.get(Role::Leaves).map(|f| f.block.as_str()))
    }

    /// The state of `block`, one of leaves, `distance` blocks from wood:
    /// only the properties it has, the `age` of new leaves for those that
    /// have one.
    pub fn leaf(&self, block: &str, distance: u8) -> String {
        let has = self.props.get(block);
        let kept: Vec<String> = [("age", "0".to_owned()), ("distance", distance.clamp(1, 7).to_string()), ("persistent", "true".to_owned()), ("waterlogged", "false".to_owned())]
            .into_iter()
            .filter(|(k, _)| has.map_or(*k != "age", |h| h.iter().any(|v| v == k)))
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        if kept.is_empty() { block.to_owned() } else { format!("{block}[{}]", kept.join(",")) }
    }

    /// The patches of another block among `role`'s: (block, above, scale,
    /// below).
    pub fn mix(&self, role: Role) -> Option<(&str, f32, f32, f32)> {
        self.get(role).and_then(|f| f.mix.as_ref()).map(|(b, a, s, w)| (b.as_str(), *a, *s, *w))
    }

    /// The state of `role` at a place, or none where the set has no block
    /// for it (nothing is laid there). `beside(side)` is the role beside
    /// it on that side of [`SIDES`]; `patch` whether the place lies in a
    /// patch of the role's mix.
    pub fn state(&self, role: Role, cell: Cell, beside: &dyn Fn(usize) -> Option<Role>, patch: bool) -> Option<String> {
        let state = merged(self.shaped(role, cell, beside, patch)?);
        // Only the properties the block has.
        let Some((id, rest)) = state.split_once('[') else { return Some(state) };
        let Some(has) = self.props.get(id) else { return Some(state) };
        let kept: Vec<&str> = rest.trim_end_matches(']').split(',').filter(|kv| kv.split_once('=').is_some_and(|(k, _)| has.iter().any(|h| h == k))).collect();
        Some(if kept.is_empty() { id.to_owned() } else { format!("{id}[{}]", kept.join(",")) })
    }

    fn shaped(&self, role: Role, cell: Cell, beside: &dyn Fn(usize) -> Option<Role>, patch: bool) -> Option<String> {
        let f = self.get(role)?;
        // Leaves of a warmer or darker kind, where the role lays the
        // leaves themselves (not a mod's needle plates).
        let toned = match cell.tone.signum() {
            -1 => self.tones[0].as_deref(),
            1 => self.tones[1].as_deref(),
            _ => None,
        }
        .filter(|_| role.leaves() && self.get(Role::Leaves).is_some_and(|l| l.block == f.block));
        let block = match (toned, &f.mix, &f.mossy) {
            (Some(t), ..) => t,
            (_, _, Some(m)) if cell.mossy => m.as_str(),
            (_, Some((m, ..)), _) if patch => m.as_str(),
            _ => f.block.as_str(),
        };
        let b = |v: bool| if v { "true" } else { "false" };
        Some(match &f.shape {
            Shape::Plain => block.to_owned(),
            Shape::Axis => format!("{block}[axis={}]", ["x", "z", "y"][cell.axis as usize % 3]),
            Shape::Leaves => format!("{block}[distance={},persistent=true,waterlogged=false]", cell.distance.clamp(1, 7)),
            Shape::Fence => {
                let joins = |s: usize| beside(s).is_some_and(|r| !matches!(r, Role::Flare | Role::FlareSlab | Role::BranchThin | Role::Vine | Role::Litter | Role::Petals | Role::Moss | Role::Snow));
                format!("{block}[east={},north={},south={},waterlogged=false,west={}]", b(joins(0)), b(joins(3)), b(joins(2)), b(joins(1)))
            }
            Shape::Wall => {
                let side = |s: usize| if beside(s).is_some_and(|r| r.wood() && !matches!(r, Role::Twig) || r.leaves()) { "low" } else { "none" };
                format!("{block}[east={},north={},south={},up=true,waterlogged=false,west={}]", side(0), side(3), side(2), side(1))
            }
            Shape::Connected { sides } => {
                let joins = |s: usize| beside(s).is_some_and(Role::wood);
                let mut props: Vec<String> = sides
                    .iter()
                    .filter_map(|n| {
                        let s = ["east", "west", "south", "north", "up", "down"].iter().position(|x| x == n)?;
                        Some(format!("{n}={}", b(joins(s))))
                    })
                    .collect();
                props.push("waterlogged=false".to_owned());
                props.sort();
                format!("{block}[{}]", props.join(","))
            }
            Shape::Stair => format!("{block}[facing={},half=bottom,shape=straight,waterlogged=false]", facing_name(cell.facing.0, cell.facing.1)),
            Shape::Vine => {
                let on = |k: u8| b(cell.count == k);
                format!("{block}[east={},north={},south={},up=false,west={}]", on(0), on(3), on(2), on(1))
            }
            Shape::Litter { amount } => {
                format!("{block}[facing={},{amount}={}]", facing_name(cell.facing.0, cell.facing.1), cell.count.max(1))
            }
            Shape::Thickness { prop, values } => {
                let Some(last) = values.len().checked_sub(1) else { return Some(block.to_owned()) };
                let k = (cell.thickness.clamp(0.0, 1.0) * last as f32).round() as usize;
                format!("{block}[{prop}={},waterlogged=false]", values[k.min(last)])
            }
            Shape::Layers => format!("{block}[layers={}]", cell.count.clamp(1, 8)),
            Shape::Facing => {
                let id = block.split('[').next().unwrap_or(block);
                let (dx, dy) = if self.facing_in.iter().any(|b| b == id) { (-cell.facing.0, -cell.facing.1) } else { cell.facing };
                format!("{block}[facing={}]", facing_name(dx, dy))
            }
        })
    }
}

/// A state whose block's template gave properties of its own before its
/// shape's (`conquest:pine_needles_edge[toggle=2][facing=east]`), as one
/// list in the order of their names; the shape's win.
fn merged(state: String) -> String {
    let Some((id, rest)) = state.split_once('[') else { return state };
    if !rest.contains("][") {
        return state;
    }
    let mut props: BTreeMap<&str, &str> = BTreeMap::new();
    for kv in rest.split(['[', ']', ',']).filter(|kv| !kv.is_empty()) {
        if let Some((k, v)) = kv.split_once('=') {
            props.insert(k, v);
        }
    }
    let list: Vec<String> = props.iter().map(|(k, v)| format!("{k}={v}")).collect();
    format!("{id}[{}]", list.join(","))
}

/// The game's blocks, as the generator laid them before it laid roles.
fn vanilla_set(survival: bool) -> BlockSet {
    let s = |t: &str| t.to_owned();
    let role = |block: &str, shape: Shape| RoleBlock { block: s(block), shape, mix: None, mossy: None };
    let vars: BTreeMap<String, String> = [("log", "{wood}_log"), ("bark", "{wood}_wood"), ("trim", "{wood}"), ("wall", "mud_brick"), ("leaves_block", "minecraft:{leaves}_leaves"), ("mix", ""), ("warm_leaves", "minecraft:birch_leaves"), ("dark_leaves", "minecraft:dark_oak_leaves")].into_iter().map(|(k, v)| (s(k), s(v))).collect();
    let mut woods: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut set = |wood: &str, k: &str, v: &str| {
        woods.entry(s(wood)).or_default().insert(s(k), s(v));
    };
    // The game has no bark stairs, nor wooden walls: the planks and stones
    // that look most like each bark.
    for w in ["oak", "jungle", "mangrove", "acacia"] {
        set(w, "trim", "spruce");
    }
    for w in ["spruce", "dark_oak", "cherry", "pale_oak"] {
        set(w, "trim", "dark_oak");
        set(w, "wall", "polished_blackstone");
    }
    set("birch", "wall", "diorite");
    set("acacia", "wall", "andesite");
    for w in ["crimson", "warped"] {
        set(w, "log", "{wood}_stem");
        set(w, "bark", "{wood}_hyphae");
    }
    // Leaves mixed into a tree's own, here and there, as hand-built trees
    // have.
    let mut leaves: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for (l, m) in [("oak", "dark_oak"), ("dark_oak", "oak"), ("azalea", "flowering_azalea")] {
        leaves.entry(s(l)).or_default().insert(s("mix"), format!("minecraft:{m}_leaves"));
    }
    // A Leaf colour yellower mixes in birch leaves (the game's lighter,
    // yellower green), greener dark oak leaves; where those are the tree's
    // own, oak's; a fixed colour of its own (spruce, cherry, azalea, pale
    // oak) has neither.
    for (l, warm, dark) in [("birch", "", "minecraft:oak_leaves"), ("dark_oak", "minecraft:oak_leaves", ""), ("spruce", "", ""), ("cherry", "", ""), ("azalea", "", ""), ("flowering_azalea", "", ""), ("pale_oak", "", "")] {
        let e = leaves.entry(s(l)).or_default();
        e.insert(s("warm_leaves"), s(warm));
        e.insert(s("dark_leaves"), s(dark));
    }
    let bark = || role("minecraft:{bark}[axis=y]", Shape::Plain);
    let mut roles = BTreeMap::new();
    roles.insert(Role::Trunk, role("minecraft:{log}", Shape::Axis));
    roles.insert(Role::Bark, bark());
    if survival {
        // A block thick, as the game's trees.
        roles.insert(Role::BranchThin, bark());
        roles.insert(Role::Twig, bark());
    } else {
        roles.insert(Role::BranchThin, role("minecraft:{wall}_wall", Shape::Wall));
        roles.insert(Role::Twig, role("minecraft:{trim}_fence", Shape::Fence));
    }
    roles.insert(Role::Flare, role("minecraft:{trim}_stairs", Shape::Stair));
    roles.insert(Role::FlareSlab, role("minecraft:{trim}_slab[type=bottom,waterlogged=false]", Shape::Plain));
    roles.insert(Role::Leaves, RoleBlock { block: s("{leaves_block}"), shape: Shape::Leaves, mix: Some(Mix { block: s("{mix}"), above: 0.62, scale: 0.4, below: 0.0 }), mossy: None });
    roles.insert(Role::Moss, role("minecraft:moss_carpet", Shape::Plain));
    roles.insert(Role::Ground, role("minecraft:rooted_dirt", Shape::Plain));
    roles.insert(Role::GroundLight, role("minecraft:coarse_dirt", Shape::Plain));
    roles.insert(Role::Vine, role("minecraft:vine", Shape::Vine));
    roles.insert(Role::Litter, role("minecraft:leaf_litter", Shape::Litter { amount: s("segment_amount") }));
    roles.insert(Role::Petals, role("minecraft:pink_petals", Shape::Litter { amount: s("flower_amount") }));
    roles.insert(Role::Snow, role("minecraft:snow", Shape::Layers));
    let looks = [
        ("paper_birch", "birch", "birch"),
        ("water_birch", "spruce", "birch"),
        ("red_alder", "acacia", "oak"),
        ("mountain_alder", "oak", "oak"),
        ("oak", "oak", "oak"),
        ("beech", "acacia", "oak"),
        ("pine", "spruce", "spruce"),
        ("willow", "oak", "oak"),
        ("spruce", "spruce", "spruce"),
        ("larch", "spruce", "spruce"),
        ("pale_oak", "birch", "birch"),
        ("poplar", "birch", "birch"),
        ("cherry", "cherry", "cherry"),
        ("acacia", "acacia", "acacia"),
        ("kapok", "jungle", "jungle"),
        ("bush", "oak", "oak"),
        ("azalea", "oak", "azalea"),
        ("fir", "spruce", "spruce"),
        ("redwood", "mangrove", "spruce"),
        ("western_redcedar", "mangrove", "spruce"),
        ("yellow_cedar", "acacia", "spruce"),
        ("rocky_mountain_juniper", "mangrove", "spruce"),
        ("lodgepole_pine", "acacia", "spruce"),
        ("ponderosa_pine", "oak", "spruce"),
        ("whitebark_pine", "acacia", "spruce"),
        ("limber_pine", "spruce", "spruce"),
        ("western_white_pine", "spruce", "spruce"),
        ("western_larch", "mangrove", "spruce"),
        ("tamarack", "spruce", "spruce"),
        ("alpine_larch", "oak", "spruce"),
        ("white_spruce", "acacia", "spruce"),
        ("engelmann_spruce", "spruce", "spruce"),
        ("sitka_spruce", "acacia", "spruce"),
        ("black_spruce", "spruce", "spruce"),
        ("grand_fir", "acacia", "spruce"),
        ("amabilis_fir", "acacia", "spruce"),
        ("subalpine_fir", "acacia", "spruce"),
        ("western_hemlock", "dark_oak", "spruce"),
        ("mountain_hemlock", "dark_oak", "spruce"),
        ("douglas_fir", "spruce", "spruce"),
        ("western_yew", "mangrove", "spruce"),
        ("pacific_dogwood", "oak", "oak"),
        ("bigleaf_maple", "acacia", "oak"),
        ("douglas_maple", "spruce", "oak"),
        ("vine_maple", "oak", "oak"),
        ("arbutus", "stripped_mangrove", "azalea"),
        ("black_hawthorn", "spruce", "oak"),
        ("cascara", "spruce", "oak"),
        ("garry_oak", "dark_oak", "oak"),
        ("pacific_crab_apple", "spruce", "oak"),
        ("choke_cherry", "spruce", "oak"),
        ("pin_cherry", "mangrove", "oak"),
        ("bitter_cherry", "mangrove", "oak"),
        ("black_cottonwood", "spruce", "oak"),
        ("balsam_poplar", "oak", "oak"),
        ("trembling_aspen", "birch", "birch"),
    ];
    let looks = looks.into_iter().map(|(habit, wood, leaves)| (s(habit), Look { wood: s(wood), leaves: s(leaves), ..Look::default() })).collect();
    let (id, name) = if survival { ("vanilla_survival", "Vanilla · Survival") } else { ("vanilla_detailed", "Vanilla · Detailed") };
    BlockSet { id: s(id), name: s(name), experimental: false, requires: Vec::new(), fine: !survival, vars, woods, leaves, roles, props: BTreeMap::new(), facing_in: Vec::new(), tubes: None, looks }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_fall_back_to_their_parents() {
        let set = BlockSet::vanilla(true);
        for r in Role::ALL {
            assert!(set.role(r).is_some(), "{r:?} has a block in Survival");
            // Every chain ends.
            let mut k = 0;
            let mut at = Some(r);
            while let Some(x) = at {
                at = x.parent();
                k += 1;
                assert!(k < 8, "{r:?}");
            }
        }
        assert_eq!(set.role(Role::Root), set.role(Role::Bark));
        assert_eq!(set.role(Role::Needles), set.role(Role::Leaves));
    }

    #[test]
    fn templates_take_the_wood_and_leaves() {
        let d = BlockSet::vanilla(false).resolve("crimson", "warped_wart_block");
        let none = |_: usize| None;
        assert_eq!(d.state(Role::Trunk, Cell { axis: 0, ..Cell::default() }, &none, false).as_deref(), Some("minecraft:crimson_stem[axis=x]"));
        assert_eq!(d.state(Role::Root, Cell::default(), &none, false).as_deref(), Some("minecraft:crimson_hyphae[axis=y]"));
        let o = BlockSet::vanilla(false).resolve("oak", "oak");
        assert_eq!(o.state(Role::Twig, Cell::default(), &none, false).as_deref(), Some("minecraft:spruce_fence[east=false,north=false,south=false,waterlogged=false,west=false]"));
        assert_eq!(o.state(Role::Leaves, Cell { distance: 3, ..Cell::default() }, &none, true).as_deref(), Some("minecraft:dark_oak_leaves[distance=3,persistent=true,waterlogged=false]"));
        let m = BlockSet::vanilla(true).resolve("oak", "conquest:ash_tree_leaves");
        assert_eq!(m.state(Role::Leaves, Cell::default(), &none, false).as_deref(), Some("conquest:ash_tree_leaves[distance=1,persistent=true,waterlogged=false]"));
        assert!(m.mix(Role::Leaves).is_none(), "no mix for a mod's leaves");
        assert_eq!(m.state(Role::Twig, Cell::default(), &none, false).as_deref(), Some("minecraft:oak_wood[axis=y]"));
    }

    #[test]
    fn needle_plates_face_as_their_block_wants() {
        let json = r#"{"id":"m","name":"M","roles":{
            "Leaves":{"block":"{leaves_block}","shape":"Leaves"},
            "Needles":{"block":"{plate}","shape":"Facing","mix":{"block":"{plate_b}","above":0.5,"scale":0.5}}},
            "leaves":{"m:pine":{"plate":"m:edge[toggle=1]","plate_b":"m:edge[toggle=2]"},"m:spruce":{"plate":"m:branch[toggle=1]","plate_b":""}},
            "facing_in":["m:branch"]}"#;
        let set: BlockSet = serde_json::from_str(json).unwrap();
        let none = |_: usize| None;
        let east = Cell { facing: (1, 0), ..Cell::default() };
        let pine = set.resolve("pine", "m:pine");
        assert_eq!(pine.state(Role::Needles, east, &none, false).as_deref(), Some("m:edge[facing=east,toggle=1]"));
        assert_eq!(pine.state(Role::Needles, east, &none, true).as_deref(), Some("m:edge[facing=east,toggle=2]"));
        // Its facing towards the trunk.
        let spruce = set.resolve("spruce", "m:spruce");
        assert_eq!(spruce.state(Role::Needles, east, &none, true).as_deref(), Some("m:branch[facing=west,toggle=1]"));
        // Leaves with no plate keep their block.
        let oak = set.resolve("oak", "m:oak");
        assert_eq!(oak.state(Role::Needles, east, &none, false).as_deref(), Some("m:oak[distance=1,persistent=true,waterlogged=false]"));
    }

    #[test]
    fn a_set_reads_back_as_it_was_written() {
        for survival in [true, false] {
            let set = BlockSet::vanilla(survival);
            let json = serde_json::to_string(set).unwrap();
            let back: BlockSet = serde_json::from_str(&json).unwrap();
            assert_eq!(&back, set);
        }
        // A mod's set, as a pack writes it.
        let json = r#"{"id":"m","name":"M","fine":true,"roles":{
            "Trunk":{"block":"m:{wood}_log","shape":"Axis"},
            "Branch":{"block":"m:{wood}_branch","shape":{"Connected":{"sides":["east","north","south","up","west"]}}},
            "Stump":{"block":"m:{wood}_stump","shape":{"Thickness":{"prop":"layer","values":["5","1","4","2","3"]}}},
            "Leaves":{"block":"m:{leaves}","shape":"Leaves"}},
            "props":{"m:old_leaves":["distance","persistent","age"]}}"#;
        let set: BlockSet = serde_json::from_str(json).unwrap();
        let r = set.resolve("ash", "ash_leaves");
        let beside = |s: usize| (s == 4 || s == 1).then_some(Role::Trunk);
        assert_eq!(r.state(Role::Twig, Cell::default(), &beside, false).as_deref(), Some("m:ash_branch[east=false,north=false,south=false,up=true,waterlogged=false,west=true]"));
        assert_eq!(r.state(Role::Stump, Cell { thickness: 0.5, ..Cell::default() }, &beside, false).as_deref(), Some("m:ash_stump[layer=4,waterlogged=false]"));
        assert_eq!(r.state(Role::Stump, Cell::default(), &beside, false).as_deref(), Some("m:ash_stump[layer=3,waterlogged=false]"));
        assert_eq!(r.state(Role::Root, Cell::default(), &beside, false).as_deref(), Some("m:ash_branch[east=false,north=false,south=false,up=true,waterlogged=false,west=true]"));
        // Leaves without `waterlogged`.
        let r = set.resolve("ash", "old_leaves");
        assert_eq!(r.state(Role::Leaves, Cell::default(), &beside, false).as_deref(), Some("m:old_leaves[distance=1,persistent=true]"));
    }
}
