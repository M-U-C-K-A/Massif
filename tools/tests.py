#!/usr/bin/env python3
"""The workspace's tests, built on one machine and run on others.

  tools/tests.py pack <folder>            the test programs `cargo test --no-run
                                          --message-format=json` names on the
                                          standard input, into a folder
  tools/tests.py run <folder> <k> <n>     the k-th of n shares of those tests, but
                                          for the Mac's (tools/mac-tests.txt)
  tools/tests.py mac <folder>             the Mac's

Each test runs in a process of its own: the software Vulkan driver of GitHub's
machines crashes when many tests hold a device in one process. GitHub leaves out
exactly what `mac` runs, and both refuse a line that names no test: none falls
between the two.
"""
import json, os, re, shutil, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LIST = os.path.join(ROOT, "tools", "mac-tests.txt")
# The tests of a crate that a test may take: ten minutes, then it hangs.
LIMIT = 600
# But for those known to be long, by their whole name: 328 s on a quiet Mac,
# past ten minutes while another app works.
LIMITS = {"every_piece_of_wood_is_carried": 1800}


def pack(folder):
    os.makedirs(folder)
    index = []
    for line in sys.stdin:
        if not line.startswith("{"):
            continue
        m = json.loads(line)
        if m.get("reason") != "compiler-artifact" or not m.get("executable"):
            continue
        if not m["profile"]["test"]:
            # A program made for the tests, which look for it beside them.
            if m["target"]["name"].endswith("-stand-in"):
                shutil.copy(m["executable"], folder)
            continue
        crate = os.path.dirname(os.path.relpath(m["manifest_path"], ROOT))
        name = f"{os.path.basename(crate)}.{m['target']['name']}"
        shutil.copy(m["executable"], os.path.join(folder, name))
        index.append((name, crate))
    assert index, "no test program in what cargo said"
    assert len({n for n, _ in index}) == len(index), "two test programs of one name"
    with open(os.path.join(folder, "index"), "w") as f:
        f.writelines(f"{n}\t{c}\n" for n, c in sorted(index))
    print(f"{len(index)} test programs packed.")


def names(program, *more):
    out = subprocess.run([program, "--list", "--format", "terse", *more], capture_output=True, text=True, check=True).stdout
    return [l[: -len(": test")] for l in out.splitlines() if l.endswith(": test")]


def tests(folder, macs):
    """(program, folder it runs in, test) of every test: the Mac's or the others'."""
    lines = []
    with open(LIST) as f:
        for line in f:
            words = line.split("#")[0].split()
            if words:
                assert len(words) == 2, f"{LIST}: not `<crate> <part of a test's name>`: {line.strip()}"
                lines.append(tuple(words))
    found, used, packed = [], set(), set()
    with open(os.path.join(folder, "index")) as f:
        for line in f:
            name, crate = line.rstrip("\n").split("\t")
            program = os.path.abspath(os.path.join(folder, name))
            os.chmod(program, 0o755)
            packed.add(os.path.basename(crate))
            left_out = set(names(program, "--ignored"))
            for t in names(program):
                hits = {l for l in lines if l[0] == os.path.basename(crate) and (l[1] == "*" or l[1] in t)}
                used |= hits
                if t not in left_out and bool(hits) == macs:
                    found.append((program, os.path.join(ROOT, crate), t))
    idle = [l for l in lines if l not in used]
    assert not idle, f"{LIST} names tests that do not exist: {idle}"
    return sorted(found, key=lambda t: (t[2], t[0]))


def one(test):
    program, folder, name = test
    env = dict(os.environ, CARGO_MANIFEST_DIR=folder, RUST_BACKTRACE="1")
    for left in (2, 1, 0):
        start = time.time()
        try:
            r = subprocess.run([program, "--exact", name], cwd=folder, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=LIMITS.get(name, LIMIT))
            code, said = r.returncode, r.stdout.decode(errors="replace")
        except subprocess.TimeoutExpired as e:
            code, said = "too long", (e.stdout or b"").decode(errors="replace")
        # Exactly this one ran.
        ok = code == 0 and re.search(r"^running 1 test$", said, re.M) is not None
        # Killed by a signal with no assertion failed: the driver, as a rule.
        # Tried again; a test that does it each time fails.
        if ok or left == 0 or not (isinstance(code, int) and code < 0 and "panicked at" not in said):
            break
        print(f"again ({code}) {name}", flush=True)
    took = time.time() - start
    print(f"{'ok' if ok else f'FAILED ({code})'} {took:.1f} {name}", flush=True)
    return ok, took, name, said


def run(todo, jobs):
    assert todo, "no tests to run"
    with ThreadPoolExecutor(jobs) as pool:
        done = list(pool.map(one, todo))
    bad = [d for d in done if not d[0]]
    for _, _, name, said in bad:
        print(f"---- {name}\n" + "\n".join(said.splitlines()[-40:]))
    print("The slowest:", ", ".join(f"{n} {t:.0f} s" for _, t, n, _ in sorted(done, key=lambda d: -d[1])[:12]))
    print(f"test result: {'FAILED' if bad else 'ok'}. {len(done) - len(bad)} passed; {len(bad)} failed; {sum(d[1] for d in done):.0f} s in all")
    return 1 if bad else 0


if __name__ == "__main__":
    what, folder = sys.argv[1:3]
    if what == "pack":
        pack(folder)
    elif what == "run":
        k, n = int(sys.argv[3]), int(sys.argv[4])
        sys.exit(run(tests(folder, False)[k - 1 :: n], os.cpu_count()))
    elif what == "mac":
        sys.exit(run(tests(folder, True), 4))
    else:
        sys.exit(__doc__)
