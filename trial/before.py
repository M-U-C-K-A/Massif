# In a copy of main (its folder given): the test that draws a map of one's own
# from the views asked for, with main's own trees. For a trial only.
import sys
mine = open("crates/massif-app/src/mod_look_tests.rs").read()
path = sys.argv[1] + "/crates/massif-app/src/mod_look_tests.rs"
main = open(path).read()
first, last = "/// The first of the map's areas as a 3D View", "/// The Alpine range sample with Conquest Reforged's blocks read"
new = mine[mine.index(first):mine.index(last)]
new = new[:new.index("    let reg = &h.state().doc.world.registry;\n    let old:")] + "}\n\n"
assert main.count(last) == 1
open(path, "w").write(main.replace(last, new + last))
