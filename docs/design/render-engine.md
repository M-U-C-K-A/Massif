# The Render engine, second design

Status: proposal, 22 December 2026, branch `render-engine-v2`. The new crate `massif-trace` holds a first
slice of it, compiled, tested on a graphics card, and measured beside the old engine (§5.1). Every
number says where it comes from:

- **calculated**: worked out from the constants of the code, reproducible by hand;
- **published**: from the source cited, on the hardware it names;
- **goal**: what the benchmark must show before the choice next to it is final;
- **measured**: by the benchmark, on an Apple M4 at 1280 × 720.

§7 lists the measurements that may still overturn a choice.

Render is meant to be the built-in, free, cross-platform equivalent of Avoyd: the game's textures and
resource packs, mods' models, a physical sky, PBR and water, stills up to 8K, and camera paths. The
first engine's design is a session's note, `render-2.0-design.md`.

## 1. What is wrong with today's engine

Lines are those of `main` at 1e5c8bb2, in `crates/massif-render/src/` unless said otherwise.

### 1.1 The light is wrong

**The sun goes through the air twice.** `sun_through_air` (`trace.wgsl:849`) multiplies the sun by the
transmittance table, which already holds air, haze and ozone from the eyes to space. Every use then
multiplies it again by `sun_through_media` (`trace.wgsl:948`), whose loop starts at medium 0, the air,
and 1, the haze: on the light scattered to the eyes (1027), on surfaces (1711) and through leaves (1726).
The second pass leaves this share of the right light (calculated, both factors from the shader's constants,
eyes at 20 m, luminance; 1.8 is the haze of the Golden hour Look):

| Sun's height | Haze | Light kept | Red over blue, right | Red over blue, shown |
|---|---|---|---|---|
| 60° | 0.6 | 89 % | 1.27 | 1.64 |
| 45° | 0.9 | 86 % | 1.34 | 1.83 |
| 30° | 0.9 | 81 % | 1.52 | 2.35 |
| 15° | 1.0 | 68 % | 2.22 | 5.15 |
| 10° | 1.8 | 56 % | 3.21 | 11.2 |
| 5° | 1.8 | 36 % | 8.50 | 103 |
| 3° | 1.8 | 22 % | 22.7 | 1457 |

The low raking sun is the light of all three target images, and it is where the engine is furthest off.
The Looks' tints and exposures were set by eye over this error, so correcting it changes every one of them.

**Glowing blocks give two different lights.** Within the 3 × 3 chunks around a point, a block is a light of
intensity `24 · level² · GLOW` (1400). Beyond, its face counts as seen, with a radiance of
`8 · level · bright · albedo · GLOW` (1695). A block shows at most 1.73 m², so with that radiance its
intensity is at most `13.9 · level · albedo · GLOW`: at full level the near light is at least 1.7 times the far one,
and three times or more for a face seen straight on (calculated). The light of a village therefore depends on where the chunk borders fall.

**Light is cut off.** Paths stop after two bounces (`camera.rs:162`, `trace.wgsl:1732`), with nothing in place
of the rest. In an enclosed space of albedo *a* the share lost is about *a*³: 13 % at 0.5, 51 % at 0.8, 73 % on
snow at 0.9 (calculated, closed cavity; open ground loses far less). A bounce's light is also capped at 10
(`camera.rs:163`) and a sample's at 32 (1823), in stills too, so more samples never reach the right image.

**Smaller ones.** Only the first hit sees clouds' shadows (1712, 1727). Textures' smaller levels are averages
of the stored sRGB bytes (`gpu.rs:639`), where the app's own textures average light (`textures.rs`,
`mip_chain`); far leaves, coarse dirt and logs come out 5 to 10 % too dark, stone 1 %, snow 0 %
(calculated on the 1.21.5 textures).

### 1.2 The image is noisier than its rays

- Nothing found is kept when the view moves: every camera change starts over, with one ray for 2 × 2 pixels
  (`gpu.rs:1045`), and only a filter within the image to hide it.
