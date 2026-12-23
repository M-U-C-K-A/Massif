# Third-party notices

Massif translates or adapts parts of the following software. Their notices follow.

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

## Matlas, by Archietect

https://github.com/Prometheus-Laboratories/Matlas: a fork of Massif. Taken or adapted from it: working on one map with others at the same time (`crates/massif-core/src/live`, `crates/massif-team`, `crates/massif-app/src/team_ui.rs`), Minecraft 26.4's data (`crates/massif-anvil`), whole rows on computers with two graphics cards (`crates/massif-app/src/whole_rows.rs`), palettes of mixed entries (`crates/massif-legacy/src/minecraft`), movement keys by place (`crates/massif-app/src/keymap.rs`), the blocks of imported worlds in 3D (`crates/massif-app/src/view3d.rs`), the floor of flat worlds and water over open caves (`crates/massif-core`), and French texts.

Copyright (C) 2026 Archietect

Licensed under the GNU General Public License, version 3 or (at your option) any later version (GPL-3.0-or-later), as Massif itself: https://www.gnu.org/licenses/gpl-3.0.html.

## snow and its cryptography

Working with others is encrypted by [snow](https://github.com/mcginty/snow) (Apache-2.0 or MIT) over the crates of RustCrypto (`chacha20poly1305`, `blake2` and those they stand on, Apache-2.0 or MIT) and `curve25519-dalek`, whose notice follows.

```
Copyright (c) 2016-2021 isis agora lovecruft. All rights reserved.
Copyright (c) 2016-2021 Henry de Valence. All rights reserved.
Copyright (c) 2025-2026 The Beneficial AI Foundation. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

1. Redistributions of source code must retain the above copyright
notice, this list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright
notice, this list of conditions and the following disclaimer in the
documentation and/or other materials provided with the distribution.

3. Neither the name of the copyright holder nor the names of its
contributors may be used to endorse or promote products derived from
this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS
IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED
TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A
PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED
TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR
PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF
LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING
NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```
