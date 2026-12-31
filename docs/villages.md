# Villages and buildings (preview)

Massif 1.6 brings villages and buildings you place yourself on World's map:
a village laid out on the map by the steps of its pack, its roads drawn
and its districts painted, then its buildings selected and edited one by
one or as a whole. This first
version is a **preview**: the tools, the selection, the Building Designer
and saving are in place, but the blocks a building is made of are a
placeholder — plain walls, floors, windows, a door and a roof per cell —
until the Architecture Packs' generators come. The interface says
**Preview** wherever that is so.

The direction behind it is `docs/villages-design.md`.

## Three tools

What is built has three tools, side by side in **Buildings** in the Tools
panel, and all their settings are in Tool Settings:

- **Structures** places one structure: the game's, its villages among them,
  the Workshop's, your schematics.
- **Villages** generates a village of a Village Pack, and works on it.
- **Selection** picks anything placed: a house, a road, a village's square,
  a structure, in a village or not. Drag it to move it; **R** turns
  it, **⌘C** and **⌘V** copy and paste it, **Delete** takes it away, each a
  step to undo. A square moved rebuilds its village there. With
  nothing selected, Tool Settings lists what stands on the map: a village
  folded over its buildings, then the buildings and structures on their own;
  a click on a row selects it and glides the map to it.

While one of them is in hand, **Brush Settings** right under Tool Settings
folds to its header and leaves it its room.

### Villages: a village in two clicks

Take the **Villages** tool and click on the map: the square goes
there and the village is built round it. The click and its build are one step
to undo.

- Before the first click, Tool Settings shows the **Village Packs** as
  pictures, the last used in hand: first
  **Medieval**, Massif's own pack (a church facing the square, of two
  models, the town hall beside it, a chapel one time in two in villages of
  40 buildings or more, up to four market stalls in rows along the square's free sides; its
  houses are built from cells, timber-framed, of three wealths: poor on a
  cobblestone plinth and middle on stone bricks under oak roofs, rich of
  stone under deepslate tiles with a porch and a lantern; with awnings,
  shutters and flower boxes; their roofs step out every third row and
  meet in valleys; three timber, lime and half-timbered houses built by
  hand among them, three in ten; a forge, a bakery and a mill on high
  ground, a stable on the outskirts, and in larger villages a tavern by
  the town hall, a manor at the edge, one or two watchtowers and a
  fountain in the middle of the square instead of the well), then
  **Japanese** (a village of cherry trees grown round a temple's
  forecourt, the sandō its main road: the hondō
  facing the forecourt, a pagoda beside it, a bell tower, a torii and a
  gate, minka and machiya along the lanes, a tea house, a chōzuya, a
  well, yatai on the forecourt, stone lanterns along the roads),
  then those installed from the Workshop and the folders added with **Add a
  pack…**.
- Under them, or under the village once it is started, are the steps of its
  layout (see [Village packs](village-packs.md)) as a checklist. No outline
  is drawn first: the first step drawn starts a new village of the pack,
  and the village spreads over what is drawn, 16 blocks round its roads
  and zones. **New village** starts another one.
- Every pack's checklist ends with **Area**, an optional zone: painted
  with the Brush, it is where the village may grow, its outline following
  the patch painted its square stands in, else the largest (a patch
  touching it only corner to corner is apart), and the village built in it
  alone, never in a hole or a notch rubbed out of it; rubbed out, the village
  grows again in a square round what is drawn. Its districts are painted
  apart from it and lie in it. A village grown from its square
  grows over all of its Area, out to its farthest lobes: its lots and
  paths are sought in the whole of it, the nearer the square the likelier,
  along the roads drawn in it, and it holds as many houses as the Area
  does (one to 500 blocks of it at 60 %, 120 at most) unless Buildings
  says otherwise. Its steps drawn otherwise once it is built (its Area
  painted, a road drawn), the panel says it has changed since it was
  built.