- The random numbers are white noise (1786), the pattern filters remove worst. Neither blue noise nor a
  low-discrepancy sequence is used.
- One glowing block is drawn evenly among all those of nine chunks, near or far (1376). The noise of a night
  scene grows with the number of lanterns.
- On a Retina screen the image is traced at one pixel a point and stretched
  (`massif-app/src/render_side.rs:1162`): a quarter of the screen's pixels, and soft.

### 1.3 It is slow where it hurts

- **One job for the whole view.** A sample is a single command (`gpu.rs:1077`), and the window's own frame waits
  behind it. The branch `render-viewport-smooth` measured waits of some 100 ms at sunset near trees, and cuts a
  sample into bands of about 4 ms with at most two in flight, for waits of some 6 ms. **That is the right cure,
  and this design keeps it.**
- **Edits start the image over** (`put`, `gpu.rs:765`), however small. Most send little: new trees go at the end of the
  buffer. But `Mirror` (`gpu.rs:104`) keeps one range from the lowest to the highest word changed, so two far
  records send all those between; and whenever a buffer grows, or `pack` (841) clears the garbage, whole buffers go
  again in one frame, some 130 MB of trees on a 5,888² map.
- **The walk forgets where it was.** Each step reads grid, record, section and brick again from the top, and
  climbs the pyramid from level 0 (641). On a similar tree, keeping the ancestors at hand took a ray from
  16,903 to 8,896 cycles (published: [dubiousconst282]).

### 1.4 The structure stands in the way

- One shader of some 1,850 lines does everything, so no stage can be timed, replaced or run at another rate.
- The card's scene has a full copy in main memory, and replaced chunks stay as garbage until `pack`.
- `memory()` (1423) counts neither the fine atlas, the PBR maps nor the clouds' noise.
- Preview is another renderer with other light. The audit of 21 December also found that it never frees its
  memory (S5), that camera paths cross the ground (S6) and that missing chunks leave ghosts in a still (S7);
  `audit-fixes` is on them.

### 1.5 What is sound, and stays

A rewrite from zero would throw these away for nothing:

- the scene's data: sparse 64-trees of what a ray can reach, 3.8 bytes a column measured on a 5,888² map;
- the materials, models and resource packs, and the arithmetic of texture coordinates and turned blocks;
- the sky's tables ([Hillaire 2020]), right in themselves: only their use is wrong;
- the GGX sampling, AgX and the other view transforms, Open Image Denoise, OpenEXR, video, styles;
- the bands and the drawing thread of `render-viewport-smooth`.

**What is replaced is the integrator, the reuse over time, the filter, the walk and the way edits are sent.**

## 2. Goals

On the M4, at 1280 × 720 samples unless said otherwise. Each is checked by `massif-trace/examples/bench`.

| Goal | Number |
|---|---|
| Interface while Render runs | 60 frames a second |
| Longest job on the card in the live view | 8 ms |
| A frame of the live view, benchmark scenes | 16 ms; 33 ms at worst, by lowering the samples |
| Readable image after the camera moves | the first frame; clean within 8 |
| Error against the settled image at equal time | under today's in every scene, still and moving |
| Settled image against Cycles | mean light within 3 %, wherever the two can be compared |
| Edit of 8 × 8 chunks to its image | two frames |
| Sent for that edit | the chunks edited, nothing else |
| Card memory of the image's buffers | 120 bytes a sample (today 60; the slice as written 176) |

The memory goal is not met by the slice: at 1280 × 720 it holds 195 MB where today's engine holds 55 MB
(calculated). §3.4 says how it comes down.

## 3. Architecture

### 3.1 A frame

```
primary → direct → indirect → temporal → spread → smooth × N → compose → resolve
```

1. **primary**: one ray a sample. Depth, normal, colour, shine: 16 bytes.
2. **direct**: the sun, and one glowing block kept among eight candidates in proportion to the light it would
   bring (resampled importance sampling, [Bitterli 2020]), one shadow ray each.
3. **indirect**: the path after that, light drawn at each bounce, Russian roulette from the third. May run for one
   sample in N.
