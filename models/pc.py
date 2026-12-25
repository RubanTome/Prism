"""Builds the 3D PC of Prism, bakes its light, and writes src/lib/pc.

    blender --background --factory-startup --python models/pc.py [-- --quick]

Everything is in millimetres: x goes to the front of the case, y away from the
side window, z up. The lights are grouped by device. For each group Cycles
bakes how the light of its first, middle and last LEDs reaches every surface,
so the interface can show any colours with real shadows and bounces, for free.
"""

import json
import math
import struct
import sys
from pathlib import Path

import bpy
import numpy as np
from mathutils import Vector

QUICK = "--quick" in sys.argv
OUT = Path(__file__).resolve().parent.parent / "src" / "lib" / "pc"
UNIT = 0.01  # Blender units per millimetre

# Order of the rows in the light textures. Keep it in step with pc.ts.
GROUPS = ["motherboard", "cooler", "memory", "gpu", "fan0", "fan1", "fan2"]

# Linear colour, then gloss from 0 to 1.
SHELL = (0.075, 0.085, 0.105, 0.55)
INSIDE = (0.05, 0.057, 0.072, 0.35)
DARK = (0.018, 0.02, 0.026, 0.3)
BOARD = (0.028, 0.034, 0.046, 0.35)
STEEL = (0.17, 0.19, 0.225, 0.75)
SHROUD = (0.10, 0.112, 0.138, 0.6)
BLADE = (0.05, 0.056, 0.07, 0.5)
RUBBER = (0.022, 0.024, 0.03, 0.4)
CABLE = (0.14, 0.15, 0.175, 0.15)
GOLD = (0.35, 0.25, 0.09, 0.6)
# A gloss of exactly 1 means that the surface shines by itself.
LOGO = (0.8, 0.86, 1.0, 1.0)
GROUND = (0.09, 0.10, 0.125, 0.0)


class Mesh:
    def __init__(self):
        self.points, self.faces, self.colors, self.u = [], [], [], []

    def add(self, points, faces, color, u=None):
        start = len(self.points)
        self.points += points
        self.u += u if u else [0.0] * len(points)
        for face in faces:
            self.faces.append([start + i for i in face])
            self.colors.append(color)


body, ground = Mesh(), Mesh()
lights = {name: Mesh() for name in GROUPS}


def box(color, x, y, z, bevel=1.0, mesh=body, u=None):
    """A box with chamfered edges. `u` gives the place of a point along the LEDs."""
    b = min(bevel, *((e[1] - e[0]) * 0.45 for e in (x, y, z)))
    ranges = (x, y, z)
    points, index = [], {}
    for corner in range(8):
        side = [(corner >> a) & 1 for a in range(3)]
        for axis in range(3):
            index[corner, axis] = len(points)
            points.append(tuple(
                ranges[a][side[a]] + (0 if a == axis else (b if side[a] == 0 else -b)) for a in range(3)
            ))
    faces = []
    for axis in range(3):
        p, q = 1 << (axis + 1) % 3, 1 << (axis + 2) % 3
        for side in (0, 1 << axis):
            faces.append([index[c, axis] for c in (side, side + p, side + p + q, side + q)])
        # The four edges along this axis
        for s in (0, p, q, p + q):
            a1, a2 = (axis + 1) % 3, (axis + 2) % 3
            low, high = s, s + (1 << axis)
            faces.append([index[low, a1], index[high, a1], index[high, a2], index[low, a2]])
    faces += [[index[c, 0], index[c, 1], index[c, 2]] for c in range(8)]
    mesh.add(points, faces, color, [u(p) for p in points] if u else None)


# A place maps (right, up, out) to the world: which way a round part faces.
def side(x, y, z):
    return lambda r, u, h: (x + r, y - h, z + u)


def below(x, y, z):
    return lambda r, u, h: (x + r, y + u, z - h)


def above(x, y, z):
    return lambda r, u, h: (x + r, y + u, z + h)


def rear(x, y, z):
    return lambda r, u, h: (x - h, y - r, z + u)


