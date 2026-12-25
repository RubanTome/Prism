"""Builds the 3D objects of Prism, bakes their light, and writes src/lib/scene.

    blender --background --factory-startup --python models/scene.py [-- --quick]

It also saves models/scene.blend, only to look at the objects in Blender: the
interface is made from this script, not from that file.

Everything is in millimetres: x goes to the right, y away from the viewer, z
up. The front of the PC is on the right, its side window faces the viewer.
The lights are grouped by device. For each group Cycles bakes how the light of
its first, middle and last LEDs reaches every surface, so the interface can
show any colours with real shadows and bounces, for free.
"""

import colorsys
import gzip
import json
import math
import struct
import sys
from pathlib import Path

import bmesh
import bpy
import numpy as np
from mathutils import Vector

QUICK = "--quick" in sys.argv
OUT = Path(__file__).resolve().parent.parent / "src" / "lib" / "scene"
UNIT = 0.01  # Blender units per millimetre

# Rows of the light textures. Keep them in step with scene.ts.
ROWS = {"motherboard": 0, "cooler": 1, "memory": 2, "gpu": 3, "fan0": 4, "fan1": 5, "fan2": 6, "keyboard": 7, "mousepad": 8, "monitor": 9}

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
GLASS = (0.012, 0.014, 0.018, 0.9)
CAP = (0.03, 0.034, 0.044, 0.3)
CLOTH = (0.022, 0.025, 0.032, 0.08)
GROUND = (0.09, 0.10, 0.125, 0.0)


class Mesh:
    def __init__(self):
        self.points, self.faces, self.colors, self.u, self.parts = [], [], [], [], []

    def add(self, points, faces, color, u=None):
        start = len(self.points)
        self.points += points
        self.u += u if u else [0.0] * len(points)
        for face in faces:
            self.faces.append([start + i for i in face])
            self.colors.append(color)
            self.parts.append(part)


class Model:
    """One object that turns on its own: what is solid, what shines, and its place."""

    def __init__(self, ground, middle):
        # Centre, half width, half depth and height of the ground around it
        self.ground, self.middle = ground, middle
        self.body, self.lights = Mesh(), {}
        self.panes, self.screen, self.boxes = [], [], {}


models: dict[str, Model] = {}
model: Model
part = ""


def begin(name, ground, middle):
    global model
    model = models[name] = Model(ground, middle)


def named(name):
    """The name in Blender of what is built next."""
    global part
    part = name


def light(row):
    return model.lights.setdefault(row, Mesh())


def box(color, x, y, z, bevel=1.0, mesh=None, u=None):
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
    (mesh or model.body).add(points, faces, color, [u(p) for p in points] if u else None)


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


def lathe(color, at, profile, steps=32, mesh=None, along=False):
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
    (mesh or model.body).add(points, faces, color, u)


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
    model.body.add(points, faces, color)


def prism(at, radius, thick=0.16):
    """The logo: the outline of a triangle."""
    points = []
    for r in (radius, radius * (1 - 2 * thick)):
        for i in range(3):
            a = i / 3 * math.tau
            points.append(at(r * math.sin(a), r * math.cos(a), 0))
    model.body.add(points, [[i, (i + 1) % 3, 3 + (i + 1) % 3, 3 + i] for i in range(3)], LOGO)


def fan(at, size, depth=25, row=None, blades=9, frame=INSIDE, square=True):
    """A fan whose front is at height 0 and whose body goes down to -depth."""
    half, hole, steps = size / 2, size / 2 - 5, 40
    if row:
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
        model.body.add(points, faces, frame)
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
        model.body.add(points, faces, BLADE)
    if row:
        ring = [(hole + 1.5, -1), (hole + 1.5, 1.6), (hole + 2.5, 2.4), (hole + 7, 2.4), (hole + 8, 1.6), (hole + 8, -1)]
        lathe(DARK, at, ring, 48, light(row), along=True)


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
    box(SHROUD, (-50, 30), (28, 39), (98, 146), 3)
    prism(side(-10, 27.8, 119), 12)
    box(SHROUD, (-160, -60), (31, 39), (112, 134), 2)
    box(STEEL, (-150, -58), (32, 39), (98, 104), 0.8)
    for x in range(-196, -168, 9):
        box(DARK, (x, x + 6), (32, 39), (97, 103), 0.6)
    for x in (-34, -23, -12, -1):
        box(DARK, (x - 4, x + 4), (32, 39), (218, 366), 0.8)
        box(GOLD, (x - 1, x + 1), (29, 33), (228, 356), 0.3)
    box(DARK, (20, 34), (22, 39), (262, 326), 1)
    # The LED strip on the port cover, from top to bottom
    box(DARK, (-193, -185), (1.5, 6), (220, 376), 0.8, light("motherboard"), lambda p: (376 - p[2]) / 156)
    prism(side(-175.5, 3.6, 366), 6)

    for i in range(7):
        z = 267 + i * 9
        tube(CABLE, [(27, 24, z), (27, 4, z), (46, 4, z + 2), (52, 47, z + 4)], 3.1, 6, 9)