- The checklist: red, a required step not drawn yet (**Build the village**
  waits for it); yellow, drawn but off the pack's ideal values (main roads
  too close, a district too large, a road across water), which still
  builds; green, done, or made by Massif when left empty; the accent colour, an
  optional step you may add (inner walls, gates, a poor district). A click on a step
  takes it in hand and says what to draw; what is drawn for each step
  shows on the map in the step's colour: roads as lines (main ones wider),
  walls as dashed closed lines, zones painted, a square or a gate as a
  ring.
- With a step in hand the map draws it. A **road**: click its points,
  then click the last one again or press **Enter** (**Esc** drops it); a
  point clicked within 5 blocks of a road or wall already drawn joins it,
  so a lane starts on its main road. Its corners are rounded by the
  village's **Curves** (below), on the map as it will be built, its points
  shown where they were clicked. **Walls**: click round the area and
  click the first point to close them; points that barely turn are
  dropped, so the walls run in straight lengths. A **zone**: paint it
  with the **Brush** (its size in Tool Settings), in cells of 4 blocks;
  **Shift** or the right button rubs out, and painting over another zone
  takes the cells from it. A **square** or a **gate**: a click places it,
  on a road if near one. The right button on a road, a wall or a point of
  the step in hand deletes it. Each is one step to undo.