def front(x, y, z):
    return lambda r, u, h: (x + h, y + r, z + u)


def lathe(color, at, profile, steps=32, mesh=body, along=False):
    """Turns a profile of (radius, height) around the axis of a place."""
    points, faces, u = [], [], []
    count = steps + 1 if along else steps
    for i in range(count):
        a = i / steps * math.tau
        for r, h in profile:
            points.append(at(r * math.sin(a), r * math.cos(a), h))
            u.append(i / steps)
    n = len(profile)
    for i in range(steps):
        j = (i + 1) % count
        faces += [[i * n + k, i * n + k + 1, j * n + k + 1, j * n + k] for k in range(n - 1)]
    mesh.add(points, faces, color, u)


def tube(color, path, radius, sides=8, steps=12):
    """A round cable along a Bézier curve."""
    a, b, c, d = (Vector(p) for p in path)
    points, faces = [], []
    for i in range(steps + 1):
        t = i / steps
        s = 1 - t
        middle = a * s**3 + b * 3 * s * s * t + c * 3 * s * t * t + d * t**3
        ahead = ((b - a) * s * s + (c - b) * 2 * s * t + (d - c) * t * t).normalized()
        right = ahead.cross(Vector((0.3, 0.2, 1))).normalized()
        up = right.cross(ahead)
        for k in range(sides):
            w = k / sides * math.tau
            points.append(tuple(middle + (right * math.cos(w) + up * math.sin(w)) * radius))
    for i in range(steps):
        for k in range(sides):
            m = (k + 1) % sides
            faces.append([i * sides + k, i * sides + m, (i + 1) * sides + m, (i + 1) * sides + k])
    body.add(points, faces, color)


def prism(at, radius, thick=0.16):
    """The logo: the outline of a triangle."""
    points = []
    for r in (radius, radius * (1 - 2 * thick)):
        for i in range(3):
            a = i / 3 * math.tau
            points.append(at(r * math.sin(a), r * math.cos(a), 0))
    body.add(points, [[i, (i + 1) % 3, 3 + (i + 1) % 3, 3 + i] for i in range(3)], LOGO)


def fan(at, size, depth=25, light=None, blades=9, frame=INSIDE, square=True):
    """A fan whose front is at height 0 and whose body goes down to -depth."""
    half, hole, steps = size / 2, size / 2 - 5, 40
    if light:
        hole = half - 13
    if square:
        points, faces = [], []
        for i in range(steps):
            a = i / steps * math.tau
            x, y = math.sin(a), math.cos(a)
            edge = half / max(abs(x), abs(y))
            # Rounded corners
            edge = min(edge, half * 1.33)
            points += [
                at(x * hole, y * hole, -depth), at(x * hole, y * hole, -1), at(x * (hole + 1), y * (hole + 1), 0),
                at(x * (edge - 1), y * (edge - 1), 0), at(x * edge, y * edge, -1), at(x * edge, y * edge, -depth),
            ]
        for i in range(steps):
            j = (i + 1) % steps
            faces += [[i * 6 + k, i * 6 + k + 1, j * 6 + k + 1, j * 6 + k] for k in range(5)]
        body.add(points, faces, frame)
    hub = size * 0.17
    lathe(SHROUD, at, [(0, -3), (hub - 3, -3), (hub, -6), (hub, -depth + 3)], 24)
    for b in range(blades):
        points, faces = [], []
        n = 4
        for i in range(n + 1):
            t = i / n
            r = hub - 1 + (hole - 1.5 - hub) * t
            turn = b / blades * math.tau + 0.42 * t * t
            wide = (0.62 + 0.12 * t) * math.tau / blades * 1.12
            for k, h in ((-0.5, -6), (0, -10.5), (0.5, -depth + 5)):
                a = turn + k * wide
                points.append(at(r * math.sin(a), r * math.cos(a), h))
        for i in range(n):
            for k in range(2):
                p = i * 3 + k
                faces.append([p, p + 1, p + 4, p + 3])
        body.add(points, faces, BLADE)
    if light:
        ring = [(hole + 1.5, -1), (hole + 1.5, 1.6), (hole + 2.5, 2.4), (hole + 7, 2.4), (hole + 8, 1.6), (hole + 8, -1)]
        lathe(DARK, at, ring, 48, lights[light], along=True)


