#!/usr/bin/env python3
"""Every shader of the app through Microsoft's two compilers, as DirectX 12 does.

  tools/shaders.py <folder> <naga> <fxc.exe> <dxc.exe>

<folder> holds the shaders the tests made (MASSIF_SHADERS_DIR, see
massif_core::shader_texts), <naga> is naga-cli, which translates them as wgpu
does. <dxc.exe> is the compiler Massif has beside it (tools/dxc.sh), <fxc.exe>
the one Windows comes with, d3dcompiler_47.dll beside it, which old cards still
need; Wine runs them but on Windows. A shader they refuse is drawn in flat
colours or not at all, or closes the app; so does one that makes FXC call
itself without end, as opening a map nearly did in 1.6.
"""
import glob, os, re, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
# A shader that takes longer here holds a user's window that long, or nearly.
LIMIT = 120
STAGES = {"vertex": "vs", "fragment": "ps", "compute": "cs"}
# The Render side's, minutes long with FXC: it says it is not available there
# (startup::no_render).
RENDER = ("massif-render-trace", "massif-render-denoise", "massif-render-look")


def unseen():
    """The places that make a shader without a word to shader_texts."""
    for path in glob.glob(os.path.join(ROOT, "crates", "**", "*.rs"), recursive=True):
        if path.endswith("tests.rs"):
            continue
        with open(path, encoding="utf-8") as f:
            lines = f.read().split("\n")
        for i, line in enumerate(lines):
            if ".create_shader_module(" in line and "shader_texts::made(" not in "".join(lines[max(i - 4, 0) : i + 4]):
                yield f"{os.path.relpath(path, ROOT)}:{i + 1}"


def compile_one(job):
    exe, model, hlsl, stage, entry = job
    old = model == "5_1"
    folder, file = os.path.split(hlsl)
    out = f"{file}.{entry}.o"
    # As wgpu asks: strict, at the default optimisation. From the file's own
    # folder: FXC takes a path that begins with "/" for an option.
    command = [exe, "-nologo", "-T", f"{STAGES[stage]}_{model}", "-E", entry, "-Ges", "-Fo", out, file] + ([] if old else ["-HV", "2018", "-no-warnings"])
    if os.name != "nt":
        command.insert(0, "wine")
    env = dict(os.environ, WINEDEBUG="-all", WINEDLLOVERRIDES="d3dcompiler_47=n")
    name = f"{os.path.basename(hlsl)[:-8]} {entry} ({'FXC' if old else 'DXC'})"
    start = time.time()
    try:
        r = subprocess.run(command, cwd=folder, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=LIMIT)
        said = r.stdout.decode(errors="replace").strip()
        # A crash says nothing: the compiler called itself without end.
        code = f"code {r.returncode}" + ("" if said else ": it crashed, on endless calls as a rule")
        errors = [l for l in said.splitlines() if "error" in l]
        ok = r.returncode == 0 and os.path.exists(os.path.join(folder, out))
        why = "" if ok else f"{code} {' '.join(errors)[:600] or said[-600:]}"
    except subprocess.TimeoutExpired:
        ok, why = False, f"more than {LIMIT} s"
    return ok, time.time() - start, name, why


def main(folder, naga, fxc, dxc):
    bad = [f"{place}: makes a shader without shader_texts::made, so this check does not see it" for place in unseen()]
    jobs = []
    files = sorted(glob.glob(os.path.join(folder, "**", "*.wgsl"), recursive=True))
    # The same text, made by the tests of several shares.
    for path in {os.path.basename(p): p for p in files}.values():
        with open(path, encoding="utf-8") as f:
            text = re.sub(r"//.*", "", f.read())
        if subprocess.run([naga, path], stdout=subprocess.PIPE, stderr=subprocess.STDOUT).returncode:
            # One written wrong by a test, to see it refused.
            print(f"not a shader: {os.path.basename(path)}")
            continue
        entries = re.findall(r"@(vertex|fragment|compute)\b[^{;]*?\bfn\s+(\w+)", text)
        # DXC at the first shader model it writes, which every card it is used on has.
        for exe, model, short in ((dxc, "6_0", "60"), (fxc, "5_1", "51")):
            if exe == fxc and os.path.basename(path).split(".")[0] in RENDER:
                continue
            hlsl = f"{path[:-5]}.{short}.hlsl"
            r = subprocess.run([naga, path, hlsl, "--shader-model", short], stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
            if r.returncode:
                bad.append(f"{os.path.basename(path)}: cannot be written for DirectX: {r.stdout.decode(errors='replace')[:600]}")
                continue
            # An entry named as a word of HLSL's (`step`) is given a "_".
            with open(hlsl, encoding="utf-8") as f:
                written = f.read()
            jobs += [(exe, model, hlsl, stage, entry if re.search(rf"\b{entry}\(", written) and not re.search(rf"\b{entry}_\(", written) else f"{entry}_") for stage, entry in entries]
    if len(jobs) < 80:
        bad.append(f"only {len(jobs)} shaders were made by the tests: they did not run on a graphics card")
    with ThreadPoolExecutor(os.cpu_count()) as pool:
        done = list(pool.map(compile_one, jobs))
    for ok, took, name, why in sorted(done, key=lambda d: -d[1]):
        print(f"{'ok' if ok else 'FAILED'} {took:.1f} {name} {why}")
    bad += [f"{name}: {why}" for ok, _, name, why in done if not ok]
    for line in bad:
        print(f"::error::DirectX 12: {line}")
    print(f"{len(done)} shaders through Microsoft's compilers, {sum(not d[0] for d in done)} failed")
    return 1 if bad else 0


if __name__ == "__main__":
    if len(sys.argv) != 5:
        sys.exit(__doc__)
    sys.exit(main(*sys.argv[1:]))