- **Build the village** lays the village from what you drew: its roads
  are the main and secondary roads drawn (lanes off the main ones when no
  secondary road is drawn), its squares those placed (else one in the
  middle of the first main road), its ramparts the walls drawn, with a
  gate at each gate placed and wherever a road drawn goes through. Each
  painted zone builds what its step says: the pack's buildings for that
  zone (a rich district's manors and cathedral, a harbour's houses) only
  there, as tight or airy as it asks, and lanes into the parts of it no
  road comes near. A pack that asks only for a square grows the
  village round it, as far as the pack says: its centre first (a church
  facing the square, a town hall beside it), then the rest as its people
  would walk it. Its 2 or 3 roads out come first, where the land climbs
  least, each from the square. Then its houses, one at a time: each on
  the best free lot by a road (the busier the road and the nearer the
  square, the likelier), turned now and then with its gable to the road,
  or farther out where a new lane will lead; its lot keeps room for the
  house and its garden. A house by a road has a short straight path from
  its door to it (or none, its door on the road), never round a corner
  nor along the road; one farther out has its own lane to the nearest
  road, going round the houses and gardens already there rather than
  across them, in straight runs and diagonals two blocks wide, with no
  jog of a single block. Each road takes its
  rank from the trips that use it, every trip going on to the square:
  the busiest is the main road (wide, of solid gravel, lanterns along
  it), then the streets, the lanes, and footpaths a block wide to the
  houses only one family uses; a path near a road takes that road
  rather than run beside it. So the village is dense along its busy
  roads and thins out at its edges, its roads out narrowing as they
  leave it. Its gardens, its fields and the ground between are laid once
  its houses and roads stand (see [The land of a village](#the-land-of-a-village)).
  The church and the town hall always stand
  on the square, facing it, even on steep land or over a lane, which
  then goes round them. The square, its corners rounded and its rim
  ragged, lies at the height of the land, graded smoothly, its stalls on
  it at its level. Paths follow the ground, smoothed, a block at most
  from one to the next, their blocks side by side (never corner to corner);
  every door has a path to it, joined to the streets as every lane cut
  short by the buildings is, and each building's
  door stands at the height of the path in front of it, the land under
  the rest levelled. Buildings face the roads on levelled ground, standing
  back a few blocks where a road runs at an angle; props line the roads.
  Buildings outside the walls stay, as a town's suburbs. What it
  lays is the village's own: built again, it replaces it (but for the
  buildings you moved, turned or locked, which stay where you put them),
  and deleting the village takes it away with the land it levelled given
  back. A built village keeps its whole area when a terrain is applied.
  The 2D map draws its streets as pale ribbons three blocks wide.

### Working on a village

A menu at the top of Tool Settings names the village worked on, among those
of Village Packs on the map; another one picked there glides the map to it,
and with no step in hand a click on a village takes it too. **New village**,
beside it, starts another: nothing is on the map until its first step is
drawn. Under the menu a line says where the village stands: steps missing
(red), ready to build, built with its number of buildings (green), or
changed since it was built (yellow). Then come its steps, a row each (a dot
of where it stands, how many or Add; the step in hand's hint under its row).
A step that takes only one reads **Move point** once placed: a click on it,
then on the map, moves it. A square is refused under water or
outside the village. **Esc** puts the step in hand down.

**Build as you draw**, on at first, builds the village as soon as what its
pack requires is drawn, and again each time a step or a setting is changed,
once the pointer is let go: the change and its build are one step to undo.
Changes made while it builds go in the next build, which follows at once:
what was under way is of a village that is no more, and is dropped. Off,
the village waits for **Build the village** (**Build it again** once built). The die beside it
draws another village of the same settings, and the ⋯ menu has **Rename**,
**Show it on the map** and **Delete**.

A layout saved with the former Villages panel gives its room to the panel
beside it, or shows Tool Settings there if it had none. A village
of the former example pack, Bourg, keeps what it built and is built with
Medieval when built again. Glass panes, iron bars, fences
and walls of a pack's schematics are joined to their neighbours as the game
joins them, whatever joins they were saved with (none, from a script, or a
pane turned into its wall).

Its own settings, over its pack's, are under that, the same with the village
selected: Buildings, Wealth, Walls, Pack and Built of at once, the others folded
under **More settings**.
**Density** (20 % sparse to 100 % dense: at 100 % the lots stand side
by side, at 20 % with 5 blocks between them and the village spread
farther out; with Buildings left as it comes, it also makes the village
hold fewer or more houses), **Buildings** (how many, as far as its area
has room; the arrow puts it back to as many as its land and roads
hold), **Wealth**
(Poor, Mixed or Rich: from small cottages to large houses and manors),
**Roads** (its pack's width, or 3, 5 or 7 blocks), **Curves** (how much
the corners of its roads drawn are rounded: 50 % in a new village, 0 %
as drawn, which a village made before this setting keeps until it is
changed), **Gardens** (as its
pack says, on or off), **Fields** (how much of the open land round its
houses is worked: 80 % unless changed, none at 0 %) and **Draw** with a
die for another one. Changed
after it was built, it says so: **Build it again** builds it with them.
Under that, the panel says what one would not expect: how many buildings
its land has room for when that is fewer than asked, how many were left out
because no path inside the Area leads from their door to the square, that
an Area painted in patches is built only in the one its square stands in,
and how many buildings **moved by hand stay in place** (or locked, or
designed), those outside the Area counted. A building you moved, turned, locked or designed is kept by
every build, wherever the Area is painted next; one you only clicked is not
moved. **Let the village move them** builds it again with its own places
for those moved or turned, in one step to undo.
Its **Walls**, an enclosure from a wooden fence to ramparts, run round
what it built, unless walls are drawn for it.
A corner is rounded to an arc: the longer its two sides, the wider the
bend, and the sharper the corner, the further from its point, 12 blocks
at most. The bend stays in the Area painted and by the square and the
gates its road goes through; a lane drawn up to it still meets it.
**Built of** says what it is built of. **The land's blocks**, which every new
village has, reads the ground up to 224 blocks round its square, what is
near weighing most: the rock that shows, or lies under the soil, takes the
place of its pack's stone in plinths, walls, corners and paving (sandstone
in the sand, calcite and diorite on pale rock, granite, andesite, tuff,
deepslate, basalt, bricks of mud on clay), and the tree painted most round
it takes the place of its woods. Where trees stand thick, many houses have
walls of boards; where rock shows and trees are few, walls of stone; in bare
sand or rock, roofs are tiled. Its roads are of the broken stone of the
place. The same map gives the same village; blocks no rule knows, a mod's
among them, stay as the pack has them. **Its pack's blocks** keeps the pack's own,
and so does every village saved before this setting, until it is changed. A
village built near a larger one that was built from the land takes some of its fashion too: a
share of its houses, seven in ten at most, have the woods and the walls of
the larger one, on foundations of their own stone. Whichever is built first:
a larger village built near passes its fashion to the smaller ones there
already, whose houses change blocks where they stand, but for a village or a
house locked, and a house moved or made over by hand. The game's own villages
keep their blocks.

Once the blocks of a mod that has some for villages are read (Conquest
Reforged), **Built of** offers them too: the walls, frames, roofs, roads and
squares take the mod's closest blocks: plaster, beams, shingles, thatch,
slates, flagstones, chosen after the land's stone and wood (**after the
land**) or after the pack's (**after its pack**). What the mod's list has no block for stays the game's, as do doors,
beds, chests and workstations. The choice is saved with the village; where
the mod is not read when the map is opened again, its settings say so, and
its blocks are kept. With one of the first two choices, it is the game's blocks
once more. The roads of **Join the villages** follow the village whose ways they
take.