def slats(color, x, y, z, count, axis, thick):
    """Thin bars spread along an axis: a vent that costs few triangles."""
    ranges = [x, y, z]
    low, high = ranges[axis]
    for i in range(count):
        middle = low + (high - low) * (i + 0.5) / count
        ranges[axis] = (middle - thick / 2, middle + thick / 2)
        box(color, *ranges, bevel=0.6)


def case():
    box(SHELL, (-230, 230), (-142, 142), (0, 22), 3)
    box(SHELL, (-230, 230), (-142, 142), (446, 470), 3)
    box(SHELL, (-230, -222), (-142, 142), (21, 447), 0.5)
    box(SHELL, (-230, -214), (-142, -128), (21, 447), 1.5)
    box(SHELL, (-222, 230), (134, 142), (21, 447), 0.5)
    box(SHELL, (220, 230), (47, 142), (21, 447), 1.5)
    box(INSIDE, (-222, 222), (45, 50), (21, 447), 0.5)
    for x in (-185, 185):
        for y in (-105, 105):
            lathe(RUBBER, above(x, y, -14), [(0, 0), (17, 0), (19, 2), (19, 14)], 20)
    # A thin light line of metal under the glass
    box(STEEL, (-214, 231), (-143, -141), (17, 19), 0.4)
    box(STEEL, (229.5, 231), (-143, 142), (17, 19), 0.4)
    prism(front(230.4, 95, 60), 13)
    slats(DARK, (230, 231.2), (62, 128), (105, 420), 28, 2, 5)

    # Top: vent, power button and ports
    box(DARK, (-200, 205), (-125, -5), (469, 470.6), 0.4)
    slats(SHELL, (-200, 205), (-125, -5), (470, 473), 34, 0, 6)
    lathe(STEEL, above(205, 100, 470), [(8.5, 0), (8.5, 1.6), (7.5, 2.2), (0, 2.2)], 24)
    for x in (120, 145, 168):
        box(DARK, (x, x + 14), (97, 103), (469.5, 470.6), 0.4)

    # Back side: a wide vent
    box(DARK, (-60, 205), (141.5, 142.6), (50, 420), 0.4)
    slats(SHELL, (-60, 205), (142, 145), (50, 420), 30, 2, 7)

    # Rear: exhaust, ports, expansion slots, power supply
    lathe(DARK, rear(-230.6, -58, 300), [(0, 0), (57, 0)], 32)
    for r in (14, 27, 40, 53):
        lathe(STEEL, rear(-231, -58, 300), [(r - 1.3, 0), (r - 1.3, 2), (r + 1.3, 2), (r + 1.3, 0)], 32)
    box(STEEL, (-233.5, -231), (-59.5, -56.5), (246, 354), 0.4)
    box(STEEL, (-233.5, -231), (-112, -4), (298.5, 301.5), 0.4)
    box(STEEL, (-231.5, -229), (4, 42), (236, 388), 0.5)
    for z, h, c in ((246, 14, DARK), (264, 14, BOARD), (282, 20, DARK), (306, 8, DARK), (318, 8, DARK), (331, 16, BOARD), (352, 28, DARK)):
        box(c, (-232.6, -231), (13, 33), (z, z + h), 0.6)
    for i in range(6):
        box(DARK, (-231, -229), (-122 + i * 25, -103 + i * 25), (45, 170), 0.5)
        box(STEEL, (-232, -230.5), (-120 + i * 25, -105 + i * 25), (48, 167), 0.5)
    box(DARK, (-231.5, -229), (56, 134), (36, 190), 0.6)
    lathe(STEEL, rear(-231.4, 95, 88), [(34, 0), (34, 1.5), (36, 1.5), (36, 0)], 28)
    box(INSIDE, (-233, -231), (72, 118), (146, 172), 0.8)


