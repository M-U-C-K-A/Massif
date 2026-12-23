#!/usr/bin/env python3
"""Look at every block of a Massif export in Minecraft itself.

tools/minecraft_check.py asks the game about some columns; this script has
it look at all of them. It starts the version's own server, without a
window, on a copy of the export, loads every chunk, and has
tools/ingame/StateCheck.java, which runs beside the server, compare each
block with the one written, ask the game whether it can stand there and what
it would become if a block beside it changed. In between the chunks tick,
with the random ticks a player nearby would give them: what broke off, fell,
dried up or turned to dirt shows then, and in the items dropped. It reports:

  CHANGED   blocks that are not the ones written: as loaded, after ticking
            (`ticked`), and after what cannot stand was told so (`updated`)
  FALLS     blocks the game would not let stand there: they break off once a
            block beside them changes
  RESHAPED  what a block becomes once one beside it changes: a fence joined
            to another, a stair that turns, air
  LOST      block entities written that the game does not have
  BARE      blocks that need a block entity (chests, beds) and have none

The maps to look at come from a test of the app:

  MASSIF_INGAME_MAPS=<maps> tools/task.sh cargo test -p massif-app maps_to_check_in_the_game
  tools/ingame_check.py --export <maps>/medieval-26.3 --version 26.3 \\
      --minecraft "/Volumes/T7 Shield/minecraft/Install" --accept-eula

It needs a JDK (javac), and for the versions before 26.1, whose classes have
no names, Fabric's intermediary names of that version, which its launcher
profile installs. Running a Minecraft server means accepting Mojang's EULA
(https://aka.ms/MinecraftEULA): the script does not start it unless
--accept-eula is given.
"""

import argparse
import os
import queue
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from minecraft_check import classpath, find_java, free_port  # noqa: E402

NAMED = ["server.level.ServerLevel", "core.BlockPos", "world.level.block.Block", "world.level.block.state.BlockState", "world.level.chunk.LevelChunk", "world.level.Level", "world.level.block.state.BlockBehaviour$BlockStateBase", "world.level.LevelReader", "world.level.LevelAccessor", "world.level.block.entity.BlockEntity", "world.level.block.EntityBlock", "world.level.chunk.LevelChunk$EntityCreationType"]
INTERMEDIARY = ["class_3218", "class_2338", "class_2248", "class_2680", "class_2818", "class_1937", "class_4970$class_4971", "class_4538", "class_1936", "class_2586", "class_2343", "class_2818$class_2819"]


def class_names(minecraft: Path, version: str) -> list[str]:
    if int(version.split(".")[0]) >= 26:
        return ["net.minecraft." + n for n in NAMED]
    jar = minecraft / f"libraries/net/fabricmc/intermediary/{version}/intermediary-{version}.jar"
    names = {}
    for line in zipfile.ZipFile(jar).read("mappings/mappings.tiny").decode().splitlines():
        part = line.split("\t")
        if part[0] == "CLASS":
            names[part[2]] = part[1].replace("/", ".")
    return [names["net/minecraft/" + n] for n in INTERMEDIARY]


def unpack_server(jar: Path, into: Path) -> list[str]:
    """The jars Mojang's server.jar holds: its libraries and the game."""
    with zipfile.ZipFile(jar) as z:
        names = [n for n in z.namelist() if n.endswith(".jar") and n.startswith(("META-INF/libraries/", "META-INF/versions/"))]
        return [z.extract(n, into) for n in names]