def cooler():
    lathe(DARK, side(-95, 39, 290), [(46, 0), (46, 8), (41, 10), (40, 12)], 40)
    lathe(SHROUD, side(-95, 39, 290), [(40, 10), (40, 47), (38.6, 48.6), (37.5, 48.6), (37.5, 46)], 40)
    lathe(DARK, side(-95, -8.4, 290), [(0, 0), (30.5, 0), (30.5, 1.6)], 40)
    ring = [(30.5, -1), (30.5, 1.4), (31.4, 2.2), (36.6, 2.2), (37.5, 1.4), (37.5, -1)]
    lathe(DARK, side(-95, -8.4, 290), ring, 48, light("cooler"), along=True)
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
        box(DARK, (x - 3.4, x + 3.4), (-8, 1), (225, 359), 1.6, light("memory"), lambda p, s=s: (s + (359 - p[2]) / 134) / 4)


def graphics():
    """Lies flat like in most PCs: its fans look down and its edge faces the window."""
    box(SHROUD, (-206, 62), (-95, 30), (160, 201), 5)
    box(STEEL, (-206, 60), (-93, 30), (201, 206), 1.5)
    box(DARK, (-120, -30), (-60, 0), (205.4, 206.6), 0.4)
    for x in (-206, 52):
        box(STEEL, (x - 0.5, x + 10.5), (-96.5, -20), (164, 197), 2)
    for x in (-155, -72, 11):
        lathe(DARK, below(x, -33, 160.4), [(0, 0), (40, 0)], 36)
        lathe(STEEL, below(x, -33, 160), [(40, 0), (40, 2), (42, 2), (42, 0)], 40)
        fan(below(x, -33, 152), 84, 9, blades=11, square=False)
    # The edge: its lights, and the place of a small screen
    box(DARK, (-190, 48), (-97.5, -92), (190, 196.5), 1, light("gpu"), lambda p: (p[0] + 190) / 238)
    box(STEEL, (-38, 46), (-96.8, -92), (160.5, 187.5), 1.2)
    box(GLASS, (-36, 44), (-97.4, -92), (162, 186), 0.5)
    prism(side(-172, -95.3, 173), 9)
    for i in range(5):
        box(DARK, (-148 + i * 20, -134 + i * 20), (-95.6, -92), (166, 183), 0.4)
    # Bracket and power cables
    box(STEEL, (-222, -205), (-96, 30), (156, 208), 1)
    box(DARK, (28, 58), (4, 22), (205, 214), 1)
    for i in range(4):
        x = 32 + i * 7
        tube(CABLE, [(x, 13, 212), (x, 13, 236), (x + 2, 26, 250), (50, 47, 246 + i * 2)], 2.9, 6, 9)


def rounded(wide, tall, radius, steps=6):
    """Points around a rectangle with round corners, turning right from the top."""
    points = []
    for turn, (x, y) in enumerate(((1, 1), (1, -1), (-1, -1), (-1, 1))):
        for i in range(steps + 1):
            a = (turn + i / steps) * math.pi / 2
            points.append((
                x * (wide / 2 - radius) + radius * math.sin(a), y * (tall / 2 - radius) + radius * math.cos(a)
            ))
    return points


def sweep(color, at, size, profile, radius, mesh=None, u=None, cap=(False, False), steps=6):
    """A rounded rectangle whose edge follows a profile of (inset, height)."""
    points, faces = [], []
    n = (steps + 1) * 4
    for inset, h in profile:
        for x, y in rounded(size[0] - 2 * inset, size[1] - 2 * inset, max(0.5, radius - inset), steps):
            points.append(at(x, y, h))
    for k in range(len(profile) - 1):
        for i in range(n):
            j = (i + 1) % n
            faces.append([k * n + i, k * n + j, (k + 1) * n + j, (k + 1) * n + i])
    if cap[0]:
        faces.append(list(range(n)))
    if cap[1]:
        faces.append([(len(profile) - 1) * n + i for i in reversed(range(n))])
    (mesh or model.body).add(points, faces, color, [u(p) for p in points] if u else None)