def board():
    box(BOARD, (-212, 38), (39, 44), (92, 392), 0.6)
    # Port cover, heat sinks, slots
    box(SHROUD, (-212, -166), (4, 39), (212, 384), 4)
    slats(STEEL, (-158, -28), (12, 39), (358, 384), 9, 0, 9)
    box(SHROUD, (-158, -28), (24, 39), (356, 386), 2)
    slats(STEEL, (-162, -146), (16, 39), (236, 346), 8, 2, 8)
    box(SHROUD, (-152, 30), (30, 39), (190, 214), 2)
    box(STEEL, (-152, -60), (28.5, 31), (199, 205), 0.6)
    box(SHROUD, (-60, 30), (28, 39), (100, 180), 3)
    box(DARK, (-150, -55), (30, 39), (222, 230), 1)
    for x in (-34, -23, -12, -1):
        box(DARK, (x - 4, x + 4), (32, 39), (218, 366), 0.8)
        box(GOLD, (x - 1, x + 1), (29, 33), (228, 356), 0.3)
    box(DARK, (20, 34), (22, 39), (262, 326), 1)
    # The LED strip on the port cover, from top to bottom
    box(DARK, (-193, -185), (1.5, 6), (220, 376), 0.8, lights["motherboard"], lambda p: (376 - p[2]) / 156)
    prism(side(-175.5, 3.6, 366), 6)

    for i in range(7):
        z = 267 + i * 9
        tube(CABLE, [(27, 24, z), (27, 4, z), (46, 4, z + 2), (52, 47, z + 4)], 3.1, 6, 9)


def cooler():
    lathe(DARK, side(-95, 39, 290), [(46, 0), (46, 8), (41, 10), (40, 12)], 40)
    lathe(SHROUD, side(-95, 39, 290), [(40, 10), (40, 47), (38.6, 48.6), (37.5, 48.6), (37.5, 46)], 40)
    lathe(DARK, side(-95, -8.4, 290), [(0, 0), (30.5, 0), (30.5, 1.6)], 40)
    ring = [(30.5, -1), (30.5, 1.4), (31.4, 2.2), (36.6, 2.2), (37.5, 1.4), (37.5, -1)]
    lathe(DARK, side(-95, -8.4, 290), ring, 48, lights["cooler"], along=True)
    prism(side(-95, -8.7, 287), 16)

    # Radiator under the top of the case, and its fans
    box(DARK, (-170, 207), (-125, -5), (416, 442), 1.5)
    slats(INSIDE, (-166, 200), (-126, -124), (418, 440), 40, 0, 4)
    box(SHROUD, (-206, -170), (-125, -5), (414, 444), 4)
    for x in (-107, 16, 139):
        fan(below(x, -65, 391), 121)
    for x, y in ((-109, -46), (-81, -84)):
        tube(RUBBER, [(x, 14, 322), (x, 0, 392), (-188, y + 14, 350), (-188, y, 416)], 6.5, 10, 18)


def memory():
    for s, x in enumerate((-34, -23, -12, -1)):
        box(STEEL, (x - 3.6, x + 3.6), (0, 34), (224, 360), 1.4)
        box(SHROUD, (x - 4, x + 4), (8, 26), (238, 346), 0.8)
        box(DARK, (x - 3.4, x + 3.4), (-8, 1), (225, 359), 1.6, lights["memory"], lambda p, s=s: (s + (359 - p[2]) / 134) / 4)


