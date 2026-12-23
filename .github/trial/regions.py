"""What an exported world holds: a hash of every file, the region files' without their times."""
import hashlib, os, sys
def long(p):
    if os.name != "nt": return p
    p = os.path.abspath(p)
    return "\\\\?\\UNC\\" + p[2:] if p.startswith("\\\\") else "\\\\?\\" + p
def world(d):
    out = {}
    for r, _, fs in os.walk(d):
        for f in fs:
            p = os.path.join(r, f)
            b = open(long(p), "rb").read()
            if f.endswith(".mca"):
                b = b[:4096] + b[8192:]
            out[os.path.relpath(p, d).replace("\\", "/")] = hashlib.sha256(b).hexdigest()[:16]
    return out
a = world(sys.argv[1])
if len(sys.argv) > 2:
    b = world(sys.argv[2])
    diff = sorted(k for k in a.keys() | b.keys() if a.get(k) != b.get(k))
    print("same" if not diff else f"differ in {diff}", f"({len(a)} files)")
else:
    for k in sorted(a): print(a[k], k)
