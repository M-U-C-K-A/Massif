"""A scene of the benchmark rendered by Blender's Cycles, the independent
reference of the path tracers:

    Blender --background --factory-startup --python reference.py -- <scene folder> <samples> [scale] [denoise]

The scene folder is written by `bench export`. Writes reference.exr (the
light, linear, without the air between the eyes and the land) and
depth.f32 beside it. Same faces, textures, tints, sun and sky as the
engines; no water, fog, or air.
"""
import json
import math
import sys
import time
from pathlib import Path

import bpy
import numpy as np
from mathutils import Matrix, Vector

args = sys.argv[sys.argv.index("--") + 1:]
folder, samples = Path(args[0]), int(args[1])
scale = float(args[2]) if len(args) > 2 and args[2] != "denoise" else 1.0
info = json.loads((folder / "scene.json").read_text())
F = info["faces"]
pos = np.fromfile(folder / "pos.f32", np.float32).reshape(F * 4, 3)
uv = np.fromfile(folder / "uv.f32", np.float32).reshape(F * 4, 2)
attr = np.fromfile(folder / "attr.f32", np.float32).reshape(F, 9)
eye = np.array(info["eye"], np.float32)
# Blender's z is up: (x, y, z) of the engine is (x, -z, y) of Blender, the
# eyes at the origin, where floats are finest.
turn = lambda p: np.stack([p[..., 0], -p[..., 2], p[..., 1]], -1)

for o in list(bpy.data.objects):
    bpy.data.objects.remove(o)
mesh = bpy.data.meshes.new("scene")
mesh.vertices.add(F * 4)
mesh.vertices.foreach_set("co", turn(pos - eye).ravel())
mesh.loops.add(F * 4)
mesh.loops.foreach_set("vertex_index", np.arange(F * 4, dtype=np.int32))
mesh.polygons.add(F)
mesh.polygons.foreach_set("loop_start", np.arange(0, F * 4, 4, dtype=np.int32))
layer = mesh.uv_layers.new(name="uv")
layer.uv.foreach_set("vector", uv.ravel())
for k, name in enumerate(["tile", "tint", None, None, "rough", "metal", "glow", "leaf", "sided"]):
    if name is None:
        continue
    if name == "tint":
        a = mesh.attributes.new(name, "FLOAT_VECTOR", "FACE")
        a.data.foreach_set("vector", attr[:, 1:4].ravel().copy())
    else:
        a = mesh.attributes.new(name, "FLOAT", "FACE")
        a.data.foreach_set("value", attr[:, k].copy())
mesh.update()
obj = bpy.data.objects.new("scene", mesh)
bpy.context.scene.collection.objects.link(obj)

mat = bpy.data.materials.new("block")
mat.use_nodes = True
T = mat.node_tree
T.nodes.clear()
N, L = T.nodes.new, T.links.new


def attribute(name, out="Fac"):
    n = N("ShaderNodeAttribute")
    n.attribute_name = name
    return n.outputs[out]


def maths(op, a, b=None):
    n = N("ShaderNodeMath")
    n.operation = op
    for k, x in enumerate([a, b]):
        if x is None:
            continue
        if isinstance(x, (int, float)):
            n.inputs[k].default_value = x
        else:
            L(x, n.inputs[k])
    return n.outputs[0]