def graphics():
    box(SHROUD, (-206, 62), (-92, -44), (42, 172), 5)
    box(STEEL, (-206, 60), (-44, -40), (44, 170), 1)
    # Facets around the fans
    for x0, x1 in ((-206, -196), (52, 62)):
        box(STEEL, (x0 - 0.5, x1 + 0.5), (-93.5, -60), (60, 150), 2)
    for x in (-154, -72, 10):
        lathe(DARK, side(x, -92.4, 99), [(0, 0), (39.5, 0)], 36)
        lathe(STEEL, side(x, -92, 99), [(39.5, 0), (39.5, 2), (41.5, 2), (41.5, 0)], 40)
        fan(side(x, -100, 99), 84, 14, blades=11, square=False)
    box(DARK, (-196, 52), (-95.5, -90), (155, 163), 1, lights["gpu"], lambda p: (p[0] + 196) / 248)
    # Bracket, stand and power cables
    box(STEEL, (-222, -205), (-96, -40), (38, 176), 1)
    box(DARK, (-120, -96), (-84, -50), (21, 43), 1)
    box(DARK, (30, 50), (-84, -50), (21, 43), 1)
    box(DARK, (-20, 26), (-76, -58), (171, 180), 1)
    for i in range(6):
        x = -15 + i * 7.2
        tube(CABLE, [(x, -67, 178), (x, -67, 206), (x + 16, 0, 206), (52, 47, 222 + i * 5)], 2.9, 6, 10)


def build():
    case()
    board()
    cooler()
    memory()
    graphics()
    for i, z in enumerate((340, 212, 84)):
        fan(side(125, 20, z), 125, light=f"fan{i}")
    n = 14
    points = [(-620 + 1240 * i / n, -560 + 1120 * j / n, -14) for j in range(n + 1) for i in range(n + 1)]
    ground.add(points, [[j * (n + 1) + i, j * (n + 1) + i + 1, (j + 1) * (n + 1) + i + 1, (j + 1) * (n + 1) + i] for j in range(n) for i in range(n)], GROUND)


def to_object(name, mesh):
    data = bpy.data.meshes.new(name)
    data.from_pydata([Vector(p) * UNIT for p in mesh.points], [], mesh.faces)
    data.validate()
    thing = bpy.data.objects.new(name, data)
    bpy.context.collection.objects.link(thing)
    return thing


def activate(thing):
    bpy.ops.object.select_all(action="DESELECT")
    thing.select_set(True)
    bpy.context.view_layer.objects.active = thing


def material(name, color, image):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    nodes = m.node_tree.nodes
    nodes.clear()
    out = nodes.new("ShaderNodeOutputMaterial")
    diffuse = nodes.new("ShaderNodeBsdfDiffuse")
    diffuse.inputs["Color"].default_value = (*color[:3], 1)
    m.node_tree.links.new(diffuse.outputs[0], out.inputs[0])
    target = nodes.new("ShaderNodeTexImage")
    target.image = image
    nodes.active = target
    return m


def hats(u):
    """How much a place belongs to the first, middle and last third of the LEDs."""
    far = (abs(u - c) for c in (1 / 6, 1 / 2, 5 / 6))
    return [max(0.0, 1 - 3 * min(d, 1 - d)) for d in far]


def lamp(name, mesh):
    thing = to_object(name, mesh)
    layer = thing.data.color_attributes.new("weights", "FLOAT_COLOR", "POINT")
    for i, u in enumerate(mesh.u):
        layer.data[i].color = (*hats(u), 1)
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    nodes = m.node_tree.nodes
    nodes.clear()
    out = nodes.new("ShaderNodeOutputMaterial")
    glow = nodes.new("ShaderNodeEmission")
    weights = nodes.new("ShaderNodeVertexColor")
    weights.layer_name = "weights"
    m.node_tree.links.new(weights.outputs["Color"], glow.inputs["Color"])
    m.node_tree.links.new(glow.outputs[0], out.inputs[0])
    glow.inputs["Strength"].default_value = 12
    thing.data.materials.append(m)
    return thing


def bake(size, samples):
    scene = bpy.context.scene
    image = bpy.data.images.new("bake", size, size, float_buffer=True, alpha=False)
    image.colorspace_settings.name = "Non-Color"
    for m in bpy.data.materials:
        if m.node_tree and m.node_tree.nodes.active and m.node_tree.nodes.active.type == "TEX_IMAGE":
            m.node_tree.nodes.active.image = image
    scene.cycles.samples = samples
    bpy.ops.object.bake(type="DIFFUSE", pass_filter={"DIRECT", "INDIRECT"}, margin=6, use_clear=True)
    pixels = np.empty(size * size * 4, np.float32)
    image.pixels.foreach_get(pixels)
    bpy.data.images.remove(image)
    return pixels.reshape(size, size, 4)[:, :, :3]


