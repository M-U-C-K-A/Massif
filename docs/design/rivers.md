# Rivers

One engine, `massif_core::hydro`, makes every river: those of the River tool
and those of the terrain graphs' Rivers node. The rivers of maps and graphs
made before keep the engines they were made with (`river.rs`,
`graph/rivers.rs`, `water.rivers` version 1).

## What it must hold

- Water never rises downstream, from the spring to the sea, a lake, another
  river or the edge of the map.
- No column of water stands beside a dry one lower than it, nor beside water
  two blocks lower, but at a fall of its own river.
- A column depends on the rivers and on the ground right around it, and on
  nothing else. A preview, a tile of a graph and the whole map agree.
- Land away from rivers is left as it was, to the bit.

`hydro/tests.rs` checks each over many lands.

## How a river is made

1. **Network** (`network.rs`). The land is flooded up from the sea and its
   edges, lowest first; each cell drains to the one the flood came from.
   Rivers run where enough land drains, each up the way that brings the
   most; what else comes in is a tributary. Hollows deep enough on their way
   hold lakes, at the level they spill at. A river drawn by hand skips this
   step: its points are its way.
2. **Course** (`course.rs`). The way is rid of the grid's steps, settled in
   the bottom of its valley, then wears its bends: the bank gives where the
   water is thrown against it, a little downstream of the turn (Howard and
   Knutson). Steep land, valley sides and how far it has strayed hold it
   back. A bend that nearly closes is cut through. Points set by hand stay.
3. **Profile** (`shape.rs`). Width goes as the square root of the water,
   depth as its power 0.4. The level is a whole block, under the lowest
   ground across the river, and only goes down; steep stretches become pools
   and falls. A tributary stops at the first water it meets and leans into
   its way. Before a low coast a river may part into arms.
4. **Bed** (`lay.rs`). Across the river: deepest towards the outside of the
   bend, shallow with a beach inside, a cut bank outside, the floor of its
   valley, then slopes that meet the ground. Steep and narrow it is a gorge,
   gentle and wide a flood plain; between the two it may part round bars.
   Gravel, sand, mud, earth and rock follow how fast the water runs.
   Two looks at the columns beside each keep it tight: water held over other
   water becomes a sill, dry ground under the water beside it a bank.

## Where it is used

- **Node.** `water.rivers` version 2 traces its rivers once over the whole
  terrain, as geometry, at the resolution of the simulations, and lays them
  tile by tile at the level of detail asked for.
- **Tool.** A river is a draft until it is made: points to add, drag and take
  away, its settings live, its blocks shown on the map and in the 3D view.
  Made, it stays an object of the map (points, settings, and the ground it
  replaced), so that it can be taken up again, changed or removed.
- **Whole map.** Edit ▸ Whole map ▸ Rivers (`whole.rs`) reads the map at up to
  eight million samples to find its rivers, then lays them tile by tile, each
  on the land as it was before. Scripts and the command line keep the filter
  of `graph/rivers.rs`.