4. **temporal**: each point is looked for in the frame before. Its light is taken from there if the plane and the
   normal agree. Mean, second moment and age are kept ([SVGF]).
5. **spread, smooth**: the noise is measured from the moments, then an à-trous filter averages neighbours on the same
   plane whose light differs by no more than that noise. As the noise falls, so does the smoothing.
6. **compose**: the light, smoothed apart from the textures, is put back on them, so that textures stay sharp.
   Then the air between, in eight steps, without chance.
7. **resolve**: samples are gathered into the image shown, at the screen's resolution whatever the samples' own.
   Standing still, the untouched samples add up on the side, and the image passes to their plain mean between
   32 and 512 frames: **what one waits for is not a filtered image**.

Each stage is its own job; a stage longer than 4 ms is cut into bands as in `render-viewport-smooth`.

### 3.2 Why this and not something else

| Choice | For | Against | Verdict |
|---|---|---|---|
| Hardware rays (`wgpu` ray queries) | Metal, Vulkan and DX12 in wgpu 30 | Experimental, needs `unsafe`; full triangles for leaves and models, rebuilt at each edit; a second scene in memory; no old cards | A software walk is needed anyway. Measured in `bench rays`; adopted as an option only at 1.5 times faster on bounces for under 500 MB |
| Wavefront | Fewer idle lanes when paths diverge ([Laine 2013]) | Queues, sorting, memory; one recent measure gives 1.16 times ([2605.27323], RTX 3060 Ti), none on Apple | Short stages by effect, no queues |
| ReSTIR over time and space | Very strong on many lights ([Bitterli 2020]) and on bounces, 9 to 166 times less error at a sample a pixel ([Ouyang 2021]) | Correlated samples, bias to control, memory | Candidates within a frame now; reuse for lights second, for bounces only if the benchmark asks |
| Blue noise and Owen-scrambled Sobol | Noise the filter removes, faster settling ([Burley 2020], [Wolfe 2021]) | 16 KB | Yes |
| NRD | Proven: 2.55 ms for REBLUR ([NRD], RTX 4080, 1440p) | C++, HLSL/SPIR-V, no Metal path through wgpu | No. Its ideas, in WGSL |
| Radiance cache in the world | Endless bounces at one ray's cost, for interiors and forests | Leaks light through thin walls, stale after edits | Second step, live view only |
| Open Image Denoise | Best still image | Seconds, on the processor | Kept for stills, not live |

### 3.3 The scene

The trees stay. What changes is how they are walked and sent:

- the walk keeps chunk, section and brick between steps, starts the pyramid at the level it was on, and jumps
  2 × 2 × 2 empty groups (21 % less, published: [dubiousconst282]);
- trees and voxels live in arenas with a free list: an edit writes the chunks touched and never compacts, and growth
  copies on the card;
- no copy is kept in main memory;
- an edit does not restart the image. Histories count for little for a frame, and the light settles anew where it
  changed.

### 3.4 Budget

- **Time.** The samples a side go from 1 down to ½ so that a frame fits, by the time the last ones took. The image
  shown keeps its size.
- **Memory.** The two histories go from 32-bit to 16-bit floats with the moments apart, and the filter's textures take
  the place of the raw light once it is used. At half the samples a side on a Retina view of 2560 × 1440 the slice
  needs 295 MB (calculated).

### 3.5 Preview and Rendered

One `Light` and one `Camera` feed both. Preview becomes the new engine at one bounce and half the samples, once
that holds 60 frames a second. Until then, a test compares the sun's direction and light, the sky's mean and the
framing of the two.

### 3.6 The looks drawn from the scene

Five looks do not restyle a traced image but draw their own from the scene, with one ray to see and one for a hard
shadow: Comic and Neon (branch `render-styles`, `look.wgsl` and `look.rs`), then an old map, a paper cut and a print
(branch `render-styles-2`). Dramatic and Hand-painted go. All five were checked name by name against this engine's
shaders, and ask for the same few things, so **one port serves them all**:

- **There already, under the same names**: the scene's buffers and textures with their bindings, `Hit`, `material_at`,
  `class_of`, the texture and model helpers, `sky`, the parameters.