# An ANSI keyboard in key units; negative widths are gaps.
MAIN = [
    [1, -1, 1, 1, 1, 1, -0.5, 1, 1, 1, 1, -0.5, 1, 1, 1, 1],
    [1] * 13 + [2],
    [1.5] + [1] * 12 + [1.5],
    [1.75] + [1] * 11 + [2.25],
    [2.25] + [1] * 10 + [2.75],
    [1.25, 1.25, 1.25, 6.25, 1.25, 1.25, 1.25, 1.25],
]
NAVIGATION = [[1, 1, 1], [1, 1, 1], [1, 1, 1], [], [-1, 1], [1, 1, 1]]
NUMPAD = [[1, 1, 1, 1]] * 5 + [[2, 1, 1]]
WORDS = [
    ["Esc F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 F11 F12", "Prt Scr Pau", "M1 M2 M3 M4"],
    ["` 1 2 3 4 5 6 7 8 9 0 - = Back", "Ins Hom PgU", "Num / * -"],
    ["Tab Q W E R T Y U I O P [ ] \\", "Del End PgD", "7 8 9 +"],
    ["Caps A S D F G H J K L ; ' Enter", "", "4 5 6 ~"],
    ["Shift Z X C V B N M , . / Shift", "@up", "1 2 3 Ent"],
    ["Ctrl Win Alt ~ Alt Fn Menu Ctrl", "@left @down @right", "0 . Ent"],
]
PITCH = 19.05
glyphs = {}


def glyph(word):
    """The flat mesh of a word, centred, for letters one unit tall."""
    if word not in glyphs:
        curve = bpy.data.curves.new(word, "FONT")
        curve.body, curve.resolution_u = word, 2
        thing = bpy.data.objects.new(word, curve)
        mesh = thing.to_mesh()
        points = [(v.co.x, v.co.y) for v in mesh.vertices]
        faces = [list(f.vertices) for f in mesh.polygons]
        thing.to_mesh_clear()
        bpy.data.objects.remove(thing)
        middle = [(min(p[a] for p in points) + max(p[a] for p in points)) / 2 for a in (0, 1)]
        glyphs[word] = [(x - middle[0], y - middle[1]) for x, y in points], faces
    return glyphs[word]


