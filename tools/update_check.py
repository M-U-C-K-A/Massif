#!/usr/bin/env python3
"""Massif updating itself, for real: an older build installed as a user would,
a server on this computer in GitHub's place, and the newer build it brings.

  update_check.py <case> <map.massif> <version>=<its file> <version>=<its file>...

The files are what release.yml packages (a zip, a .tar.gz, an AppImage, a
.deb), both built with MASSIF_UPDATE_TEST_PORT=47613: only such builds ask this
server, and do by themselves what the case says:

  restart   fetched, Restart to update, opened again with its map
  quit      fetched, put in place at the quit, opened later
  chain     each version finds the next, its program as it was published. With
            MASSIF_BEFORE, the file of a version that did not update itself:
            that one runs first and is replaced by hand, and its settings and
            an automatic save it left are looked at after each version
  open      as restart, with a second Massif open: nothing changes before that
            one is closed
  crash     a newer version that closes as it starts: the older one is back;
            and the version after it, if one is given, takes its place
  published as restart, from GitHub itself: the files of two releases that are
            out, downloaded from there; no build of the tests, no server here
  applications as restart, in macOS's /Applications, downloaded by a browser
            and allowed by the user
  disk      as restart, on another disk than the system's
  save      as restart, with changes to the map, saved first
  digest    a file that is not the one described: nothing changes
  offline   the network goes once the new version is known
  cut       the download breaks off, each time it is taken up
  full      the disk is full before the new version is unpacked
  readonly  Massif may not write where it is

It opens and closes Massif, and writes in the settings of whoever runs it: it
runs on GitHub's machines alone.
"""

import hashlib
import http.server
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import threading
import time
import unicodedata

PORT = 47613
case, map_file = sys.argv[1], pathlib.Path(sys.argv[2]).resolve()
# What is published, oldest first: 1.6.0=<its file>. The first is installed.
versions = [(a.split("=", 1)[0], pathlib.Path(a.split("=", 1)[1]).resolve()) for a in sys.argv[3:]]
(old, old_file), (new, new_file) = versions[:2]
mac, windows = sys.platform == "darwin", sys.platform == "win32"
home = pathlib.Path.home()
if os.environ.get("GITHUB_ACTIONS") != "true":
    # It opens Massif over and over, and writes in its settings.
    sys.exit("update_check.py runs on GitHub's machines alone")
storage = pathlib.Path(os.environ["APPDATA"]) / "massif/data" if windows else home / "Library/Application Support/massif" if mac else home / ".local/share/massif"
state = pathlib.Path(os.environ["LOCALAPPDATA"]) / "Massif" if windows else home / "Library/Logs/Massif" if mac else home / ".local/state/massif"

def described(version, file):
    data = file.read_bytes()
    digest = hashlib.sha256(b"another file" if case == "digest" else data).hexdigest()
    # The name GitHub gives the file: no ~ in it.
    return {"tag_name": f"v{version}", "prerelease": "-" in version, "draft": False, "html_url": f"https://github.com/M-U-C-K-A/Massif/releases/tag/v{version}", "body": f"## New in {version}\n\n**A test.** Of an update.", "assets": [{"name": file.name.replace("~", "."), "size": len(data), "digest": f"sha256:{digest}", "browser_download_url": "https://example.org/never-read"}]}


data, digest, name = new_file.read_bytes(), hashlib.sha256(new_file.read_bytes()).hexdigest(), new_file.name.replace("~", ".")
published = versions[:2]
asked = []