- **To add**, in a file of some thirty lines put between the two: `trace(ro, rd, tmax, mode)` over `cast`, with the modes
  `SEE`, `SHADOW` and `UNDER_WATER`; `SHARP`, for textures without a level of detail picked at random; `value_noise`; the parameters' `history.w` (the light is
  the moon's), `clouds` and `water`, left at 0 today.
- **To move**: `accum` and `out_image`, in the scene's group in the first engine, get a group of their own, the third.
  The scene's group then stays read only and is shared by every pass.

A look replaces every pass from `primary` to `resolve`; its jobs go through the same `Job` list, cut into bands. It keeps
its own mean of 32 samples, so nothing of the reprojection touches its lines. The looks' shaders stay in one place, included by
both engines while both live: the same image from both, but for the rays' walk, is the test. This comes with step 2
below, once `render-styles` is on `main`.

The camera is the application's: the engine takes a `Camera` by value each frame and keeps the last one for its
reprojection, so the shared camera of `navigation-3d` needs no change here. A jump of the camera (a view recalled, a
frame on another point) costs a frame's history, as anything newly seen does.

## 4. Platforms

| | Path |
|---|---|
| macOS, Windows, Linux | the software walk in WGSL compute, storage and sampled textures only |
| Ray query present and winning | an option, off by default while wgpu calls it experimental |
| 8 storage buffers a stage (wgpu's default; the app asks for up to 16) | the slice uses 9 in `resolve`; blue noise moves to a uniform buffer |
| Bindings of 128 MB | the scene in pages; today's engine refuses it whole (`Memory full`) |
| Windows | a job over 2 s is killed ([TDR]); bands keep far from it |
| Weak cards | half the samples, two bounces, indirect light for one sample in four |

Vulkan and DX12 can only be compiled for from this Mac. Someone has to run them before the old engine goes.

## 5. Proof

Seven scenes: alpine noon, alpine dusk, forest, water, village at night, interior, Conquest Reforged models; each
with a still camera and one in motion. For each: time a frame, error after given times, longest job, memory, time to
build, edit to image.

The reference is Blender's Cycles on the same scene exported: faces, textures, sun and a map of our sky. What it can and
cannot say:

- **The sun's and lamps' units are to be calibrated** on a scene of one plane before any comparison.
- **Air**: Cycles gets none; ours is laid over its image afterwards, so the air is not checked by it.
- **Glowing blocks**: spheres in Cycles, points within a block here. Compared at a few blocks and more.
- **Not compared**: water, fog's shafts, clouds, blades of grass, multiple scattering inside rough metal.

### 5.1 First measurements

Apple M4, 1280 × 720, other programs at rest or nearly, 22 December 2026. The error is the root mean square difference, of 255,
from the **same engine's own** image of 512 samples (of 256 for the still mountain and the old engine's moving one; of 64 for the
new engine on the still forest and village), so it says how soon an engine comes to its answer, not whether the answer is right. No Cycles image was
drawn yet: nothing here checks the light against an outside reference.

**A still view**, one sample a pixel a frame, nearest times:

| Scene | Old, filtered | New |
|---|---|---|
| Forest | 241 ms: 4.7 | 222 ms: 3.3 |
| Village at night | 276 ms: 9.6 | 226 ms: 5.6 |
| Mountain at dusk | 347 ms: 7.4 | 442 ms: 3.9 |
| Hall | 217 ms: 5.7 | 245 ms: 8.2 (half the samples a side) |

**The old engine still wins the hall.** Part of it is the grain left in the new one's own reference (4.5 after 512
frames); how much is to be found with a longer one.

**A moving view**, half the samples a side in both:

| Scene | Old, ms a frame | Old, error | New, ms a frame | New, error |
|---|---|---|---|---|
| Forest | 9.1 | 15.4 | 8.4 | 9.1 |
| Village at night | 13.6 | 13.1 | 18.3 | 6.0 |
| Mountain at dusk | 16.8 | 15.7 | 16.2 | 8.5 |
| Hall | 9.0 | 5.7 | 10.2 | 3.5 |