uvn = N("ShaderNodeUVMap")
uvn.uv_map = "uv"
split = N("ShaderNodeSeparateXYZ")
L(uvn.outputs[0], split.inputs[0])
across = info["across"]
tile = attribute("tile")
col = maths("MODULO", tile, across)
row = maths("FLOOR", maths("DIVIDE", maths("ADD", tile, 0.01), across))
# Whole texels: clamped a hair in from the tile's edge.
inside = lambda x: maths("MINIMUM", maths("MAXIMUM", x, 1e-4), 1 - 1e-4)
fract = lambda x: maths("SUBTRACT", x, maths("FLOOR", x))
near_one = lambda x: maths("SUBTRACT", x, maths("MULTIPLY", 1e-4, x))
u = maths("DIVIDE", maths("ADD", col, inside(fract(near_one(split.outputs[0])))), across)
v = maths("SUBTRACT", 1.0, maths("DIVIDE", maths("ADD", row, inside(fract(near_one(split.outputs[1])))), across))
at = N("ShaderNodeCombineXYZ")
L(u, at.inputs[0])
L(v, at.inputs[1])
tex = N("ShaderNodeTexImage")
tex.image = bpy.data.images.load(str(folder / "atlas.png"))
tex.image.alpha_mode = "CHANNEL_PACKED"
tex.interpolation = "Closest"
L(at.outputs[0], tex.inputs[0])
mul = N("ShaderNodeVectorMath")
mul.operation = "MULTIPLY"
L(tex.outputs[0], mul.inputs[0])
L(attribute("tint", "Vector"), mul.inputs[1])
low = N("ShaderNodeVectorMath")
low.operation = "MINIMUM"
low.inputs[1].default_value = (1, 1, 1)
L(mul.outputs[0], low.inputs[0])
albedo = low.outputs[0]
bsdf = N("ShaderNodeBsdfPrincipled")
L(albedo, bsdf.inputs["Base Color"])
L(attribute("rough"), bsdf.inputs["Roughness"])
L(attribute("metal"), bsdf.inputs["Metallic"])
bsdf.inputs["IOR"].default_value = 1.5
L(albedo, bsdf.inputs["Emission Color"])
bright = N("ShaderNodeMapRange")
bright.interpolation_type = "SMOOTHSTEP"
bright.inputs[1].default_value = 0.35
bright.inputs[2].default_value = 0.7
biggest = N("ShaderNodeSeparateColor")
biggest.mode = "HSV"
L(tex.outputs[0], biggest.inputs[0])
L(biggest.outputs[2], bright.inputs[0])
L(maths("MULTIPLY", maths("MULTIPLY", attribute("glow"), 8 * 0.05), bright.outputs[0]), bsdf.inputs["Emission Strength"])
# Leaves let 18 % through, tinted twice.
squared = N("ShaderNodeVectorMath")
squared.operation = "MULTIPLY"
L(albedo, squared.inputs[0])
L(albedo, squared.inputs[1])
through = N("ShaderNodeBsdfTranslucent")
L(squared.outputs[0], through.inputs[0])
leaf = N("ShaderNodeMixShader")
L(maths("MULTIPLY", attribute("leaf"), 0.18), leaf.inputs[0])
L(bsdf.outputs[0], leaf.inputs[1])
L(through.outputs[0], leaf.inputs[2])
hole = N("ShaderNodeBsdfTransparent")
geo = N("ShaderNodeNewGeometry")
solid = maths("MULTIPLY", maths("GREATER_THAN", tex.outputs[1], 0.5), maths("SUBTRACT", 1.0, maths("MULTIPLY", attribute("sided"), geo.outputs["Backfacing"])))
mix = N("ShaderNodeMixShader")
L(solid, mix.inputs[0])
L(hole.outputs[0], mix.inputs[1])
L(leaf.outputs[0], mix.inputs[2])
out = N("ShaderNodeOutputMaterial")
L(mix.outputs[0], out.inputs[0])
mat.cycles.emission_sampling = "NONE"
mesh.materials.append(mat)

S = bpy.context.scene
# The sky, from the engine's tables.
w, h = info["sky"]
px = np.fromfile(folder / "sky.f32", np.float32).reshape(h, w, 4)
sky = bpy.data.images.new("sky", w, h, float_buffer=True)
sky.colorspace_settings.name = "Linear Rec.709"
sky.pixels.foreach_set(px[::-1].ravel())
world = bpy.data.worlds.new("sky")
world.use_nodes = True
S.world = world
wt = world.node_tree
env = wt.nodes.new("ShaderNodeTexEnvironment")
env.image = sky
# Our u is atan2(z, x) / 2π from +x toward +z; Blender's equirectangular
# has u = 0.5 − atan2(y, x) … computed here by hand for certainty.
coord = wt.nodes.new("ShaderNodeTexCoord")
sep = wt.nodes.new("ShaderNodeSeparateXYZ")
wt.links.new(coord.outputs["Generated"], sep.inputs[0])


def wm(op, a, b=None):
    n = wt.nodes.new("ShaderNodeMath")
    n.operation = op
    for k, x in enumerate([a, b]):
        if x is None:
            continue
        if isinstance(x, (int, float)):
            n.inputs[k].default_value = x
        else:
            wt.links.new(x, n.inputs[k])
    return n.outputs[0]