class Server(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        asked.append(self.path)
        status, start = 200, 0
        files = {f"/files/v{v}/{f.name.replace('~', '.')}": f for v, f in published}
        if self.path == "/latest":
            # As GitHub's: never a beta.
            stable = [p for p in published if "-" not in p[0]]
            body = json.dumps(described(*stable[-1])).encode() if stable else b'{"message": "Not Found"}'
            status = 200 if stable else 404
        elif self.path == "/last":
            body = json.dumps([described(*p) for p in reversed(published)]).encode()
        elif self.path in files:
            whole = files[self.path].read_bytes()
            start = int(self.headers.get("Range", "bytes=0-")[6:].rstrip("-"))
            body = whole[start:]
            status = 206 if start else 200
        else:
            status, body = 404, b""
        self.send_response(status)
        if start:
            self.send_header("Content-Range", f"bytes {start}-{len(whole) - 1}/{len(whole)}")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        # The first connection breaks halfway.
        if self.path.startswith("/files") and (case == "cut" or sum(a.startswith("/files") for a in asked) == 1):
            body = body[: len(body) // 2]
            self.close_connection = True
        try:
            self.wfile.write(body)
        except OSError:
            pass
        if case == "offline":
            self.server.server_close()

    def log_message(self, *_):
        pass


published_case = case == "published"
if not published_case:
    threading.Thread(target=http.server.ThreadingHTTPServer(("127.0.0.1", PORT), Server).serve_forever, daemon=True).start()


def read(name):
    try:
        return (state / name).read_text(encoding="utf-8", errors="replace")
    except OSError:
        return ""


def ours():
    """The processes of the Massifs of this test."""
    if windows:
        lines = subprocess.run(["tasklist", "/FI", "IMAGENAME eq Massif.exe", "/FO", "CSV", "/NH"], capture_output=True, text=True).stdout.splitlines()
        return [l.split('","')[1] for l in lines if l.startswith('"')]
    if not mac:
        return subprocess.run(["pgrep", "-x", "massif"], capture_output=True, text=True).stdout.split()
    # By where they run from, letters with accents written either way.
    plain = lambda t: unicodedata.normalize("NFC", t)
    lines = subprocess.run(["ps", "-axwwo", "pid=,command="], capture_output=True, text=True, errors="replace").stdout.splitlines()
    return [l.split()[0] for l in lines if plain(l.strip().split(" ", 1)[1]).startswith((plain(f"{root}/Contents/MacOS/massif"), plain(f"{root.parent}/.Massif-update/")))]


def close(processes):
    for p in processes:
        subprocess.run(["taskkill", "/F", "/PID", p] if windows else ["kill", p], capture_output=True)


def close_all():
    close(ours())
    end = time.time() + 20
    while ours() and time.time() < end:
        time.sleep(0.25)
    if ours() and not windows:
        subprocess.run(["kill", "-9", *ours()], capture_output=True)
    time.sleep(1)


def running():
    return bool(ours())


def fail(why):
    print(f"::error::{case}: {why}")
    for f in ("update.log", "startup.log", "startup.previous.log", "update-failed.json"):
        print(f"--- {f}\n{read(f)[-6000:]}")
    print("asked:", asked)
    try:
        whole()
    except Exception as e:
        print("what is installed was not looked at:", e)
    close_all()
    sys.exit(1)


def whole():
    """What is installed after a failure: which version's files, all of them,
    and whether it answers."""
    now = {k: v for k, v in files(root).items() if mac or k != "My own.massif" and not k.startswith((".massif-update", f".{old_file.name}.update"))}
    print("installed: the files of", [k for k, v in expected.items() if v == now] or "no version whole", "- left beside:", left())
    try:
        said = subprocess.run([program, "--version"], capture_output=True, text=True, timeout=60)
        print("it answers:", said.stdout.strip(), said.stderr.strip()[:500], said.returncode)
    except Exception as e:
        print("it does not answer:", e)
    if not windows:
        for command in (["ps", "-axo", "pid,ppid,etime,time,state,command"], ["df", "-h"], ["uptime"]):
            lines = subprocess.run(command, capture_output=True, text=True, errors="replace").stdout.splitlines()
            print("\n".join(l[:200] for l in lines if command[0] != "ps" or "assif" in l or "hdiu" in l or "diskimage" in l))


def until(what, done, seconds=480):
    end = time.time() + seconds
    while time.time() < end:
        if done():
            print(f"[{time.strftime('%H:%M:%S')}] {what}", flush=True)
            return
        time.sleep(0.25)
    fail(f"not after {seconds} s: {what}")


def unpack(file, to):
    """As the user does; gives what holds the program."""
    to.mkdir(parents=True, exist_ok=True)
    if mac:
        subprocess.run(["ditto", "-x", "-k", file, to], check=True)
        return to / "Massif.app"
    if file.name.endswith(".zip"):
        shutil.unpack_archive(file, to)
        return to / "Massif"
    if file.name.endswith(".tar.gz"):
        subprocess.run(["tar", "-xzf", file, "-C", to], check=True)
        return next(p for p in to.iterdir() if p.name.startswith("massif-"))
    shutil.copy2(file, to / file.name)
    (to / file.name).chmod(0o755)
    return to


def files(root):
    return {str(p.relative_to(root)): os.readlink(p) if p.is_symlink() else hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(root.rglob("*")) if p.is_symlink() or p.is_file()}


def small_disk(at, free):
    """A disk of its own at `at`, with room for the older version and `free`
    bytes more."""
    size = sum(p.stat().st_size for p in (unpack(old_file, work / "measured")).rglob("*") if p.is_file() and not p.is_symlink()) + free
    at.mkdir(parents=True)
    if mac:
        size = int(size * 1.05) + (30 << 20)
        subprocess.run(["hdiutil", "create", "-size", f"{size >> 10}k", "-fs", "APFS", "-volname", "Massif update test", work / "small.dmg"], check=True, stdout=subprocess.DEVNULL)
        subprocess.run(["hdiutil", "attach", "-nobrowse", "-mountpoint", at, work / "small.dmg"], check=True, stdout=subprocess.DEVNULL)
    elif windows:
        # diskpart reads neither UTF-8 nor names with accents.
        disk, script = pathlib.Path(os.environ["RUNNER_TEMP"]) / f"{case}.vhdx", pathlib.Path(os.environ["RUNNER_TEMP"]) / f"{case}.txt"
        letter = {"disk": "T", "full": "U"}[case]
        script.write_text(f'create vdisk file="{disk}" maximum={(size >> 20) + 30} type=expandable\nselect vdisk file="{disk}"\nattach vdisk\ncreate partition primary\nformat fs=ntfs quick\nassign letter={letter}\n')
        subprocess.run(["diskpart", "/s", script], check=True)
        at = pathlib.Path(f"{letter}:/mise à jour")
    else:
        subprocess.run(["sudo", "mount", "-t", "tmpfs", "-o", f"size={size + (10 << 20)},uid={os.getuid()}", "tmpfs", at], check=True)
    return at


def app_of(root, file):
    return root / file.name if file.suffix == ".AppImage" else root / "Contents/MacOS/massif" if mac else root / ("Massif.exe" if windows else "massif")


def seen_before():
    """The version before those that update themselves, as someone used it: its
    settings, one of them changed, and an automatic save it left as it was
    ended. Gives what has to be there after each update."""
    file = pathlib.Path(os.environ["MASSIF_BEFORE"]).resolve()
    at = unpack(file, work / "before")
    if mac:
        subprocess.run(["open", "-n", at, "--args", the_map], check=True)
    else:
        subprocess.Popen([app_of(at, file), the_map], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
    until("the version before opened the map", lambda: "the start is over" in read("startup.log"))
    ron = storage / "app.ron"
    time.sleep(5)
    if windows:
        subprocess.run(["taskkill", "/IM", "Massif.exe"], capture_output=True)
    elif mac:
        subprocess.run(["osascript", "-e", f'tell application "{at}" to quit'])

    def written():
        # Written as it quits; or, half a minute later, at any frame drawn.
        if not windows and not mac:
            subprocess.run(["xdotool", "mousemove", str(400 + int(time.time() * 4) % 200), "400"])
        return ron.is_file() and "autosave_minutes" in ron.read_text(encoding="utf-8")

    until("it wrote its settings", written, 120)
    time.sleep(3)
    pids = ours() if not mac else subprocess.run(["pgrep", "-x", "massif"], capture_output=True, text=True).stdout.split()
    close(pids)
    time.sleep(3)
    text = ron.read_text(encoding="utf-8")
    changed = re.sub(r"(autosave_minutes\W+)5\b", r"\g<1>10", text)
    if changed == text:
        fail(f"no setting to change in {text[:3000]}")
    ron.write_text(changed, encoding="utf-8")
    saves = state / "Autosave"
    saves.mkdir(exist_ok=True)
    shutil.copy(map_file, saves / "1798000000-1-3-7.massif")
    (saves / "1798000000-1-3-7.json").write_text(json.dumps({"session": "1798000000-1", "generation": 3, "name": "Not saved", "path": None, "taken": int(time.time()) - 600, "revision": 7}))
    (storage / "brushes").mkdir(exist_ok=True)
    (storage / "brushes/My own.txt").write_text("the user's")
    print("used before:", at.name, "- settings of", len(text), "bytes")
    return {p: p.read_bytes() for p in [*saves.glob("1798000000-1-3-7.*"), storage / "brushes/My own.txt"]}


def kept():
    """The settings and the automatic save of the version before."""
    for p, was in before_updates.items():
        if not p.is_file() or p.read_bytes() != was:
            fail(f"{p.name} is not as it was")
    if before_updates:
        text = (storage / "app.ron").read_text(encoding="utf-8")
        if not re.search(r"autosave_minutes\W+10\b", text):
            fail(f"the settings are not kept: {text[:3000]}")
        print("the settings and the automatic save are as they were")


work = pathlib.Path(os.environ["RUNNER_TEMP"]) / f"mise à jour {case} {old_file.suffix[1:]}"
shutil.rmtree(work, ignore_errors=True)
shutil.rmtree(state, ignore_errors=True)
state.mkdir(parents=True)
deb = old_file.suffix == ".deb"
if deb:
    subprocess.run(["sudo", "apt-get", "install", "-y", "-q", str(old_file)], check=True, stdout=subprocess.DEVNULL)
    program = pathlib.Path("/opt/massif/massif")
    (home / "Downloads").mkdir(exist_ok=True)
    work.mkdir()
else:
    place = work / "installed"
    if case == "disk":
        place = small_disk(place, len(data) * 8)
    if case == "full":
        # Enough for the download, not for what it holds.
        place = small_disk(place, len(data) + (len(data) // 3 if old_file.suffix != ".AppImage" else -len(data) // 2))
    root = unpack(old_file, place)
    if case == "applications":
        # As a browser leaves it, and Open Anyway in the system's settings.
        shutil.rmtree("/Applications/Massif.app", ignore_errors=True)
        subprocess.run(["ditto", root, "/Applications/Massif.app"], check=True)
        root = pathlib.Path("/Applications/Massif.app")
        subprocess.run(["xattr", "-r", "-w", "com.apple.quarantine", "01c1;694a0000;Safari;", root], check=True)
    image = old_file.suffix == ".AppImage"
    program = app_of(root, old_file)
    expected = {p: files(unpack(f, work / p)) for p, f in [("older", old_file), ("newer", new_file), *versions[2:]]}
    if image:
        # The file keeps the name the user knows it by.
        expected = {k: {old_file.name: next(iter(v.values()))} for k, v in expected.items()}
    beside = root.parent if mac else place if image else root
    (beside / "My own.massif").write_bytes(b"a map of the user's")
the_map = work / "My map é.massif"
shutil.copy(map_file, the_map)
before = the_map.read_bytes()
drive = state / "update-test.txt"
before_updates = seen_before() if case == "chain" and "MASSIF_BEFORE" in os.environ else {}
if case != "open":
    drive.write_text(f"crash {new}" if case == "crash" else case)


def open_massif(*args):
    if mac:
        subprocess.run(["open", "-n", "--env", f"HOME={home}", *(["--env", "MASSIF_UPDATE_DRIVE=restart"] if published_case else []), root, *(["--args", *args] if args else [])], check=True)
    else:
        subprocess.Popen([program, *args], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True, env={**os.environ, **({"MASSIF_UPDATE_DRIVE": "restart"} if published_case else {})})


def in_place(which):
    now = files(root)
    if not mac:
        now = {k: v for k, v in now.items() if k != "My own.massif" and not k.startswith((".massif-update", f".{old_file.name}.update"))}
    else:
        subprocess.run(["codesign", "--verify", "--strict", "--deep", root], check=True)
    if now != expected[which]:
        fail(f"the files are not the {which} version's: {sorted(set(now.items()) ^ set(expected[which].items()))[:12]}")
    if (beside / "My own.massif").read_bytes() != b"a map of the user's" or (the_map.read_bytes() != before) != (case == "save"):
        fail("a map was changed")
    kept()


def left():
    return [p.name for p in list(beside.iterdir()) + list(beside.parent.iterdir()) if p.name.startswith(".") and "update" in p.name]


if windows and case in ("restart", "chain", "crash", "published"):
    # As Explorer holds the thumbnails' library: loaded, in this process.
    import ctypes

    libraries = [ctypes.WinDLL(str(p)) for p in root.glob("*.dll") if p.name in ("MassifThumbnails.dll", "dxcompiler.dll")]
    print("held open:", [pathlib.Path(l._name).name for l in libraries])
if case == "readonly":
    if windows:
        subprocess.run(["icacls", root, "/deny", f"{os.environ['USERNAME']}:(OI)(CI)(WD,AD,DC)"], check=True, stdout=subprocess.DEVNULL)
    else:
        os.chmod(beside, 0o555)
open_massif(the_map)
started = time.time()
def newer_out(k):
    """A day later, the next version is published: Massif is opened again."""
    published.append(versions[k])
    close_all()
    for f in ("update.json", "startup.log"):
        (state / f).unlink(missing_ok=True)
    open_massif(the_map)
    until(f"{versions[k][0]} took its place", lambda: f"Massif {versions[k][0]} on" in read("startup.log") and "the start is over" in read("startup.log"))
    in_place(versions[k][0])
    until("nothing is left", lambda: not left(), 120)


if case == "open":
    until("the first Massif is open", lambda: "the start is over" in read("startup.log"))
    (state / "startup.log").unlink(missing_ok=True) if not windows else None
    first = ours()
    open_massif(the_map)
    until("a second one is open", lambda: len(ours()) > len(first) and "the start is over" in read("startup.log"))
    time.sleep(3)
    both = ours()
    drive.write_text("restart")
    if mac:
        # Idle, it draws nothing and does not see the file: brought to the
        # front, it does, as at a user's click.
        subprocess.run(["open", root], check=True)
    until("the update is ready", lambda: "is ready" in read("update.log"))
    time.sleep(10)
    in_place("older")
    if sorted(ours()) != sorted(both):
        fail(f"not the same two open: {both}, {ours()}")
    print("nothing changed while two are open")
    fetcher = re.search(r"\[(\d+)\] v\S+ is ready", read("update.log")).group(1)
    close([p for p in both if p != fetcher])
if deb:
    until("the package is fetched", lambda: "is ready" in read("update.log"))
    package = home / "Downloads" / name
    if hashlib.sha256(package.read_bytes()).hexdigest() != digest:
        fail("not the package")
    close_all()
    subprocess.run(["sudo", "apt-get", "install", "-y", "-q", str(package)], check=True, stdout=subprocess.DEVNULL)
    said = subprocess.run([program, "--version"], capture_output=True, text=True).stdout.strip()
    if said != f"Massif {new}":
        fail(f"{said} once installed")
elif case in ("digest", "offline", "cut", "full", "readonly"):
    said = {"digest": "not ready: not the file GitHub describes", "readonly": "cannot: ReadOnly"}.get(case, "not ready:")
    until("the update stops", lambda: said in read("update.log"))
    print(read("update.log"))
    if case == "full" and "full" not in read("update.log"):
        fail("not for the disk")
    in_place("older")
    if left() or not running():
        fail(f"left: {left()}, running: {running()}")
    # It starts as ever, with its map.
    close_all()
    (state / "startup.log").unlink()
    open_massif(the_map)
    until("the older version opens again", lambda: f"Massif {old} on" in read("startup.log") and "the start is over" in read("startup.log"))
    in_place("older")
elif case == "crash":
    until("the newer version did not start", lambda: "closed before it was known to work" in read("update.log"))
    until("the older one is back and open", lambda: f"Massif {old} on" in read("startup.log") and "was put back" in read("update.log") and "the start is over" in read("startup.log"))
    in_place("older")
    if json.loads(read("update-failed.json"))["version"] != new:
        fail("the failure is not kept")
    # Windows lets go of the helper's own file at the next start.
    if windows:
        for l in libraries:
            ctypes.windll.kernel32.FreeLibrary(ctypes.c_void_p(l._handle))
    close_all()
    (state / "startup.log").unlink()
    open_massif()
    until("the older one opens again", lambda: "the start is over" in read("startup.log"))
    until("nothing is left", lambda: not left(), 60)
    for k in range(2, len(versions)):
        newer_out(k)
else:
    if case == "quit":
        until("it is in place", lambda: f"{new} is in place" in read("update.log"))
        until("it is closed", lambda: not running(), 30)
        in_place("newer")
        (state / "startup.log").unlink()
        open_massif()
    until("the newer version is open", lambda: f"Massif {new} on" in read("startup.log") and "the start is over" in read("startup.log"))
    in_place("newer")
    if case in ("restart", "save", "chain", "disk", "published", "applications", "open"):
        until("it is known to work", lambda: "the new version works" in read("update.log"), 60)
        if the_map.name not in read("startup.log"):
            fail("not opened with its map")
    if windows and case in ("restart", "chain", "published"):
        for l in libraries:
            ctypes.windll.kernel32.FreeLibrary(ctypes.c_void_p(l._handle))
    until("nothing is left", lambda: not left(), 120)
    if not running():
        fail("it is not running")
    for k in range(2, len(versions)):
        newer_out(k)
    if mac:
        known = subprocess.run(["/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister", "-dump"], capture_output=True, text=True, errors="replace").stdout
        plugins = subprocess.run(["pluginkit", "-m", "-v", "-p", "com.apple.quicklook.thumbnail"], capture_output=True, text=True).stdout
        print("Launch Services knows the app:", str(root) in known, "- the Quick Look extension:", [l.strip() for l in plugins.splitlines() if "massif" in l.lower()])
        if str(root) not in known or ".Massif-update" in known:
            fail("Launch Services does not know it, or knows the one replaced")
    if windows:
        # Read as it is: `reg` writes accents in the console's own letters.
        import winreg

        said = winreg.QueryValue(winreg.HKEY_CURRENT_USER, r"Software\Classes\Massif.Map\shell\open\command")
        print("Explorer opens maps with:", said)
        if str(program).lower() not in said.lower():
            fail("the file type is not its own")
print(read("update.log"))
if case not in ("offline", "readonly", "published") and sum(a.startswith("/files") for a in asked) < 2:
    fail("the broken connection was not taken up again")
close_all()
if case == "applications":
    shutil.rmtree(root)
if case == "readonly" and not windows:
    os.chmod(beside, 0o755)
if case in ("full", "disk") and mac:
    subprocess.run(["hdiutil", "detach", "-force", place], stdout=subprocess.DEVNULL)
print(f"update_check: {case} with {old_file.name}: fine, {time.time() - started:.0f} s")