**The walk**, millions of rays a second (old, new, the card's own ray tracing):

| Rays | Mountain | Forest | Hall |
|---|---|---|---|
| From the eyes | 156, 173 | 370, 361, 262 | 496, 698, 809 |
| To the sun | 278, 314 | 378, 388, 308 | 648, 735, 652 |
| Off the land | 90, 109 | 154, 172, 172 | 269, 369, 544 |

Both walks meet the same blocks: 14 rays of 921,600 apart at most. **The card's ray tracing is left out**: 1,377 MB for the
forest's 15 million triangles, against 25 MB for the whole scene, and no faster there.

**Against it, so far**

- A frame at full scale takes about twice the old one's sample (forest 26 ms against 14, mountain 54 against 42).
- The longest job, the light come off the land, takes 28 ms on the mountain: over the 8 ms goal until it is cut in bands.
- The image's buffers take 186 MB at full scale and 70 MB at half, against 53 MB.
- An edit of 64 chunks comes to its image in 29 ms against 18 on the forest, 56 against 42 on the mountain; the processor's part is 0.9 ms
  against 2.5 on the forest, 0.8 against 0.3 on the mountain.
- Leaves and grass are still softer in motion than at rest.

## 6. Order of work

1. *(stage 1)* Build the slice; measure both engines; Cycles; images beside each other. **Stop there for a decision.**
2. Into the app behind a setting, with the bands and the drawing thread.
3. Light: one energy for glowing blocks near and far; the Looks set again, since the sun changes.
4. Surfaces: PBR maps, water, wet ground, blades of grass.
5. Air: shafts, clouds and their shadows.
6. Stills to 8K, EXR, depth of field, animations, styles.
7. Many lights over time; the radiance cache, if interiors need it.
8. The old engine deleted, once the new one wins every scene.

## 7. Risks, and what would change this design

- **Ghosts and lag.** Reused light trails behind changes. Leaves are the worst case, since a plane cannot tell two of
  them apart. Judged on the moving forest scene, by eye and by error.
- **Smeared shadows.** Direct light is filtered with the rest. If the edges of blocks' shadows soften, the sun gets a
  filter of its own.
- **The walk is only a little faster** (§5.1): up to a fifth on the mountain, nothing from the eyes in the forest. The gains are to come from fewer rays.
- **More passes, more bandwidth.** Eight stages on a shared memory bus can cost more than one large shader. If the filter
  takes over a third of the frame, it runs at half resolution.
- **The Looks will change.** With the sun right, evenings are brighter and less red. The user has to approve it on images.
- **The settled image is not the live one.** Live, bright paths are held back and bounces are rough at least at 0.3; both
  stop applying to stills.

## Sources

- [dubiousconst282]: *A guide to fast voxel ray tracing using sparse 64-trees*, https://dubiousconst282.github.io/2024/10/03/voxel-ray-tracing
- [Hillaire 2020]: *A Scalable and Production Ready Sky and Atmosphere Rendering Technique*
- [SVGF]: Schied et al. 2017, *Spatiotemporal Variance-Guided Filtering*
- [Bitterli 2020]: *Spatiotemporal reservoir resampling for real-time ray tracing with dynamic direct lighting*
- [Ouyang 2021]: *ReSTIR GI: Path Resampling for Real-Time Path Tracing*
- [Burley 2020]: *Practical Hash-based Owen Scrambling*
- [Wolfe 2021]: *Spatiotemporal Blue Noise Masks*, https://arxiv.org/abs/2112.09629
- [Laine 2013]: *Megakernels Considered Harmful: Wavefront Path Tracing on GPUs*
- [2605.27323]: https://arxiv.org/abs/2605.27323
- [NRD]: https://github.com/NVIDIA-RTX/NRD
- [TDR]: https://learn.microsoft.com/windows-hardware/drivers/display/tdr-registry-keys
- wgpu 30's ray queries on Metal: `wgpu-hal` 30.0.1, `src/metal/adapter.rs`
