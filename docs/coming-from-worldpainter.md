# Coming from WorldPainter

[← Guide](guide.md)

Massif is made to take over from WorldPainter: it opens your `.world`
files and your `.layer` files, reads your custom brushes in place and runs
your scripts. Most of WorldPainter's tools are here under the same name or
a close one. This page says where each one is.

## Start as in WorldPainter

The first time Massif starts, it asks **Coming from WorldPainter?**

- **Yes, set it up like WorldPainter** opens the **WorldPainter**
  workspace. The 2D map is big in the middle, the tools are on the left
  (with Tool Settings and Brush Settings under them), and Terrain, Layers
  and Brushes are on the right. It also switches the keyboard shortcuts to
  WorldPainter's. Once a map is open, a short tour of eight steps shows
  where your tools are.
- **No, I'm new to both** keeps Massif's own layout and its tour.

You can change either choice at any time:

- the **WorldPainter** tab, at the end of the World side's workspaces,
  shows the workspace;
- **Settings ▸ Keyboard ▸ WorldPainter** sets the shortcuts;
- **Help ▸ Where are my WorldPainter tools?** shows the tour again.

The tool cards also say what WorldPainter calls each tool ("In
WorldPainter: Height, Raise Mountain, Raise Pyramid").

Nothing is taken away. The 3D view and the node graph stay one click away:
pick them as an area's editor, or switch to the **Terrain** side at the
top left.

## Where each thing is

| WorldPainter | Massif | Where |
|---|---|---|
| Open a `.world` | **Open…** (`⌘O`) or **Import WorldPainter World…** | File menu, top bar, home screen. The `.world` is only read: save your work as a `.massif` |
| New World | **New World…** (`⌘N`) | File menu, home screen |
| Import ▸ Height map | **New World from Height Map…** | File menu, home screen |
| Import ▸ Existing Minecraft map | **Import Minecraft World…**: see [Importing a Minecraft world](import-minecraft.md) | File menu, home screen |
| Height (`⌥H`), Raise Mountain (`⌥M`), Raise Pyramid | **Raise / Lower**; the brush gives the shape | Tools ▸ Sculpt terrain; shapes in Brushes |
| Smooth (`⌥S`), Flatten (`⌥A`) | **Smooth**, **Flatten** | Tools ▸ Sculpt terrain |
| Path | **Path** | Tools ▸ Sculpt terrain |
| Pencil (`⌥P`), Spray Paint (`⌥R`) with a terrain | **Paint terrain** | Tools ▸ Paint; terrain in the Terrain panel, every block in Blocks |
| Fill | Select the area, then paint it; or **Auto paint** for the whole map by rules | Tools ▸ Select, Edit menu |
| Paint a biome; Automatic Biomes | **Paint biome**; **Auto biome** | Tools ▸ Paint; Biomes panel |
| The Layers palette (Frost, trees, plants, Resources…) | The **Layers** panel and the Decor tools: Ground cover, Objects, Tree sizes, Underground pockets, Combined layer | Right of the WorldPainter workspace |
| Custom layers, Import layer (`.layer`) | **Import WorldPainter layer…** | Top of the Layers panel |
| Custom terrains and materials | Every block of the game and of your mods; block palettes; a terrain's settings (Noise, Blobs, Layers) | Blocks panel; Terrain panel ▸ right-click ▸ Settings…; Settings for mods |
| Brushes, custom brushes folder | **Brushes**, in sections (WorldPainter's brushes folders are read in place) | Brushes panel |
| Brush intensity `1`–`0`, rotation `⌥3` `⌥4` `⌥9` | The same keys | Brush Settings |
| Flood (`⌥F`) | **Flood** | Tools ▸ Water |
| Sponge | **Flood** with `Shift` and the right button, or **Water brush**'s right button | Tools ▸ Water |
| River layer | **River**, and **Edit ▸ Whole map ▸ Rivers** | Tools ▸ Water, Edit menu |
| Select, Select with Brush | **Rectangle**, **Ellipse**, **Lasso** and **Selection brush**; `⌘A`, `⌘D` | Tools ▸ Select, Edit menu |
| Text, Annotations | **Annotations** | Tools ▸ Paint |
| Caverns, Chasms, Tunnel layers | **Caves…**, and levels | Edit menu, Levels panel |
| Global Operations | **Whole map** | Edit menu |
| Populate (left to Minecraft on export) | **Populate whole map…**: the game's trees, plants, ores and villages laid by Massif, as layers and structures you can change | Edit menu |
| World and dimension properties | Name, seed, sea level and size | Info panel |
| 3D View | The **3D View** and **3D Sculpt** editors | 3D and 3D Sculpt workspaces |
| Export (`⌘E`) | **Export to Minecraft…** | File menu, top bar |
| Export ▸ Height map | **Export Height Map…** | File menu |
| Scripts | **Run Script…**: WorldPainter's `.js` as they are, or Massif's Lua | File menu ([Coming from WorldPainter scripts](coming-from-worldpainter-scripts.md)) |
| Undo `⌘Z`, Redo `⌘Y`, zoom `⌘+` `⌘−` `⌘0`, light `R` `L` | The same keys with the WorldPainter shortcuts | Settings ▸ Keyboard |

On Windows and Linux, `⌘` is `Ctrl` and `⌥` is `Alt`.

## What your layers become

A `.world` keeps its terrains and its layers apart, as WorldPainter does.
Your terrains, custom ones included, stay the map's terrains, and each layer
becomes a layer of the Layers panel, painted where it was:

- **Custom ground covers** (a block of water, snow layers, Conquest
  Reforged's grass layers…) become ground covers of their blocks, as high as
  they are thick. One that takes the place of the top of the land lies on
  the ground lowered under it. A cover set **Smooth** in WorldPainter is
  exported as WorldPainter does: its thickness over the ground's precise
  height, its blocks of layers and slabs ending in that height's eighths
  (other blocks of its mix stay whole), in the water too, so slopes are
  ramps rather than steps. A mix of **blobs** lays each of its blocks where
  WorldPainter's export lays it, to the block, and grass under an opaque
  layer becomes dirt as there. So does a **custom terrain** of blobs, and a
  cover of blobs made the ground's own, until you change its blocks or its
  mix in Massif.
- **Ground covers of water** become the map's water, which the 2D map, Flood
  and the water tools know. One that takes the place of the ground (a river)
  is dug as deep as WorldPainter digs it, shallower towards its banks where
  its edge says so. One that stands over the ground is the map's water where
  it holds; where it would run off (a stream painted down a hillside) it
  stays a ground cover of water blocks, laid as WorldPainter lays them. As in
  WorldPainter's worlds, the game may let those run once a block beside them
  changes.
- **Smooth covers of plants** that sit on layers (Conquest Reforged's
  grasses, alone or mixed with leaves, branches and bare ground, as an
  undergrowth is) stand on the covers of layers laid with them, each plant
  as high as the layers under it. WorldPainter lays its plants before its
  layers, so that maps made for the mod have these covers two blocks thick,
  the layers taking the lower one: Massif takes that block off their
  thickness. See [How close the export is to
  WorldPainter's](#how-close-the-export-is-to-worldpainters).
- **Every layer of a block stays on it**, with its own intensity, as
  WorldPainter keeps them: a block with a forest at 50 %, bushes at 15 %
  and three ground covers keeps all of them. Covers lie over each other as
  WorldPainter lays them (custom ground covers on the ground, plants on
  them, frost over everything), and the export grows each in turn; each
  tree layer stands its trees thinned to its intensity there. The Info
  panel lists them all; rubbing one out leaves the others, and painting a
  layer over the block takes the place of all of that slot's.
- **Covers of layers** — ground covers whose blocks are the layers of a
  block (`conquest:grass_block_layer[layers=3]`, snow layers, covers mixing
  several of them) — come in at the heights you choose as the world is
  imported. Before the world is read, the import asks for the mods it uses
  (the game's version, the mods' jars or a modpack's instance, remembered
  for next time), then for one of three results:

  | | Layers | Bare ground | Where layers end |
  | --- | --- | --- | --- |
  | **Smooth, lower** (at first) | one block lower than in WorldPainter; by up to half a block more or less where the top stays a whole block, mostly in the water and beside it | its precise height, up to half a block over or under WorldPainter's | level |
  | **Smooth, same heights** | where WorldPainter puts them | WorldPainter's whole blocks, with layers added on top | an eighth of a block |
  | **As WorldPainter** | where WorldPainter puts them | WorldPainter's whole blocks | a step, half a block to a block and a half |

  Choose one of the last two when builds made on WorldPainter's export are
  to be joined to Massif's. **Smooth, same heights** never takes a block
  away nor moves one: bare ground gets up to seven eighths of layers (half
  slabs where its block has no layers), and up to eleven in the three
  columns beside a cover, rising to meet it. Ground under a plant, under
  frost, under an object or under water stays as WorldPainter has it. Its
  switch **Never lower the ground**, turned off, lets the bare ground
  follow its precise height instead, up to half a block over or under
  WorldPainter's; the same switch is in **Edit ▸ Smooth terrain…**.

  With **Smooth, lower**, the covers of layers are made the ground's own:
  grass layers over stone take the place of the top block of stone, with
  stone under them, and a grass block where they are more than a block
  high. With the other two they stay covers, on the blocks you painted
  under them, and are listed first in the import report, ticked, whether or
  not Conquest Reforged is read in
  the Blocks panel (the map's own blocks are known). **Make them the
  ground's own** turns those
  you keep ticked into the land itself: the cover's layers take the place
  of the top of the land, whatever `layers` its blocks say, the ground
  keeping its precise height, and its top becomes
  the full block they are layers of, as the mods' recipes and names tell it
  (Conquest's slabs by eighths, `*_slab[layers=N]`, count too) (its terrain
  stays when its top already has all the cover's blocks). A cover of the
  layers of several blocks makes one terrain of those blocks, mixed in the
  cover's weights, over the strata of the terrain it lies on most: one
  terrain a cover, never one for each cover and terrain it lies on nor one
  a block. Where two covers of layers were laid on the same blocks, the
  last laid makes the ground, as in WorldPainter, and neither is left
  beside it. Layers or slabs of leaves, branches and wood (fallen
  `dead_cypress_leaves_slab` in an undergrowth) lie on the ground: their
  cover stays a cover. Smooth terrain then lays layers on the whole
  map, the ground with no cover too (half slabs on a block that has no
  layers, as the green terracotta of steep slopes), so that ground that had a cover and
  ground that had none meet level, with no seam a block high where the
  cover ended (WorldPainter lays the cover over the ground, a block higher
  than the ground beside it); the map, the 3D view, the
  brushes and the smoothing all follow. It is one step to undo. Layers of
  a block that has no full block of its own (`grass_and_sand_layer`) use
  eight of them as their full block; a mix's other blocks (small stones)
  stay a cover, and plants or frost painted over the layers stay. **Edit ▸
  Covers of Layers to Ground…** does the same at any time.
- **Forests, tree pack layers and custom object layers** become tree and
  object layers with about as many trees as WorldPainter's export stands:
  the import plays WorldPainter's placement with your objects' own shapes
  and sets the spacing and density that match, at every strength you
  painted.
- **Plant layers, Frost, Lava, Void, Annotations, pockets, combined
  layers, caves, tunnels and River** come as described in
  [Layers](layers.md).

### How close the export is to WorldPainter's

Massif's export of an imported map is checked block by block against the
export WorldPainter itself makes of it, on pieces of a real map made for
Conquest Reforged and on a small one at every test. That is what **As
WorldPainter** gives as you import: both the layers and the bare ground at
WorldPainter's heights. **Smooth, same heights** keeps all of that and only
adds layers on the bare ground. With **Smooth, lower**, the layers and the
plants on them stand a block lower, in the land itself, and the bare ground
moves by up to half a block. What still differs, and why:

- a mix of **noise** is drawn anew at every WorldPainter export, so that
  two of its own exports differ too: the same blocks in the same shares,
  as finely mixed, not at the same places.
  Massif's own exports are the same each time;
- where a cover of plants two blocks thick has **no layers under it**,
  WorldPainter piles two plants, the upper one in the air: Massif stands
  one, on the ground;
- a cover or a custom terrain of **blobs painted in several dimensions** has
  the surface's blobs in the others too, where WorldPainter gives each
  dimension its own;
- a **custom terrain** is three to seven blocks deep, where WorldPainter's is
  about four: the rock starts a little lower;
- the **grass blocks buried** in such a terrain become dirt in WorldPainter;
  Massif lays them as the terrain says;
- WorldPainter writes on a few blocks of mods a **property of its own**
  (`data_value`, on Conquest's mud), which Massif leaves out;
- the **edges of ground covers** that grow thinner towards them are followed
  for water laid into the ground, to the block for a linear edge five blocks
  wide on a river two to four blocks deep, within about a block for the
  other shapes and sizes. Covers of other blocks are as thick up to their
  edge;
- a **river dug on a slope** has its banks or its level put right where its
  water would run out;
- **trees and objects** are about as many as in WorldPainter, not the same
  ones at the same places. As there, a custom object layer stands none where
  one of its solid blocks would take the place of a layer or a plant of a
  smooth cover: trees raised by a block stand on layers one block high, not
  where the layers are higher or a plant grows on them. Such a map imported
  before 1.6 keeps its trees until it is imported again.

Your **overlay images** (View ▸ Overlays) become reference images, at the
same place, scale and opacity. Their files are looked for where WorldPainter
had them, then by name beside the `.world`; one not found keeps its place,
and **Find its file…** in its settings links it again.

**Custom biomes** come in as biomes of the map, painted where they were
and exported by their names, which are their ids
(`terralith:alpine_highlands`): the game shows them with the data pack or
mod that defines them. One named otherwise keeps its name, its id made of
it. Right-click a biome of the map in the Biomes panel to rename it or
set its colours (on the map, and of grass and leaves in the 3D view and
True Colour). **Custom annotation layers** become annotation layers of the
map, with their name and colour, each a layer of its own that overlaps the
others as in WorldPainter (a block marked by three keeps all three), in the
WorldPainter palette they were sorted into, each shown or hidden on its own.
So do the layers set not to be exported (placeholders): they become
annotation layers of their name, never exported either. Every custom layer keeps the colour WorldPainter shows it
in (on the map and in the Layers panel), and a ground cover its opacity.
So does a custom terrain given a colour in WorldPainter, as if set with
**Map colour** in its right-click menu (**Auto** gives it its blocks'
colour); one without is shown in the mean colour of the blocks it mixes.
The surface's **Cover steep terrain** comes on or off as it was (File ▸
World Information… sets it).

The import report lists any layer that was not carried over, and any
overlay image not found. It is kept with the map: **File ▸ Import
Report…** shows it again, its covers of layers included.

## What Massif adds

- **A 3D view** of the world as it will stand in the game, redrawn as you
  paint, and **3D Sculpt** to build, dig and walk in it.
- **The Terrain side**: a graph of nodes that grows relief and erodes it,
  then sends it to the map ([Terrain graphs](terrain-graphs.md)).
- **Smooth terrain**: slabs, stairs and layers on top of the land
  (**Edit ▸ Smooth terrain…**).
- **Scripts in Lua** with Massif's own API, beside WorldPainter's
  ([Scripts](scripting.md)).
- Workspaces you arrange yourself, save points, a survival check of the
  map, the relief of real places, and more: see the [Guide](guide.md).