def save(name, pixels, quality):
    """Writes values from 0 to 1 as they are, first row at the bottom."""
    height, width = pixels.shape[:2]
    image = bpy.data.images.new(name, width, height, alpha=False)
    image.colorspace_settings.name = "Non-Color"
    full = np.ones((height, width, 4), np.float32)
    full[:, :, :3] = np.clip(pixels, 0, 1)
    image.pixels.foreach_set(full.ravel())
    image.file_format = "WEBP"
    image.filepath_raw = str(OUT / f"{name}.webp")
    image.save(quality=quality)


def corners(thing, colors, uv_name):
    """Every triangle corner as (position, normal, uv, colour)."""
    data = thing.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh()
    data.calc_loop_triangles()
    uvs = data.uv_layers[uv_name].data
    normals = data.corner_normals
    for triangle in data.loop_triangles:
        for loop in triangle.loops:
            p = data.vertices[data.loops[loop].vertex_index].co / UNIT
            yield p, normals[loop].vector, uvs[loop].uv, colors[triangle.polygon_index]


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    for thing in list(bpy.data.objects):
        bpy.data.objects.remove(thing)
    build()

    whole = Mesh()
    whole.add(body.points, body.faces, None)
    whole.colors = list(body.colors)
    first_ground = len(whole.faces)
    whole.add(ground.points, ground.faces, GROUND)
    thing = to_object("pc", whole)
    data = thing.data
    assert len(data.polygons) == len(whole.faces), "a face was dropped"

    palette = list(dict.fromkeys(whole.colors))
    for i, color in enumerate(palette):
        data.materials.append(material(f"m{i}", color, None))
    for face, color in zip(data.polygons, whole.colors):
        face.material_index = palette.index(color)
        face.use_smooth = True
    activate(thing)
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.mesh.normals_make_consistent(inside=False)
    bpy.ops.uv.smart_project(angle_limit=math.radians(60), island_margin=0.0015, area_weight=0.3)
    bpy.ops.object.mode_set(mode="OBJECT")
    # The ground gets a corner of its own: it is large but needs few pixels.
    uv = data.uv_layers.active.data
    for i, face in enumerate(data.polygons):
        for loop in face.loop_indices:
            if i >= first_ground:
                p = data.vertices[data.loops[loop].vertex_index].co / UNIT
                uv[loop].uv = (0.01 + (p.x + 620) / 1240 * 0.23, 0.885 + (p.y + 560) / 1120 * 0.105)
            else:
                uv[loop].uv.y *= 0.87
    data.set_sharp_from_angle(angle=math.radians(50))
    weighted = thing.modifiers.new("normals", "WEIGHTED_NORMAL")
    weighted.keep_sharp = True

    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.max_bounces = 5
    scene.cycles.use_denoising = False
    lamps = [lamp(name, lights[name]) for name in GROUPS]
    colors = whole.colors
    vertices, order, ranges = {}, [], {}

    def put(kind, items):
        start = len(order)
        for p, n, t, c in items:
            key = struct.pack(
                "<4h4b2H4B",
                *(round(v * 40) for v in p), 0,
                *(round(max(-1, min(1, v)) * 127) for v in n), 0,
                *(round(min(1, max(0, v)) * 65535) for v in t),
                *(round(min(1, max(0, v)) ** 0.5 * 255) for v in c[:3]), round(c[3] * 255),
            )
            order.append(vertices.setdefault(key, len(vertices)))
        ranges[kind] = [start, len(order) - start]

    everything = list(corners(thing, colors, data.uv_layers.active.name))
    put("body", (c for c in everything if c[3] is not GROUND))
    put("ground", (c for c in everything if c[3] is GROUND))
    lit = []
    for row, mesh in enumerate(lights.values()):
        for face in mesh.faces:
            for corner in ([0, 1, 2], [0, 2, 3])[: len(face) - 2]:
                for k in corner:
                    i = face[k]
                    lit.append((Vector(mesh.points[i]), Vector((0, -1, 0)), (mesh.u[i], (row + 0.5) / 8), DARK))
    put("lights", lit)
    panes = []
    for normal, quad in (
        ((0, -1, 0), [(-214, -141, 22), (228, -141, 22), (228, -141, 446), (-214, -141, 446)]),
        ((1, 0, 0), [(228, -141, 22), (228, 47, 22), (228, 47, 446), (228, -141, 446)]),
    ):
        for k in (0, 1, 2, 0, 2, 3):
            panes.append((Vector(quad[k]), Vector(normal), ((k in (1, 2)) * 1.0, (k > 1) * 1.0), STEEL))
    put("glass", panes)
    print(f"{len(vertices)} vertices, {len(order) // 3} triangles")
    assert len(vertices) < 65536
    (OUT / "pc.bin").write_bytes(b"".join(vertices) + struct.pack(f"<{len(order)}H", *order))

    size, samples = (256, 16) if QUICK else (1024, 400)
    # The room: soft light from everywhere, a key light and a cold one behind.
    world = bpy.data.worlds.new("room")
    scene.world = world
    world.use_nodes = True
    sky = world.node_tree.nodes["Background"].inputs
    sky[0].default_value = (0.8, 0.9, 1, 1)
    sky[1].default_value = 0.45
    for name, place, power, size_mm, tint in (
        ("key", (-300, -900, 900), 420, 500, (1, 0.97, 0.93)),
        ("fill", (900, -500, 500), 160, 500, (0.85, 0.92, 1)),
        ("back", (-500, 900, 700), 260, 500, (0.75, 0.86, 1)),
    ):
        area = bpy.data.lights.new(name, "AREA")
        area.energy, area.size, area.color = power, size_mm * UNIT, tint
        lamp_object = bpy.data.objects.new(name, area)
        lamp_object.location = Vector(place) * UNIT
        lamp_object.rotation_euler = (Vector((0, 0, 235)) - Vector(place)).to_track_quat("-Z", "Y").to_euler()
        bpy.context.collection.objects.link(lamp_object)
    for one in lamps:
        one.hide_render = True
    activate(thing)
    room = bake(size, samples)
    room_scale = float(np.percentile(room, 99.7))
    save("room", np.sqrt(np.clip(room / room_scale, 0, 1)), 82)

    sky[1].default_value = 0
    for other in bpy.data.objects:
        if other.type == "LIGHT":
            other.hide_render = True
    small = size // 2
    rows, scales = [], []
    for one in lamps:
        one.hide_render = False
        light = bake(small, samples * 10)
        one.hide_render = True
        scale = float(np.percentile(light, 99.8))
        scales.append(round(scale, 4))
        rows.append(np.sqrt(np.clip(light / scale, 0, 1)))
        print("baked", one.name, scale)
    save("lights", np.concatenate(rows), 90)

    def bounds(*names):
        points = [p for name in names for p in lights[name].points]
        return [[min(p[a] for p in points) for a in range(3)], [max(p[a] for p in points) for a in range(3)]]

    boxes = {
        "motherboard": [[-212, 0, 186], [-162, 40, 388]],
        "cooler": [[-137, -12, 248], [-53, 38, 332]],
        "memory": [[-40, -10, 222], [5, 36, 362]],
        "gpu": [[-208, -102, 40], [64, -40, 174]],
        "case": [[62, 17, 21], [188, 45, 403]],
    }
    (OUT / "pc.json").write_text(json.dumps({
        "vertices": len(vertices), "ranges": ranges, "room": round(room_scale, 4), "lights": scales, "boxes": boxes,
    }) + "\n")
    if "--blend" in sys.argv:
        bpy.ops.wm.save_as_mainfile(filepath=str(OUT / "pc.blend"))


main()