img = wt.nodes.new("ShaderNodeTexImage")
img.image = sky
img.extension = "REPEAT"
zx = wm("ARCTAN2", wm("MULTIPLY", sep.outputs[1], -1.0), sep.outputs[0])
su = wm("DIVIDE", zx, 2 * math.pi)
sv = wm("SUBTRACT", 1.0, wm("DIVIDE", wm("ARCCOSINE", sep.outputs[2]), math.pi))
sc = wt.nodes.new("ShaderNodeCombineXYZ")
wt.links.new(su, sc.inputs[0])
wt.links.new(sv, sc.inputs[1])
wt.links.new(sc.outputs[0], img.inputs[0])
back = next(n for n in wt.nodes if n.type == "BACKGROUND")
wt.links.new(img.outputs[0], back.inputs[0])
wt.nodes.remove(env)

sun_dir = Vector(turn(np.array(info["sun"], np.float32)).tolist())
light = bpy.data.lights.new("sun", "SUN")
e = np.array(info["sun_light"])
strength = float(e.max())
light.energy = strength
light.color = (e / max(strength, 1e-9)).tolist()
light.angle = 2 * info["sun_radius"]
sun = bpy.data.objects.new("sun", light)
sun.rotation_mode = "QUATERNION"
sun.rotation_quaternion = sun_dir.to_track_quat("Z", "Y")
if strength > 0:
    S.collection.objects.link(sun)

# The glowing blocks: spheres of light of the engine's intensity (I at one
# block: radiant power 4π·π·I for Blender's point lamps).
lamps = np.fromfile(folder / "lights.f32", np.float32).reshape(-1, 6)
for x in lamps:
    if np.linalg.norm(x[:3] - eye) > 200:
        continue
    l = bpy.data.lights.new("lamp", "POINT")
    m = float(x[3:].max())
    l.energy = 4 * math.pi * math.pi * m
    l.color = (x[3:] / max(m, 1e-9)).tolist()
    l.shadow_soft_size = 0.25
    o = bpy.data.objects.new("lamp", l)
    o.location = turn(x[:3] - eye).tolist()
    S.collection.objects.link(o)

cam = bpy.data.cameras.new("eye")
cam.sensor_fit = "VERTICAL"
cam.angle = info["fov_y"]
cam.clip_start, cam.clip_end = 0.02, 30000
c = bpy.data.objects.new("eye", cam)
r, up, f = (Vector(turn(np.array(info[k], np.float32)).tolist()) for k in ("right", "up", "forward"))
c.matrix_world = Matrix(((r.x, up.x, -f.x, 0), (r.y, up.y, -f.y, 0), (r.z, up.z, -f.z, 0), (0, 0, 0, 1)))
S.collection.objects.link(c)
S.camera = c

S.render.engine = "CYCLES"
try:
    prefs = bpy.context.preferences.addons["cycles"].preferences
    prefs.compute_device_type = "METAL"
    prefs.get_devices()
    for d in prefs.devices:
        d.use = d.type == "METAL"
    S.cycles.device = "GPU"
except Exception as err:
    print("on the processor:", err)
C = S.cycles
C.samples = samples
C.use_adaptive_sampling = False
C.use_denoising = "denoise" in args
C.max_bounces = C.diffuse_bounces = C.glossy_bounces = C.transmission_bounces = 16
C.transparent_max_bounces = 64
C.sample_clamp_direct = C.sample_clamp_indirect = 0
C.caustics_reflective = C.caustics_refractive = True
C.pixel_filter_type = "GAUSSIAN"
C.filter_width = 1.5
S.render.resolution_x, S.render.resolution_y = int(info["width"] * scale), int(info["height"] * scale)
S.render.image_settings.file_format = "OPEN_EXR"
S.render.image_settings.color_depth = "32"
S.render.filepath = str(folder / "reference.exr")
S.view_settings.view_transform = "Raw"
t = time.time()
bpy.ops.render.render(write_still=True)
img = bpy.data.images.load(str(folder / "reference.exr"))
W, H = img.size
a = np.empty(W * H * 4, np.float32)
img.pixels.foreach_get(a)
a.reshape(H, W, 4)[::-1, :, :3].astype(np.float32).tofile(folder / "reference.f32")
print(f"REFERENCE {folder.name}: {W} x {H}, {samples} samples, {F} faces, {time.time() - t:.0f} s, mean {a.reshape(-1, 4)[:, :3].mean(0)}")