Two rows say it all: **Pack**, whose village it is, and **Built of**, in what.
With Conquest Reforged read, a third people joins the packs, **Desert**, which
builds in its blocks alone; for the Medieval and the Japanese packs, **Built
of** offers it as one choice, since their own rules pick each block.

With Conquest Reforged's blocks, three peoples build by rules of their own,
along the same roads the village would have had anyway:

- **The Medieval pack** has rows of houses by its main street
  and its square: ground floors of stone, some with arcades, jettied storeys
  of timber on their joists, dormers; further out they stand apart, in
  gardens, before fields. From eight houses up it has a church (a gabled
  portal, a rose window, bell openings, buttresses, traceried windows), from
  fourteen a town hall over its arcade, from eighteen a watch tower, and a
  market of covered stalls round a cross and a well.

- **The Desert** is a town of mud walls, whatever the land it is on: closed houses wall to wall round their courts, lanes three wide with
  rooms, arches and cloths over them, a market round its well, a caravanserai
  from sixteen houses up, wind towers. Where it ends, walled gardens are
  watered by a channel under date palms, and the earth is trodden out into
  the sand; no grass and no hay.
- **The Japanese pack** keeps its temple, pagoda, gates and bell tower, and
  has town houses in rows by its lanes, larger ones in walled gardens, a
  shrine, stone lanterns, bamboo, cherry trees, and rice in flooded terraces
  where the land is flat enough.

**Wealth** changes their plans, not only their finish. A poor village is
low: cottages of a room or two under thatch, one storey nearly all, no town
hall and no tower, lanes of earth (in the sand, small houses of bare mud with
no tower and no caravanserai). A rich one has houses of two and three
storeys, stone ground floors, more arcades and dormers, lanes laid with
stone and walls round its gardens; Japanese, white plaster and more large
houses in their gardens; in the sand, large houses round their courts with
wind towers.

Each of their houses is a plan of cells, as in the game's blocks: the
**Building Designer** opens it, and draws it again by its village's rules
with a storey more or a cell less. A plan those rules have no house for (a
room over nothing) is drawn cell by cell, in the same wood and stone. What a
village has one of (church, town hall, watch tower, market stalls,
caravanserai, temple, shrine) is drawn whole: it moves, turns and is deleted
like any building, and the Selection says that it has no cells to edit.

**Join the villages**, under the settings once two are built, lays the roads
people would walk between them. Each village has a land of its own, what one
walks to from its square: larger for a larger village, less far up a slope
or over water. Where two lands touch and people enough would go from one to
the other (more for larger villages, fewer the farther they are), there is a
road, on the way that costs them least: round a hill or through its pass,
over a river by a bridge, never through a house, a garden or a field. The
pairs with most trips come first and the others take their roads where that
is shorter, so roads branch, and one that serves several villages is wider.
Each is a path like the Path tool's, named after the two villages it was
laid for, of earth and gravel on the green and of dried mud in the sand. The
button pressed again lays them anew in place of the last ones, the same where
nothing changed; it is one step to undo.

