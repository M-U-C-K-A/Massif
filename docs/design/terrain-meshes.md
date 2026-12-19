# Terrain meshes — design

Status: design approved (option A, four nodes); prototype on branch `terrain-meshes`.

The direction note (§3 Terrain, §5 "Évolution du système nodal", §30 priority 6)
asks for hand-editable geometry inside specialised Terrain nodes: no new
workspace, non-destructive, reproducible, compatible with the graph being
evaluated again, and never visible to World, which only receives voxels.

This document fits that into the graph as it is today: `massif-terrain`
(the 1.2 graph IR: `model::Graph` JSON, `compile`, `engine::Engine` with tiles,
levels of detail and hash-keyed caches). The older `massif-core::graph` is not
touched.

## 1. What the engine already gives us

- **Geometry kernels** (`Kernel::Geometry`): a node makes a `Geo` value once over
  the whole terrain, its raster inputs read whole at the simulations' level
  (`Compiled::sim_lod`, capped at a few thousand samples a side whatever the
  map's size). The result is cached as one value under the node's hash.
- **Raster nodes read geometry** through `Ctx::geo(k)` (as Points to mask does),
  tile by tile, at any level of detail.
- **Hashes** follow a node's type, settings and inputs. Anything stored in a
  node's settings is part of its hash, so it is reproducible and invalidated
  correctly by construction.
- **Hand-placed data already lives in settings**: `ParamKind::Points` and
  `ParamKind::Curve` hold points placed in the viewer, each with named numeric
  fields, saved in the graph's JSON.
- **Rock above the ground** reaches the map two ways: the Map Output's
  `level.N.top/bottom` (one span of rock per level, written as the map's Solid
  levels, the RLE levels) and `volume.add/carve` (signed-distance bricks written
  into the sculpted blocks). The Graph Viewport already draws two slabs of rock
  over the relief.

So a mesh is one more kind of geometry, and its edits are one more kind of
hand-placed points.

## 2. Data model

### 2.1 The Mesh value

A new socket type, **Mesh** (`PortKind::Mesh`, `Geo::Mesh`), holding a list of
**sheets**. A sheet is a displaced grid: `m × m` vertices, each with

- its **rest position** `(u, v)`: where on the terrain it started, in blocks from
  the terrain's corner; this is the sheet's parameter space;
- its **position** `(x, y, z)`: where it is now, `x, z` in blocks, `y` in the
  graph's height units.

A sheet is closed downward to bedrock (a ground sheet). Its triangles are the
grid's two per cell. A grid rather than a free triangle soup because:

- it is what a height field is, so Mesh from Height is exact and cheap;
- moving vertices in 3D gives overhangs, arches and leaning cliffs without any
  re-meshing;
- the rest grid gives every vertex a stable name, which is what makes edits
  replayable (2.2);
- its memory is predictable: 1024² vertices = 1 M × 20 bytes = 20 MB.

Free meshes (an imported .obj, a closed rock) come later as another kind of
sheet, a **closed shell**, sharing the conversion of 2.3.

**Several geometries in one node.** A Mesh holds several sheets. Where they
overlap, conversion takes the **union of their solids** (column spans merged),
so the order of the sheets never matters and the result is the same whatever
order they were made in. A subtractive sheet is a later flag on a sheet, applied
after the union, never order-dependent between two subtractive ones.

### 2.2 Hand edits: an edit stack of strokes in settings

Mesh Sculpt holds its edits in one setting, `strokes`, a `ParamKind::Points`
list. Each point is one stroke, in order:

| field | meaning |
| --- | --- |
| `x`, `z` | the stroke's anchor in the sheet's **rest space**, as shares of the terrain's side |
| `tool` | 0 grab, 1 smooth, 2 inflate, 3 push/pull |
| `radius` | blocks |
| `dx`, `dy`, `dz` | grab: how far the anchor moved (blocks, graph height units for `dy`) |
| `strength` | smooth / inflate / push-pull amount, 0..1 or blocks |

Evaluating the node replays the strokes in order over the incoming mesh.
A stroke affects the vertices whose **rest position** lies within its radius of
its anchor, with a smooth falloff; it never depends on the incoming positions
to choose its vertices. So:

- **reproducible**: same graph, same strokes → same mesh, bit for bit (no
  randomness, deterministic loops, no float atomics);
- **non-destructive**: the upstream is never baked; changing a noise or an
  erosion upstream re-runs it and the strokes play again over the new surface
  (a grab still lifts "the cliff at that place");
- **resolution-independent**: anchors, radii and offsets are in blocks, so the
  same strokes give the same shape at the preview's level and at Apply's;
- **undoable** through the panel's existing undo (it is a setting);
- **hashed** like any setting.

During a drag the viewport rewrites the last stroke's offset each frame; on
release it stays. A stroke is ~60 bytes of JSON; 10,000 strokes is 600 KB and
replays in well under a second at 1024², so no baking is needed for the first
versions. If stacks ever grow past that, the node can keep a **checkpoint**:
the mesh after stroke K cached under the hash of (upstream, strokes 0..K), so
appending a stroke replays one stroke, not all. That is a cache, not a saved
bake, so nothing destructive enters the file.

### 2.3 Conversion

**Height → Mesh** (Mesh from Height): one sheet whose rest and position are the
height field's samples at the geometry level (`sim_lod`), or at a coarser
Resolution setting.

**Mesh → columns**: for each output sample, a vertical line through it crosses
the sheets; the crossings, sorted from the top, alternate entering and leaving
rock (a ground sheet is solid below, so a column has an odd number of
crossings). That gives **spans** of rock per column:

- the lowest span's top is the **ground height**;
- the spans above are **rock over the ground**: the highest becomes Level top /
  bottom; when there are more, the next ones go to more levels (the Map Output
  takes four), the rest merges into the nearest.

The crossings come from rasterising each triangle over the columns its
footprint covers (point-in-triangle at sample centres, the height interpolated
in the triangle), done once per mesh at the geometry level and cached, then read
bilinearly by the tiles. Near-duplicate crossings (an edge shared by two
triangles) are merged, and a column with an even count drops the topmost
zero-thickness pair, so a fold never makes a stray void.

**Mesh → volume** (later): the same spans give a signed distance per column
segment, written as Density bricks for `volume.add`: this is the way for shapes
that need more than four spans (a tunnel through a sculpted arch).

**Detail kept from upstream.** A geometry-level mesh is coarser than a 16k map.
Mesh to Height takes an optional **Detail** height (the full-resolution field
the mesh came from) and returns `detail + (sculpted ground − rest ground)`:
the sculpt's change is added to the full-resolution relief, so untouched land
keeps every block of detail.

## 3. First node set (4 nodes)

| node | in | out | role |
| --- | --- | --- | --- |
| **Mesh from Height** (`mesh.from_height`, Geometry) | Height | Mesh | the relief as a sheet; Resolution |
| **Mesh Sculpt** (`mesh.sculpt`, Geometry) | Mesh | Mesh | the edit stack; grab, smooth, inflate, push/pull in the Graph Viewport |
| **Mesh Combine** (`mesh.combine`, Geometry) | Mesh A, Mesh B | Mesh | the sheets of both (union at conversion; later Subtract) |
| **Mesh to Height** (`mesh.to_height`, Local) | Mesh, Detail (Height) | Height, Level top, Level bottom | the ground and the first span of rock over it, for the Map Output's levels |

The prototype does Mesh from Height, Mesh Sculpt (grab and smooth) and Mesh to
Height. Mesh Combine and inflate/push-pull follow once the shape of the data is
approved. Mesh import (.obj/.glb as closed shells) is the next candidate.

## 4. Viewport interaction (Graph Viewport, no new workspace)

- When the selected node is a Mesh node, the viewport shows the mesh converted
  (its ground and slabs of rock), so what is drawn is what Apply writes.
- When it is a **Mesh Sculpt**, a small toolbar over the viewport offers Grab,
  Smooth (later Inflate, Push/pull), Radius and Strength, like the Shape node's
  placing: the brush's circle follows the pointer on the surface.
- **Grab**: left-drag picks the point of the surface under the pointer and moves
  it in the plane facing the camera (so dragging sideways from a cliff makes an
  overhang); Alt constrains to vertical. **Smooth**: left-drag paints.
- Turning the camera stays on the right/middle button and the wheel while
  sculpting; Escape leaves the sculpt tool.
- Every stroke is one undo step. World never sees a mesh: Apply reads only the
  Map Output's heights, levels and volumes.

## 5. Performance budget (4k–16k terrains)

- Meshes live at the **geometry level**: ≤ 1024² vertices by default (≤ 2048²
  with a Resolution setting), whatever the map's size. 1024²: 20 MB per sheet.
  A 16k map is never meshed at full resolution (268 M vertices, 5 GB).
- Mesh from Height: one pass, ~5 ms at 1024².
- Replaying a stroke touches only the vertices in its radius: a grab of radius
  64 blocks on a 16k map at 16 blocks a vertex touches ~50 vertices. Smooth
  costs a few passes over its disc. Target: a 1,000-stroke stack replays in
  < 100 ms at 1024².
- Rasterising to spans: 2 M triangles, ~1 sample each at the geometry level:
  ~30 ms, cached with the mesh's hash; tiles then read it bilinearly.
- While dragging, only Mesh Sculpt and what follows it are evaluated again
  (hash caches), at the viewer's preview level. Target: ≥ 20 updates a second
  at 1024² on the reference Mac.
- Full resolution comes from Detail (2.3), not from a finer mesh.

## 6. Options weighed

Scores /20: feasibility, difficulty (20 = easy), long-term interest.

**A. Edit stack of strokes in settings, replayed over a displaced grid (chosen).**
Pros: reproducible, non-destructive, survives upstream changes, tiny files,
reuses Points settings, hashes, undo and caches. Cons: replay cost grows with
the stack (checkpoint cache answers it); a grab on a surface whose upstream
changed a lot can land oddly (it moves "what started there"). Feasibility 18,
difficulty 14, long term 17.

**B. Baked mesh plus a delta (per-vertex offsets saved in the node).**
Pros: constant replay cost, easy to understand. Cons: the delta is tied to a
resolution (16k vs preview disagree), large in the file (20 MB per sheet), and
an upstream change of resolution or size breaks it; merging edits after an
upstream change is guesswork. Feasibility 15, difficulty 12, long term 9.

**C. Control-point offsets (a coarse cage, e.g. 64², each with an offset).**
Pros: small, resolution-free, smooth. Cons: no local detail finer than the
cage, no smoothing brush, a second resolution to explain to users. Good as a
later "Cage" tool on top of A. Feasibility 17, difficulty 15, long term 11.

**D. Free triangle meshes (half-edge, remeshing, true booleans).**
Pros: anything goes, imports fit. Cons: heavy (remeshing, robust CSG), slow at
terrain scale, stable vertex names lost after remeshing, so non-destructive
replay is hard. Keep for imported closed shells only, converted by spans.
Feasibility 9, difficulty 5, long term 14.

**E. Sculpting the SDF volume directly (strokes as volume primitives).**
Pros: any topology, caves and arches together, booleans are min/max. Cons: the
viewport shows height fields, not volumes, so sculpting is blind until a volume
preview exists; costly at 16k. A natural later sibling (Volume Sculpt) sharing
the same stroke stack. Feasibility 12, difficulty 9, long term 15.

## 7. Risks

- **Folds and self-intersections**: a grab pulled through the surface makes a
  sheet cross itself; the span parity rule (2.3) keeps columns valid, but the
  shape may surprise. Mitigation: smooth falloff, a "keep the sheet from
  crossing" clamp on vertical drags later.
- **Upstream drift**: rest-space anchors keep strokes stable, but a large
  upstream change (a mountain moved) leaves strokes where the old one stood.
  That is the non-destructive contract; the stroke list can be cleared or
  shifted as a whole (a later Move edits gizmo).
- **More than four spans** go beyond the Map Output's levels: they merge, or go
  to a volume (later).
- **Tile seams**: Mesh to Height reads a whole cached raster bilinearly, so
  tiles agree; it must never re-rasterise per tile.
- **Stroke stacks in JSON** make graph files larger; the cap (`max`) on the
  Points setting bounds it (20,000 strokes).
- **Picking on overhangs**: the viewport's pick marches the height field, so it
  hits the ground under an overhang first. The prototype grabs the ground; a
  mesh pick (ray against the sheet's triangles) comes with the mesh drawing.

## 8. Prototype slice (branch `terrain-meshes`)

Mesh from Height → Mesh Sculpt (grab + smooth, strokes in its settings, replayed
when the upstream changes) → Mesh to Height (+ Level top / bottom), shown in the
Graph Viewport. Tests: the same graph gives the same output, a graph saved and
loaded gives the same strokes and output, and a grab sideways from a cliff
gives a span of rock over the ground.

## 9. Prototype: what was built and measured

- `massif-terrain/src/mesh.rs`: `Mesh`, `Sheet`, `Stroke` (grab, smooth,
  inflate), `Columns` (spans by rasterising with a top-left rule, folds flat
  onto themselves cancelling). `nodes/mesh.rs`: Mesh from Height, Mesh Sculpt,
  Mesh to Height. `PortKind::Mesh` / `Geo::Mesh`.
- **Stroke selection refined**: a stroke anchors at its rest place but takes
  the vertices within its radius **in 3D** of where that place's surface is now
  (among those resting within twice the radius). Selecting by rest distance
  alone dragged the ground at a cliff's foot along with its top, so the fold
  filled itself and no overhang came out.
- **Stretching**: after a grab longer than two spacings, the vertices round it
  relax tangentially (toward their neighbours' middle, the normal component
  removed, the stroke's core held), up to 64 passes. Measured on a 1024² sheet
  4 blocks apart, a 120-block pull of radius 48: longest edge 4.8× the
  spacing without, 4.5× with. Relaxation alone does not remove slivers on
  pulls several times the radius; the real answer is per-stroke subdivision
  (new vertices named by their stroke and rest place, so identities stay
  stable), the next step.
- **Replay**: a checkpoint per Mesh Sculpt keeps the sheets after all strokes
  but the last, under the mesh coming in and a hash of those strokes; while a
  stroke is dragged only it plays again. Measured (release, M-series Mac,
  machine shared): 0.48 ms a stroke at 1024² (200 grabs and smooths of radius
  64), so 200 strokes replay in ~0.1 s even without the checkpoint; columns of
  a 1024² sheet 29 ms; copying the sheets for the checkpoint ~5 ms.
- **Viewport**: a Mesh Sculpt selected with the viewer in 3D shows Orbit / Grab
  / Smooth; Grab moves the anchor in the plane facing the eye (from its height
  when pressed), writing the last stroke's offset each frame; `[` `]` the radius.
  A Mesh output is shown as its ground with its level of rock as a slab.
- Tests: `massif-terrain/tests/meshes.rs` (an overhang west of a pulled peak,
  same graph same result, save/load round trip, strokes replayed over a changed
  relief) and unit tests in `mesh.rs`.
