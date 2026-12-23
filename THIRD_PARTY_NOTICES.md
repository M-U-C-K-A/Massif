# Third-party notices

Massif translates parts of the following software. Their notices follow.

## Matlas

https://github.com/Prometheus-Laboratories/Matlas, a fork of Massif: the link with a Minecraft world being played, by Archietect. The mod (`mod/`) and Massif's side of it (`crates/massif-app/src/game_link.rs`, `game_sync.rs`, `game_players.rs`, `docs/minecraft-link.md`) are his work, changed since. Copyright (C) 2026 Archietect. GPL-3.0-or-later, as Massif (`LICENSE`).

The mod is built with Fabric Loom and runs on Fabric Loader and Fabric API (Apache-2.0); none of them is in this repository but Gradle's wrapper (`mod/gradle/wrapper`, Apache-2.0), nor in the mod's file.

## cloud-lab

https://github.com/lovisdotio/cloud-lab: the light model of the Render side's clouds (`crates/massif-render/src/trace.wgsl`: its phase of three lobes, its orders of multiple scattering, its fill by height and openness to the sky) and the Perlin-Worley noise they are shaped from (`crates/massif-render/src/cloud_noise.rs`).

```
MIT License

Copyright (c) 2026 Lovis Odin

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
