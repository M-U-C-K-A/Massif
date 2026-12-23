#!/usr/bin/env bash
# Microsoft's DirectX shader compiler (DXC) for a Windows build of Massif: the
# official archive of a pinned version, its SHA-256 checked. wgpu compiles the
# shaders with it on DirectX 12; without it Windows' own (d3dcompiler_47.dll)
# takes minutes over the Render side's (massif_terrain::gpu::dx12_compiler).
#
#   tools/dxc.sh <folder of Massif.exe>        # dxcompiler.dll and its licences
#   tools/dxc.sh <folder> dxc.exe              # the program too (tools/shaders.py)
#
# dxil.dll, its validator, is left out: since 1.8.2502 the compiler signs what
# it makes by itself. Built from sources under the University of Illinois/NCSA
# licence; the licences of the archive and the third parties' notices go with it.
set -euo pipefail

VERSION=1.10.2611
FILE=dxc_2026_11_26.zip
SHA=c3a3a2ae487b80907671eb2b141749a875fe316f50de228d1bf20eb96374f113
NOTICES=19512a5d0a015ef16d167272c164da49a604614a786206212a80ad486ed0be6d
BASE=https://github.com/microsoft/DirectXShaderCompiler

dest=$1
shift
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
curl -fsSL --retry 3 -o "$work/dxc.zip" "$BASE/releases/download/v$VERSION/$FILE"
curl -fsSL --retry 3 -o "$work/notices.txt" "https://raw.githubusercontent.com/microsoft/DirectXShaderCompiler/v$VERSION/ThirdPartyNotices.txt"
printf '%s  %s\n' "$SHA" "$work/dxc.zip" "$NOTICES" "$work/notices.txt" | sha256sum -c - >/dev/null || { echo "dxc.sh: not the files expected" >&2; exit 1; }

py=$(command -v python3 || command -v python)
"$py" -I - "$work/dxc.zip" "$dest" dxcompiler.dll "$@" <<'EOF'
import os, sys, zipfile
archive, dest, *wanted = sys.argv[1:]
os.makedirs(dest, exist_ok=True)
with zipfile.ZipFile(archive) as z:
    # The names have Windows' separators.
    files = {i.filename.replace("\\", "/"): i for i in z.infolist()}
    for name in wanted:
        with open(os.path.join(dest, name), "wb") as f:
            f.write(z.read(files[f"bin/x64/{name}"]))
    for name in ("LICENSE-LLVM.txt", "LICENCE-MIT.txt", "LICENSE-MS.txt"):
        with open(os.path.join(dest, f"DirectXShaderCompiler-{name}"), "wb") as f:
            f.write(z.read(files[name]))
EOF
cp "$work/notices.txt" "$dest/DirectXShaderCompiler-ThirdPartyNotices.txt"