def keyboard(full):
    units, columns = (22.5, 22) if full else (18.25, 18)
    wide, deep = units * PITCH, 6.25 * PITCH
    named("Keyboard frame")
    flat = above(0, 0, 0)
    sweep(SHELL, flat, (wide + 20, deep + 20), [(3, 2), (0, 5), (0, 17), (1.5, 18.5), (7, 18.5), (8, 17.5), (8, 12)], 9, cap=(True, False))
    box(STEEL, (-wide / 2 - 10.4, -wide / 2 - 9.4), (-deep / 2, deep / 2), (9, 11), 0.3)
    box(STEEL, (wide / 2 + 9.4, wide / 2 + 10.4), (-deep / 2, deep / 2), (9, 11), 0.3)
    for x in (-wide / 2 + 12, wide / 2 - 12):
        for y in (-deep / 2 + 4, deep / 2 - 4):
            lathe(RUBBER, above(x, y, 0), [(0, 0), (8, 0), (8, 4)], 12)
    glow = light("keyboard")
    for row in range(6):
        y = deep / 2 - (row + (0.25 if row else 0) + 0.5) * PITCH
        blocks = [(0, MAIN[row]), (15.25, NAVIGATION[row])] + ([(18.5, NUMPAD[row])] if full else [])
        for (start, keys), words in zip(blocks, WORDS[row]):
            words = iter(words.split())
            left = start
            for key in keys:
                size = abs(key)
                if key > 0:
                    x = -wide / 2 + (left + size / 2) * PITCH
                    # The LEDs are numbered by columns of six.
                    column = min(columns - 1, int((left + size / 2) / units * columns))
                    u = (column * 6 + row + 0.5) / (columns * 6)
                    half = size * PITCH / 2
                    named("Keyboard lights")
                    glow.add([(x - half, y - 9.5, 15), (x + half, y - 9.5, 15), (x + half, y + 9.5, 15), (x - half, y + 9.5, 15)], [[0, 1, 2, 3]], DARK, [u] * 4)
                    named("Keycaps")
                    top = 26.5 + (1.6, 1.2, 0.5, 0, 0.3, 0.8)[row]
                    rings = [(half - 1.1, 8.4, 17), (half - 2.6, 6.9, top - 1), (half - 3.4, 6.1, top)]
                    points = [(x + sx * w, y + sy * d + (0.6 if k else 0), z) for k, (w, d, z) in enumerate(rings) for sx, sy in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
                    faces = [[k * 4 + i, k * 4 + (i + 1) % 4, k * 4 + 4 + (i + 1) % 4, k * 4 + 4 + i] for k in range(2) for i in range(4)]
                    model.body.add(points, faces + [[8, 9, 10, 11]], CAP)
                    named("Keyboard letters")
                    word = next(words)
                    if word.startswith("@"):
                        turn = ("@up", "@right", "@down", "@left").index(word) * math.pi / 2
                        shape = [(0.45 * math.sin(turn + a), 0.45 * math.cos(turn + a)) for a in (0, math.tau / 3, math.tau * 2 / 3)], [[0, 2, 1]]
                    elif word != "~":
                        shape = glyph(word)
                    if word != "~":
                        tall = 7.5 if len(word) == 1 or word[0] == "@" else 5.4 if len(word) == 2 else 4.4
                        glow.add([(x + a * tall, y + 0.6 + b * tall, top + 0.15) for a, b in shape[0]], shape[1], DARK, [u] * len(shape[0]))
                left += size
    model.boxes["keyboardFull" if full else "keyboard"] = [[-wide / 2 - 10.4, -deep / 2 - 10, 0], [wide / 2 + 10.4, deep / 2 + 10, 28.5]]


def mouse(x0, y0, z0):
    named("Mouse")
    # Half width, height and lean of the shell from its front to its back
    n, m = 18, 16

    def shell(t, a):
        wide = 31 * (1 - (2 * t - 1) ** 6 * 0.55) * (1 - 0.13 * math.exp(-((t - 0.45) / 0.2) ** 2))
        round_end = max(0.0, 1 - abs(2 * t - 1) ** 5) ** 0.5
        tall = (19 + 21 * math.sin(math.pi * min(1, t * 0.72 + 0.14)) ** 1.6) * (0.25 + 0.75 * round_end)
        wide *= 0.45 + 0.55 * round_end
        c, s = math.cos(a), math.sin(a)
        return (x0 - wide * math.copysign(abs(c) ** 0.7, c), y0 + 60 - 120 * t, z0 + 1 + tall * abs(s) ** 0.75)

    points = [shell(i / n, k / m * math.pi) for i in range(n + 1) for k in range(m + 1)]
    faces = [[i * (m + 1) + k, i * (m + 1) + k + 1, (i + 1) * (m + 1) + k + 1, (i + 1) * (m + 1) + k] for i in range(n) for k in range(m)]
    faces += [list(range(m + 1)), [n * (m + 1) + k for k in range(m + 1)]]
    model.body.add(points, faces, SHROUD)

    def seam(line, width, color=DARK):
        """A dark line that follows the shell."""
        middle = [Vector(shell(t, a)) + Vector((0, 0, 0.35)) for t, a in line]
        points, faces = [], []
        for i, p in enumerate(middle):
            ahead = (middle[min(i + 1, len(middle) - 1)] - middle[max(i - 1, 0)]).normalized()
            across = ahead.cross(Vector((0, 0, 1))).normalized() * width / 2
            points += [tuple(p - across), tuple(p + across)]
        for i in range(len(middle) - 1):
            faces.append([i * 2, i * 2 + 1, i * 2 + 3, i * 2 + 2])
        model.body.add(points, faces, color)

    up = math.pi / 2
    seam([(0.03 + 0.42 * i / 10, up) for i in range(11)], 1.6)
    seam([(0.45, up - 1.15 + 2.3 * i / 12) for i in range(13)], 1.2)
    seam([(0.13 + 0.17 * i / 5, up) for i in range(6)], 10)
    named("Mouse wheel")
    wheel = shell(0.21, up)
    lathe(RUBBER, front(wheel[0] - 3.5, wheel[1], wheel[2] - 6), [(0, 0), (9, 0), (10, 1), (10, 6), (9, 7), (0, 7)], 24)
    lathe(STEEL, front(wheel[0] - 1, wheel[1], wheel[2] - 6), [(10, 0), (10.4, 0.3), (10.4, 1.7), (10, 2)], 24)
    named("Mouse side buttons")
    for y in (-4, 18):
        box(DARK, (x0 - 29.4, x0 - 24), (y0 + y, y0 + y + 19), (z0 + 20, z0 + 26), 1.5)


def mousepad():
    wide, deep = 330, 270
    named("Mouse mat")
    flat = above(0, 0, 0)
    sweep(DARK, flat, (wide, deep), [(3, 0), (2, 1), (2, 7), (4, 8)], 16, cap=(True, False))
    sweep(CLOTH, flat, (wide, deep), [(4, 8), (5, 8.6)], 16, cap=(False, True))
    named("Mouse mat lights")
    # Two zones: the front half is the first LED, the back half the second.
    sweep(DARK, flat, (wide, deep), [(2.2, 1.5), (0, 2.5), (0, 5.5), (2.2, 6.8), (3.8, 8.2)], 16, light("mousepad"),
          lambda p: 0.5 + max(-0.25, min(0.25, p[1] / 120)))
    named("Mouse mat")
    box(SHROUD, (-46, 46), (deep / 2 - 20, deep / 2 - 1), (7, 13), 2.5)
    prism(above(0, deep / 2 - 12, 13.2), 6)
    mouse(18, -12, 8.6)
    model.boxes["mousepad"] = [[-wide / 2, -deep / 2, 0], [wide / 2, deep / 2, 50]]


def monitor():
    wide, tall, z = 557, 326, 335
    named("Monitor")
    face = side(0, 0, z)
    sweep(SHELL, face, (wide, tall), [(9, -0.6), (8.2, 0), (1, 0), (0, -1), (0, -9)], 7)
    sweep(SHELL, face, (wide, tall), [(4, -9), (4, -16), (16, -24), (70, -42), (90, -46)], 22, cap=(False, True))
    named("Monitor screen")
    model.screen = [(-wide / 2 + 9, 0.4, z - tall / 2 + 9), (wide / 2 - 9, 0.4, z - tall / 2 + 9), (wide / 2 - 9, 0.4, z + tall / 2 - 9), (-wide / 2 + 9, 0.4, z + tall / 2 - 9)]
    named("Monitor lights")

    def around(p):
        return (math.atan2(p[0] / wide, (p[2] - z) / tall) / math.tau) % 1

    # All around, behind the frame: it shines on the wall like a halo.
    sweep(DARK, face, (wide, tall), [(4.5, -9), (-3, -9.8), (-3, -14), (4.5, -15.5)], 8, light("monitor"), around)
    back = lambda r, u, h: (-r, 46 + h, z + 6 + u)  # noqa: E731
    sweep(DARK, back, (118, 172), [(0, -1), (0, 1.4), (5, 1.4), (5, -1)], 58, light("monitor"), around, steps=9)
    named("Monitor stand")
    box(SHROUD, (-36, 36), (45, 56), (296, 384), 5)
    box(STEEL, (-24, 24), (54, 82), (14, 396), 8)
    box(DARK, (-9, 9), (52.5, 60), (70, 150), 3)
    lathe(SHROUD, above(0, 68, 0), [(0, 0), (52, 0), (54, 2), (54, 9), (50, 14), (0, 15)], 40)
    for way in (-1, 1):
        points, faces = [], []
        for k in range(9):
            t = k / 8
            x, y = way * (34 + 150 * t), 52 - 150 * t ** 1.25
            half, top = 17 - 8 * t, 13 - 7 * t
            points += [(x - half * 0.75 * way, y - half * 0.7, 0), (x - half * 0.65 * way, y - half * 0.6, top), (x + half * 0.65 * way, y + half * 0.6, top), (x + half * 0.75 * way, y + half * 0.7, 0)]
        for k in range(8):
            faces += [[k * 4 + i, k * 4 + (i + 1) % 4, k * 4 + 4 + (i + 1) % 4, k * 4 + 4 + i] for i in range(4)]
        model.body.add(points, faces + [[0, 1, 2, 3], [32, 33, 34, 35]], SHROUD)
    named("Monitor")
    box(DARK, (-3, 3), (-0.6, 0.5), (z - tall / 2 + 3, z - tall / 2 + 5), 0.3)
    model.boxes["monitor"] = [[-wide / 2 - 3, -1, z - tall / 2 - 3], [wide / 2 + 3, 46, z + tall / 2 + 3]]
    model.boxes["stand"] = [[-190, -105, 0], [190, 122, 20]]


def build():
    begin("pc", (0, 0, 620, 560, -14), (0, 0, 228))
    for name, make in (("PC case", case), ("Motherboard", board), ("Liquid cooler", cooler), ("Memory", memory), ("Graphics card", graphics)):
        named(name)
        make()
    for i, z in enumerate((340, 212, 84)):
        named(f"Case fan {i + 1}")
        fan(side(125, 20, z), 125, row=f"fan{i}")
    model.panes = [
        ((0, -1, 0), [(-214, -141, 22), (228, -141, 22), (228, -141, 446), (-214, -141, 446)]),
        ((1, 0, 0), [(228, -141, 22), (228, 47, 22), (228, 47, 446), (228, -141, 446)]),
    ]
    model.boxes = {
        "pc": [[-233, -143, -14], [231, 145, 473]],
        "motherboard": [[-212, 0, 210], [-162, 40, 388]],
        "cooler": [[-137, -12, 248], [-53, 38, 332]],
        "memory": [[-40, -10, 222], [5, 36, 362]],
        "gpu": [[-208, -99, 150], [64, 30, 208]],
        "case": [[62, 17, 21], [188, 45, 403]],
    }
    begin("keyboard", (0, 0, 300, 190, 0), (0, 0, 12))
    keyboard(False)
    begin("keyboardFull", (0, 0, 340, 190, 0), (0, 0, 12))
    keyboard(True)
    begin("mousepad", (0, 0, 280, 250, 0), (0, 0, 14))
    mousepad()
    begin("monitor", (0, 20, 420, 330, 0), (0, 40, 245))
    monitor()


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
    # The interface colours the keyboard from left to right by itself.
    if name.endswith("keyboard"):
        for item in layer.data:
            item.color = (1, 1, 1, 1)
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


def soften_ground(pixels):
    """The ground has few pixels: blurring them hides the grain."""
    size = len(pixels)
    part = pixels[int(0.885 * size) + 1:int(0.99 * size), int(0.01 * size) + 1:int(0.24 * size)]
    for _ in range(4):
        padded = np.pad(part, ((1, 1), (1, 1), (0, 0)), "edge")
        part[:] = sum(padded[1 + y:len(part) + 1 + y, 1 + x:part.shape[1] + 1 + x] for y in (-1, 0, 1) for x in (-1, 0, 1)) / 9
    return pixels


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


def triangles_of(faces):
    for face in faces:
        for i in range(1, len(face) - 1):
            yield face[0], face[i], face[i + 1]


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


def prepare(name, one):
    """The object to bake, with its materials, normals and picture coordinates."""
    whole = Mesh()
    whole.add(one.body.points, one.body.faces, None)
    whole.colors = list(one.body.colors)
    first_ground = len(whole.faces)
    x0, y0, half_x, half_y, z = one.ground
    n = 14
    whole.add(
        [(x0 - half_x + 2 * half_x * i / n, y0 - half_y + 2 * half_y * j / n, z) for j in range(n + 1) for i in range(n + 1)],
        [[j * (n + 1) + i, j * (n + 1) + i + 1, (j + 1) * (n + 1) + i + 1, (j + 1) * (n + 1) + i] for j in range(n) for i in range(n)],
        GROUND,
    )
    thing = to_object(name, whole)
    data = thing.data
    assert len(data.polygons) == len(whole.faces), "a face was dropped"
    palette = list(dict.fromkeys(whole.colors))
    for i, color in enumerate(palette):
        data.materials.append(material(f"{name}{i}", color, None))
    for face, color in zip(data.polygons, whole.colors):
        face.material_index = palette.index(color)
        face.use_smooth = True
    activate(thing)
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.mesh.normals_make_consistent(inside=False)
    bpy.ops.uv.smart_project(angle_limit=math.radians(60), island_margin=0.0015 if name == "pc" else 0.003, area_weight=0.3)
    bpy.ops.object.mode_set(mode="OBJECT")
    # The ground gets a corner of its own: it is large but needs few pixels.
    uv = data.uv_layers.active.data
    for i, face in enumerate(data.polygons):
        for loop in face.loop_indices:
            if i >= first_ground:
                p = data.vertices[data.loops[loop].vertex_index].co / UNIT
                uv[loop].uv = (
                    0.01 + (p.x - x0 + half_x) / (2 * half_x) * 0.23, 0.885 + (p.y - y0 + half_y) / (2 * half_y) * 0.105
                )
            else:
                uv[loop].uv.y *= 0.87
    data.set_sharp_from_angle(angle=math.radians(50))
    weighted = thing.modifiers.new("normals", "WEIGHTED_NORMAL")
    weighted.keep_sharp = True
    return thing, whole.colors


# Where the picture of the room of each object is: layer, then its corner and size.
ROOMS = {"pc": (0, 0, 0, 1), "keyboard": (1, 0, 0, 0.5), "keyboardFull": (1, 0.5, 0, 0.5), "mousepad": (1, 0, 0.5, 0.5), "monitor": (1, 0.5, 0.5, 0.5)}


def studio():
    """The room: soft light from everywhere, a key light and a cold one behind."""
    world = bpy.data.worlds.new("room")
    bpy.context.scene.world = world
    world.use_nodes = True
    sky = world.node_tree.nodes["Background"].inputs
    sky[0].default_value = (0.8, 0.9, 1, 1)
    for name, place, power, size, tint in (
        ("key", (-300, -900, 900), 420, 500, (1, 0.97, 0.93)),
        ("fill", (900, -500, 500), 160, 500, (0.85, 0.92, 1)),
        ("back", (-500, 900, 700), 260, 500, (0.75, 0.86, 1)),
    ):
        area = bpy.data.lights.new(name, "AREA")
        area.energy, area.size, area.color = power, size * UNIT, tint
        thing = bpy.data.objects.new(name, area)
        thing.location = Vector(place) * UNIT
        thing.rotation_euler = (Vector((0, 0, 235)) - Vector(place)).to_track_quat("-Z", "Y").to_euler()
        bpy.context.collection.objects.link(thing)
    return sky


def gallery(sky):
    """Saves every object, by part, in a file that is pleasant to open."""
    for thing in list(bpy.data.objects):
        if thing.type != "LIGHT":
            bpy.data.objects.remove(thing)
        else:
            thing.hide_render = False
            thing.data.energy *= 4
    sky[1].default_value = 0.25
    paints = {}

    def paint(color, lit):
        if (color, lit) not in paints:
            m = bpy.data.materials.new("Lights" if lit else f"Paint {len(paints) + 1}")
            m.use_nodes = True
            surface = m.node_tree.nodes["Principled BSDF"].inputs
            surface["Base Color"].default_value = (*color[:3], 1)
            surface["Roughness"].default_value = 1 - 0.75 * color[3]
            if lit:
                rainbow = m.node_tree.nodes.new("ShaderNodeVertexColor")
                rainbow.layer_name = "rainbow"
                m.node_tree.links.new(rainbow.outputs["Color"], surface["Emission Color"])
                surface["Emission Strength"].default_value = 3
            elif color is LOGO:
                surface["Emission Color"].default_value = (*color[:3], 1)
                surface["Emission Strength"].default_value = 1
            paints[color, lit] = m
        return paints[color, lit]

    places = {"pc": (0, 0, 14), "monitor": (610, 60, 0), "keyboard": (420, -360, 0), "mousepad": (800, -330, 0), "keyboardFull": (420, -640, 0)}
    titles = {"pc": "PC", "monitor": "Monitor", "keyboard": "Keyboard TKL", "keyboardFull": "Keyboard full size", "mousepad": "Mouse and mat"}
    for name, one in models.items():
        group = bpy.data.collections.new(titles[name])
        bpy.context.scene.collection.children.link(group)
        for mesh, lit in [(one.body, False)] + [(m, True) for m in one.lights.values()]:
            for title in dict.fromkeys(mesh.parts):
                chosen = [i for i, t in enumerate(mesh.parts) if t == title]
                used = sorted({p for i in chosen for p in mesh.faces[i]})
                new = {p: i for i, p in enumerate(used)}
                data = bpy.data.meshes.new(title)
                data.from_pydata([Vector(mesh.points[p]) * UNIT for p in used], [], [[new[p] for p in mesh.faces[i]] for i in chosen])
                colors = list(dict.fromkeys(mesh.colors[i] for i in chosen))
                for color in colors:
                    data.materials.append(paint(color, lit))
                for face, i in zip(data.polygons, chosen):
                    face.material_index = colors.index(mesh.colors[i])
                if lit:
                    layer = data.color_attributes.new("rainbow", "FLOAT_COLOR", "POINT")
                    for i, p in enumerate(used):
                        layer.data[i].color = (*colorsys.hsv_to_rgb(mesh.u[p] % 1, 1, 1), 1)
                else:
                    tidy = bmesh.new()
                    tidy.from_mesh(data)
                    bmesh.ops.recalc_face_normals(tidy, faces=tidy.faces)
                    tidy.to_mesh(data)
                    tidy.free()
                    data.shade_smooth()
                    data.set_sharp_from_angle(angle=math.radians(50))
                thing = bpy.data.objects.new(title + (" lights" if lit and "lights" not in title else ""), data)
                thing.location = Vector(places[name]) * UNIT
                group.objects.link(thing)
        if one.screen:
            data = bpy.data.meshes.new("Screen")
            data.from_pydata([Vector((x, -y, z)) * UNIT for x, y, z in one.screen], [], [[0, 1, 2, 3]])
            data.materials.append(paint(GLASS, False))
            thing = bpy.data.objects.new("Monitor screen", data)
            thing.location = Vector(places[name]) * UNIT
            group.objects.link(thing)
    camera = bpy.data.objects.new("Camera", bpy.data.cameras.new("Camera"))
    camera.location = Vector((900, -1900, 900)) * UNIT
    camera.rotation_euler = (Vector((330, -100, 170)) - Vector((900, -1900, 900))).to_track_quat("-Z", "Y").to_euler()
    bpy.context.scene.collection.objects.link(camera)
    bpy.context.scene.camera = camera
    for screen in bpy.data.screens:
        for area in screen.areas:
            if area.type == "VIEW_3D":
                area.spaces[0].shading.type = "MATERIAL"
                area.spaces[0].region_3d.view_perspective = "CAMERA"
    bpy.context.preferences.filepaths.save_version = 0
    bpy.ops.outliner.orphans_purge(do_recursive=True)
    bpy.ops.wm.save_as_mainfile(filepath=str(Path(__file__).resolve().parent / "scene.blend"))


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    for thing in list(bpy.data.objects):
        bpy.data.objects.remove(thing)
    build()
    if "--blend" in sys.argv:
        return gallery(studio())

    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.max_bounces = 5
    scene.cycles.use_denoising = False
    vertices, order = {}, []
    info = {}

    def put(items):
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
        return [start, len(order) - start]

    things, lamps = {}, {}
    for name, one in models.items():
        thing, colors = prepare(name, one)
        things[name] = thing
        lamps[name] = {row: lamp(f"{name} {row}", mesh) for row, mesh in one.lights.items()}
        everything = list(corners(thing, colors, thing.data.uv_layers.active.name))
        ranges = {
            "body": put(c for c in everything if c[3] is not GROUND),
            "ground": put(c for c in everything if c[3] is GROUND),
            "lights": put(
                (Vector(mesh.points[i]), Vector((0, -1, 0)), (mesh.u[i], (ROWS[row] + 0.5) / 16), DARK)
                for row, mesh in one.lights.items() for triangle in triangles_of(mesh.faces) for i in triangle
            ),
            "glass": put(
                (Vector(quad[k]), Vector(normal), (0, 0), STEEL) for normal, quad in one.panes for k in (0, 1, 2, 0, 2, 3)
            ),
            "screen": put(
                (Vector((p[0], -p[1], p[2])), Vector((0, -1, 0)), ((k in (1, 2)) * 1.0, (k > 1) * 1.0), GLASS)
                for k in ((0, 1, 2, 0, 2, 3) if one.screen else ()) for p in [one.screen[k]]
            ),
        }
        info[name] = {"ranges": ranges, "middle": one.middle, "ground": one.ground, "boxes": one.boxes}
        print(name, len(order) // 3, "triangles so far")
    print(f"{len(vertices)} vertices, {len(order) // 3} triangles")
    raw = b"".join(vertices) + struct.pack(f"<{len(order)}I", *order)
    (OUT / "scene.bin").write_bytes(gzip.compress(raw, 9, mtime=0))

    size, samples = (256, 16) if QUICK else (1024, 400)
    sky = studio()
    rooms = np.zeros((2, size, size, 3), np.float32)
    layers = []
    for thing in bpy.data.objects:
        thing.hide_render = True
    studio_lamps = [o for o in bpy.data.objects if o.type == "LIGHT"]
    for name, thing in things.items():
        thing.hide_render = False
        activate(thing)
        place, x, y, part_size = ROOMS[name]
        own = int(size * part_size)
        sky[1].default_value = 0.45
        for one in studio_lamps:
            one.hide_render = False
        room = bake(own, samples)
        scale = float(np.percentile(room, 99.7))
        rooms[place, int(y * size):int(y * size) + own, int(x * size):int(x * size) + own] = np.sqrt(np.clip(room / scale, 0, 1))
        sky[1].default_value = 0
        for one in studio_lamps:
            one.hide_render = True
        info[name] |= {"room": round(scale, 4), "roomAt": ROOMS[name], "layer": len(layers), "rows": [], "scales": []}
        for row, one in lamps[name].items():
            one.hide_render = False
            glow = soften_ground(bake(size // 2, samples * 10))
            one.hide_render = True
            scale = float(np.percentile(glow, 99.8))
            info[name]["rows"].append(ROWS[row])
            info[name]["scales"].append(round(scale, 4))
            layers.append(np.sqrt(np.clip(glow / scale, 0, 1)))
            print("baked", name, row, round(scale, 3))
        thing.hide_render = True
    save("room", np.concatenate(rooms), 82)
    save("lights", np.concatenate(layers), 90)
    (OUT / "scene.json").write_text(json.dumps({"vertices": len(vertices), "layers": len(layers), "models": info}) + "\n", newline="\n")
    gallery(sky)


main()