def main() -> int:
    sys.stdout.reconfigure(line_buffering=True)
    # (Told to stop, the server is stopped too.)
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--export", required=True, type=Path, help="the exported world; it is not written to")
    ap.add_argument("--version", required=True)
    ap.add_argument("--minecraft", type=Path, default=Path.home() / "Library/Application Support/minecraft")
    ap.add_argument("--server", type=Path, help="Mojang's server.jar of the version, for one that is not installed")
    ap.add_argument("--java")
    ap.add_argument("--javac", default="javac")
    ap.add_argument("--memory", default="1536M", help="the server's heap")
    ap.add_argument("--seconds", type=float, default=60, help="how long the chunks tick")
    ap.add_argument("--report", type=Path, help="write everything found into this folder")
    ap.add_argument("--faults", metavar="X,Y,Z", help="set a few faults there first (a lantern in the air, a path under stone, a poppy on stone), to see them found")
    ap.add_argument("--accept-eula", action="store_true", help="you accept Mojang's EULA for this local server")
    args = ap.parse_args()
    if not args.accept_eula:
        print("Not starting the server: running one means accepting Mojang's EULA (https://aka.ms/MinecraftEULA).")
        return 2

    work = Path(tempfile.mkdtemp(prefix="massif-ingame-"))
    shutil.copytree(args.export, work / "world")
    split = args.export / "dimensions/minecraft/overworld/region"
    region = split if split.is_dir() else args.export / "region"
    classes, control = work / "classes", work / "control"
    classes.mkdir()
    control.mkdir()
    subprocess.run([args.javac, "--release", "17", "-d", str(classes), str(Path(__file__).resolve().parent / "ingame/StateCheck.java")], check=True)
    (work / "eula.txt").write_text("eula=true\n")
    (work / "server.properties").write_text(
        f"level-name=world\nonline-mode=false\nserver-ip=127.0.0.1\nserver-port={free_port()}\nmax-players=1\ndifficulty=peaceful\n"
        "enable-rcon=false\nenable-query=false\nview-distance=4\nsimulation-distance=4\nmax-tick-time=-1\npause-when-empty-seconds=-1\n"
    )
    java = args.java or find_java(args.minecraft, args.version)
    cp = os.pathsep.join([str(classes), *(unpack_server(args.server, work / "server") if args.server else classpath(args.minecraft, args.version))])
    cmd = [java, f"-Xmx{args.memory}", "-XX:+UseSerialGC", "--add-opens", "java.base/java.lang=ALL-UNNAMED", "-cp", cp, "massif.check.StateCheck", ",".join(class_names(args.minecraft, args.version)), str(region.resolve()), str(control), "--", "--nogui", "--universe", str(work), "--world", "world"]
    server = subprocess.Popen(cmd, cwd=work, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, bufsize=1)
    print(args.version, "started, process", server.pid)
    lines: queue.Queue = queue.Queue()
    log = []

    def read():
        for line in server.stdout:
            log.append(line.rstrip())
            lines.put(line.rstrip())

    threading.Thread(target=read, daemon=True).start()

    def wait_for(text, timeout):
        end = time.time() + timeout
        while time.time() < end:
            try:
                line = lines.get(timeout=0.5)
            except queue.Empty:
                if server.poll() is not None:
                    return None
                continue
            if text in line:
                return line
        return None

    def send(command):
        server.stdin.write(command + "\n")
        server.stdin.flush()

    orders = 0

    def order(kind, text=""):
        nonlocal orders
        (control / f"{orders}.tmp").write_text(text)
        (control / f"{orders}.tmp").rename(control / f"{orders}.{kind}")
        answer = control / f"{orders}.txt"
        orders += 1
        while not answer.exists():
            if server.poll() is not None:
                raise RuntimeError("the server stopped:\n" + "\n".join(log[-30:]))
            time.sleep(0.3)
        return answer.read_text()

    def ask(command, answer, timeout=120):
        while not lines.empty():
            lines.get_nowait()
        send(command)
        return wait_for(answer, timeout)

    reports = {}
    try:
        if not wait_for("Done (", 300):
            print("the server did not start:\n" + "\n".join(log[-40:]))
            return 1
        # Every chunk of the map, 256 at most by order.
        tiles = set()
        for f in region.glob("r.*.mca"):
            rx, rz = (int(v) for v in f.name.split(".")[1:3])
            head = f.read_bytes()[:4096]
            tiles |= {((rx * 32 + (i & 31)) >> 4, (rz * 32 + (i >> 5)) >> 4) for i in range(1024) if head[4 * i:4 * i + 3] != b"\0\0\0"}
        for x, z in sorted(tiles):
            send(f"forceload add {x * 256} {z * 256} {x * 256 + 255} {z * 256 + 255}")
        if args.faults:
            x, y, z = (int(v) for v in args.faults.split(","))
            for dx, dy, block in ((0, 0, "lantern[hanging=true]"), (3, 0, "dirt_path"), (3, 1, "stone"), (6, 0, "stone"), (6, 1, "poppy"), (9, 0, "oak_door[half=lower]")):
                send(f"setblock {x + dx} {y + dy} {z} minecraft:{block}")
        started = time.time()
        reports["loaded"] = order("look", "compare")
        print(f"every chunk loaded and looked at in {time.time() - started:.0f} s")
        print("items lying about:", ask("execute if entity @e[type=item]", "est "))
        def tick(seconds):
            # Its random ticks, in rounds, the scheduled ones between.
            for _ in range(12):
                order("tick", str(int(seconds * 20 * 3 / 12)))
                time.sleep(seconds / 12)

        tick(args.seconds)
        reports["ticked"] = order("look", "ask")
        print("items lying about:", ask("execute if entity @e[type=item]", "est "))
        # Then as if a block had changed beside each.
        tick(args.seconds / 4)
        reports["updated"] = order("look", "compare")
        print("items lying about:", ask("execute if entity @e[type=item]", "est "))
        send("execute as @e[type=item] at @s run data get entity @s")
        print("entities:", ask("execute if entity @e", "est "))
        ask("save-all flush", "Saved the game", 300)
        send("stop")
        server.wait(timeout=180)
    finally:
        if server.poll() is None:
            server.kill()
            server.wait()
        shutil.rmtree(work, ignore_errors=True)
    if args.report:
        args.report.mkdir(parents=True, exist_ok=True)
        (args.report / "server.log").write_text("\n".join(log))
        for k, v in reports.items():
            (args.report / f"{k}.tsv").write_text(v)
    for k, v in reports.items():
        rows = [r.split("\t") for r in v.splitlines()]
        print(f"\n== {k}: {rows[0][1]}")
        for kind in ("FAILED", "CHANGED", "FALLS", "RESHAPED", "LOST", "BARE"):
            some = sorted((r for r in rows if r[0] == kind), key=lambda r: -int(r[1]) if r[1].isdigit() else 0)
            print(f"{kind}: {sum(int(r[1]) for r in some if r[1].isdigit())} blocks, {len(some)} kinds")
            for r in some[:25]:
                print("   ", " | ".join(r[1:]))
    problems = [l for l in log if re.search(r"ERROR|WARN|Exception|Failed|Skipping|Unable|Unknown|Recreating", l)]
    print(f"\n{len(problems)} lines of warnings and errors in the game's log")
    for l in problems[:40]:
        print("   ", l[:300])
    bad = any(re.search(r"^(FAILED|CHANGED|FALLS|LOST|BARE)", v, re.M) for v in reports.values())
    return 1 if bad or any("ERROR" in l for l in problems) else 0


if __name__ == "__main__":
    sys.exit(main())