The Medieval pack's houses are of three wealths: 27 hand-built houses (nine poor, nine middle, nine rich) make seven in ten, the others come from its house grammar; the rich ones stand by the square and the poor ones out on the edges, and lanes are joined by cross lanes halfway out. Houses take every stretch of street they fit along each side, A village's **Houses** setting picks which: **Editable** (the default) lays only the houses of its grammar, each a building of 5×5 cells that **Another draw** and the **Building Designer** work on, with the same blocks as before; **Hand-built** only the 27 built by hand (models, which neither changes); **Mixed** both, seven in ten built by hand. A house rerolled or designed, or whose type, wealth or seed is changed in its settings, is kept when its village is built again, and so is a building copied and pasted into it. The church, town hall, chapel, manor, tavern, forge, bakery, mill, stable, watchtower and stalls stay models.
each side on its own, the margin between two neighbours counted once: 1
to 3 blocks apart in a dense village, wider where it is airier and out on
its edge, a straight way kept from each door to its street. The streets
grow until the houses asked for (Buildings) have their frontage, a few
more opened where they fall short; the buildings round the square are
tried at its four turns, the one that fits best kept; doors sit on the
street's smoothed slope, two blocks up or down at most. The same house is
not built twice side by side, and gardens fill up to three rows behind
the houses. A recipe of a village (a `.massif` file, a script) may say
`size` for `houses` and `road_width` for `street_width`, and give a seed
of its own.

### Selection: one piece, or the whole

- A **click** selects one piece: a house, a road, a wall, a square or a
  gate drawn for a village's steps, a building of a game village, a
  structure. A **double-click** selects the whole it belongs to: the
  village of a house or a road, the game village of one of its buildings.
  **Shift**-click adds or takes one out; a drag on free land picks every
  building in its box.
- The **transform box** round the selection: drag inside it to move what
  is selected (a house of a village selected as a whole moves the whole
  village, its roads and zones with it), drag a corner to **spread** the
  buildings apart from its middle, drag the round handle over it to
  **turn** them by quarter turns. Each lands on the land where it ends up,
  its foundation in the ground as its village laid it.
- A **whole village**: click its name over its outline (or double-click
  one of its houses) and drag to move it; a corner of its box grows or
  shrinks its area, the round handle turns it a quarter at a time, its
  outline, square, roads and zones drawn following the pointer.
  Let go, it is built again where it now is, and the gesture and the
  building again are one step to undo. Its houses moved by hand are built
  again with it when it is grown or turned (those locked stay).
- **R** turns the selection a quarter (**Shift R** the other way), a village
  selected as the round handle does; **⌘C** / **⌘V** copy and paste it;
  **Delete** deletes it; **Escape** lets it go.
- With one house selected, Tool Settings shows its name, type, seed
  (**Another draw** draws another), **Locked** and **Building Designer…**; one
  building of a game village shows **Another building**, the variants of
  its pack to swap it for, and **As drawn** to put it back. A structure selected shows
  **Draw it again** and **Take it away**, a game village its size and
  roads. With several, what they share: **Turn**, **Spread**, **Gather**
  (a village among them turned or grown as by the box's handles, built
  again where it now is, several built in turn), **Lock all**, **Unlock
  all**.
- A locked building or village is not moved, turned, changed or deleted.
- A building's type, cells or turn changed so that it would run into its
  neighbour (its walls or its roof's eaves) stays as it was, the panel
  telling which building it would run into.
- With nothing selected, Tool Settings lists the map's villages as a
  tree, village, its districts, their buildings, a row clicked selecting
  it.

Every change is one step of World's history: **⌘Z** takes it back.


## The land of a village

A village laid out from its pack's steps fills the land its houses and
roads leave, each thing where it has a cause:

- **Gardens**: each house has one, on the free land beside it, the way
  there is most room and away from its door. It grows from the house's
  walls till it meets a lane, a neighbour's garden or its size, no steeper
  than a step at a time, so that no two have one shape. A fence, a hedge or
  a low wall follows its outline with a gate on the short way to the door;
  one in five or so is open. Inside: vegetables in rows, flowers, an
  orchard, a small pond with stepping stones, or a yard with its wood, hay
  and barrels.
- **Fields**: on the open land past the last houses, in stretches that
  share curved edges and lie along the slope. Medieval: wheat, carrots,
  potatoes, beetroots, meadows partly mown with their bales, fallow land in
  flower, ploughed land; a hedge along some. Japanese: rice in terraces,
  each flat between banks a block high that hold its water, a few flooded,
  a few ripe or dry. The last ones before the open country are dry or left
  wild. A track leads to each from a lane, along the banks rather than over
  the crops, and two or three go on out of the village. Rice is wheat, as
  the game has no crop that stands in water.
- **The ground between**: worn to the earth by the doors and where people
  cut across from one to another, grown over along the walls and fences,
  flowers in drifts; trees where they have room, no branch over a house or
  a path (the Japanese pack's cherries along its main lane and round its
  temple), small copses farther out; against the walls what a house keeps
  outside. All of it thins out away from the houses and stays inside the
  Area.

What is planted holds in the game: farmland has water within four blocks,
in the open or under a dark slab full of water that the crop hides, and no
pond, paddy or ditch runs out. Plants stand in the land's own grass or earth,
a mod's too; on sand, stone or snow, nothing grows between the houses, and
the gardens and fields bring their earth. A pack says what its land is like
(see [Village packs](village-packs.md)). A village built before keeps the land
it has until it is built again.

A village keeps the paths of the **Path** tool that cross it, each time it
is built: their blocks, what stands beside them and the land they lie on. Its
houses, gardens, fields and trees go round them, its walls leave them a gate,
and its lanes join them where they meet. (Of the villages of the game's
themes, the houses keep off a path and the streets run up to it.) Lay a path
before the village to have it run through whole: one laid across a village
already built stops at its lanes, its gardens and its fields, and those gaps
stay when the village is built again. A road of the **Painted ground** style
is paint on the land, and a village lies over it.

## The Building Designer

**Building Designer…** opens a window on a copy of one building, its seed,
wealth, turn and settings kept, its blocks in 3D as the game draws them
(slabs, stairs, shutters and lanterns as they are, in the game's textures
when Minecraft is installed), in a plain studio of the theme's greys: a box
ruled on its floor and on the walls behind the house, whichever side you see it
from, one even line for each block. (Two rooms side by side share a wall, so a
further room of 5 blocks adds 4.) The house stands in the middle, with room for
two more parts on every side; the box grows with it.
Its front and a side are to the eye.

**The view.** Drag the background, or drag anywhere with the right or middle
button, to turn round the middle of the house; Shift and drag, or two fingers,
to move the view; the wheel or a pinch comes toward what is under the pointer.
The eyes never go under the ground, upside down or into the house, and nothing
but your hand moves them: a part added leaves the view where it is. **F** or
**Show all** frames the whole house again; **3/4**, **Front**, **Side** and
**Top** frame it from there. Under the view, **Whole**, **Ground**, **1**,
**2**… open the house at a storey: what is over it, and what carries that, is
hidden, to reach the rooms inside, and a click off the house builds at its height. A press that
slips a few points is still a click, and a right drag never takes anything
away.

**The tools**, in the bar at the bottom of the view, one lit at a time:

- **Room**, **Porch** (a roof on posts), **Garden, terrace** (a garden on the
  ground, a terrace up): the side of the house under the pointer lights up and
  the part a click adds shows in the accent colour, with what will carry it. A
  side or a roof pulled adds several in a row; pulled back, they go. A storey
  takes after the room under it (its walls, windows and use), a part beside
  after the one it is added to; walls and roofs follow by themselves, and
  gardens or terraces side by side are one, fenced round the outside. Where
  nothing can go, the place is red and says why.
- **Change**: a click picks a part, and only its settings show beside the
  view: its **Kind**, for a room its **Wall** (Auto, Oak, Calcite, Stone),
  **Windows** (Auto, none, short, tall), use (Kitchen, Bedroom) and, at the
  top, its **Roof** by their pictures, the one chosen named beside them (Auto,
  **Side gable**: the ridge along the front, **Front gable**: from the front to
  the back, **Half hip**); over the void, **What carries it**. The cross goes back to the house.
- **Eraser**: the part under the pointer is outlined in red, a click takes it
  away and the house closes itself up. The last room on the ground, a storey
  with another on it and a part that holds two together stay, and say so.

Whatever the tool, a **right click** on a part opens its menu, **Change** and
**Take away**, and **Ctrl + right-click** takes it away at once: it is lit red
while Ctrl is held. On a Mac the key is **⌘**; Ctrl and a click is a right
click there, and only opens the menu.

**Over the void.** A part can go up with nothing under it: beside a storey,
or a cell or two off the house. It gets its own support, that changes with
the parts around it:

- between two parts of the house, a **stone arch** from wall to wall, three
  blocks high to walk under; longer, a covered way, with a lantern over two
  cells and piers from three;
- out of a wall by one cell, **timber brackets**;
- further out, with a storey on it, or on its own, **timber posts** down to
  stone feet; one that no other part leads to has a ladder.

**What carries it**, in its settings, changes the support or takes it away.
Houses made before are built exactly as they were, but for a roof that left the
house open to the sky, now closed, and the fences between gardens or terraces
side by side, now gone; an arch laid as a part of its own is kept. Once a house
is changed here, each of its windows has a pair of shutters, or none.

With no part picked, the settings are the whole house's: **Start from**
lays it out anew (Small, Medium, Long, Corner, Tall, Large), its
**Wealth** (Poor, Modest, Rich: a plinth of cobblestone or a ground
floor of stone, oak or deepslate tiles), its **Roof** (as a room's), the
**Cell size** (5 to 8:
two cells of 5 make 9 × 5 on the ground, two of 8 make 15 × 8), a
**Jetty** (the top storey a block out front and back, over a storey of
the same plan) and a **Dormer** (on its own for rich houses on a wide
enough slope). **Draw again** gives it another **Roof** (its shape over the
whole house), **Facade** (timbers, infill, stone, shutters) or **Interior**
(the rooms' uses). A cell added on the west or the north keeps the others
where they stand on the map, turned or not. Every change is a step:
**Undo** and **Redo** (**⌘Z**, **⇧⌘Z**) go through the window's changes;
**Apply to the building** puts it on the map as one step of World's
history; **Close** leaves the map as it was. A terrace
over a room takes the roof's place there, with a door from the room
beside it; every storey under the top one is of stone.

Where Conquest Reforged's blocks are read, the house's settings start with
two rows more. **Blocks** (Minecraft, Conquest) draws the house in the
mod's own pieces, by rules made for them: not the game's house with its
blocks swapped, but beams, braces, corbels, shutters and tiles laid as a
carpenter would, each piece resting on another. **Style** says which rules:

- **Medieval**: a ground floor of masonry with arched windows (of plaster
  over a stone foot for a poor house), timber-framed storeys with braces in
  the bays that have no window, joists under a jetty, tiled roofs with
  boards along their gables, a chimney of stone from the ground up. **Arch**
  is an arcade on piers, **Terrace** has a balustrade.
- **Japanese**: posts on a stone foot, paper screens, lattices and
  shutters between them, a skirt of tiles on brackets round every storey
  that has another over it, a curved hipped roof with a small gable.

A room's **Wall** then offers that style's own (Timber, Plaster, Stone;
Boards, Plaster). Everything else works as with the game's blocks: roofs of
any plan close by themselves, their valleys cut to the slopes that meet. A
house of a village built of Conquest Reforged's blocks opens in the style of its
village, and is built again the same from its cells. A house in
Conquest's blocks opened where the mod is not read keeps them, and says so.

The rooms are laid as a timber-framed house. Cells side by side share the
wall between them, so that a house of n cells is 4n + 1 blocks across (5,
9, 13): always odd, its door, its windows and its ridge on a middle column.
A stone plinth (a storey of stone under the timber of a house of two),
dark oak posts at its corners and where two cells meet but for the middle
of a front, so that no post splits it, a single beam on the floor of each
storey above, plaster of calcite or white terracotta between them, and
windows two wide and two high: two round the middle of a bay, one in a
narrow bay, and by the door, which stands in the middle of the front,
out by the corners with a pier between them and it. Shutters on the outer
sides of the windows of two houses in three, a flower box under those of
one bay in four (coarse dirt in a box of trapdoors, flowers on it), a
bench and a lantern on a barrel before the door, vines up a corner of one
house in three; inside, beds with a chest at their foot, a furnace and a
crafting table, a table with its chair, a rug. A house stands on two cells
at least and rises a storey above its narrow side at most. A **Chapel** or
a **Tower** is of stone throughout, with no chimney, shutters or flower
boxes, under slate, its top under a steeple of slate stairs: the chapel's
door on its gable end, benches down its nave and an altar at its far end,
a bell in the open top of its tower. Over the top cells stands the roof by the
Medieval rules: one spruce eave row a block out, then deepslate tiles up to
a slab at the apex, over each rectangle of the top cells along its longer
side. It runs over the gables, and a block out from each a spruce barge
board of stairs stacked bottom and top up the slope ends in a slab over an
upside-down stair; the gables under it are timber, a spruce post in the
middle. A wing that meets the rest of the house has its ridge away from it
and no gable on that end; a wing under a higher storey meets its wall.
Wealth 4 and up builds a stone ground floor.

## On the map and in 3D

The 2D map draws each village's outline and name, its districts dashed,
each building's footprint with a dot at its door, and the walls. Each
building and wall is built into blocks — a structure of its own — which
the 2D map, the 3D view and the export show like any structure, and which
follow it whenever it changes. A building is empty inside, from its floor
up: the land under it, its grass and flowers, and the trees Populate laid
there before it was built do not stand in its rooms, between its floors or
under its roof, and no tree grows in its columns.

A village's roads follow their traffic: its main road, the widest, is laid
whole in its pack's main style (the Medieval pack's of gravel), with a
lantern each side every 12 blocks; the streets off it are narrower, their
gravel worn with earth; the lanes are of earth and coarse dirt, grass in
their middle here and there. A street three blocks wide leads from the
church's and the town hall's doors to the square. No tree of the map
stands among a village's houses, within 8 blocks of one, nor within 3 of
its roads, its gardens and its fields, and fewer over the 6 blocks after,
so that a village built in a forest stands in a clearing with a ragged
edge; nothing is rubbed out of the map, and the forest comes back where the
village is moved or deleted. On the ground it leaves wild the map's own
trees stand among its flowers, and **Populate whole map** and the brushes
lay their trees and plants there as on any other land. (The villages of the
game's themes, and those built before they had fields, keep every tree out
of their bounds.)

## Apply

Applying a terrain graph leaves placed buildings alone: the land under each
building and wall is kept, with a fade of 6 blocks round it so that no step
shows at its edge. A **locked** village keeps its whole area, the land
between its houses too; an unlocked one keeps only what is built.

## The Asset Library

The Asset Library's **Villages** tab lists what these tools use: the
Village Packs (the game's, and those installed), the Architecture Packs
(Massif Preview, and those installed) and the Structures installed.

## Saving

Villages, districts, buildings and walls are saved in the `.massif` file
with the map. A map saved before keeps opening as it was; a map with
villages opens in an older version without them.
