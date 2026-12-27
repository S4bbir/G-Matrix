"""Models and renders the laptop pictures of the Home page. All of it is made here: no ASUS photo, logo or wallpaper.

blender -b --factory-startup -P art/laptops.py -- <output folder> [family ...] [--quick]

Writes <family>.png, <family>-light.png (where the light of the keys and the light bar falls) and
<family>.json (where the keys and the light bar are, as parts of the picture). Sizes are in centimetres.
"""
import json, math, os, random, sys
import bmesh, bpy
import numpy as np
from bpy_extras.object_utils import world_to_camera_view
from mathutils import Matrix, Vector

ARGS = sys.argv[sys.argv.index("--") + 1:]
OUT, QUICK = os.path.abspath(ARGS[0]), "--quick" in ARGS
WIDE, HIGH = 1000, 860

# w, d, h: the base. lid: height of the lid. tone: body, keys. pitch: distance between keys.
FAMILIES = {
    "strix": dict(w=35.4, d=26.4, h=2.3, lid=23.5, chin=1.9, bezel=.55, radius=.5, body=(.105, .105, .11), rough=.42, key=(.018, .018, .02), pitch=1.83,
                  side=1, numpad=0, hot="QWERASDF", extra=5, pad=(12.6, 7.6, 0), digits=1, bar=1, hinge="blocks", arrows="full"),
    "tuf": dict(w=35.4, d=25.1, h=2.25, lid=23.0, chin=2.1, bezel=.75, radius=.7, body=(.034, .036, .042), rough=.5, key=(.012, .012, .014), pitch=1.66,
                side=0, numpad=1, hot="WASD", extra=4, pad=(13.0, 7.7, -2.2), digits=0, bar=0, hinge="notch", arrows="full"),
    "zephyrus": dict(w=35.4, d=24.6, h=1.5, lid=23.6, chin=1.25, bezel=.5, radius=1.0, body=(.092, .087, .094), rough=.36, key=(.016, .016, .018), pitch=1.82,
                     side=0, numpad=0, hot="", extra=4, pad=(15.6, 9.6, 0), digits=0, bar=0, hinge="bar", arrows="half", speakers=1),
    "flow": dict(w=30.0, d=20.8, h=.62, lid=20.6, chin=1.0, bezel=1.0, radius=.6, body=(.02, .02, .023), rough=.6, key=(.03, .03, .034), pitch=1.83,
                 side=0, numpad=0, hot="", extra=0, pad=(13.0, 7.2, 0), digits=0, bar=0, hinge="tablet", arrows="half"),
    "proart": dict(w=35.5, d=24.7, h=1.5, lid=23.7, chin=1.2, bezel=.5, radius=.55, body=(.013, .013, .014), rough=.55, key=(.02, .02, .022), pitch=1.82,
                   side=0, numpad=0, hot="", extra=0, pad=(15.4, 9.8, 0), digits=0, bar=0, hinge="bar", arrows="half", dial=1, speakers=1),
    "zenbook": dict(w=31.2, d=22.0, h=1.4, lid=21.4, chin=1.35, bezel=.45, radius=1.2, body=(.021, .036, .074), rough=.36, key=(.012, .02, .04), pitch=1.88,
                    side=0, numpad=0, hot="", extra=0, pad=(13.0, 7.9, 0), digits=1, bar=0, hinge="bar", arrows="half"),
    "vivobook": dict(w=35.9, d=23.2, h=1.7, lid=22.4, chin=1.6, bezel=.7, radius=1.2, body=(.42, .43, .45), rough=.34, key=(.36, .37, .39), pitch=1.68,
                     side=0, numpad=1, hot="", extra=0, pad=(13.0, 8.0, -2.0), digits=0, bar=0, hinge="bar", arrows="half"),
}


# ---- materials
class Mats:
    """`dark` is what a material becomes when only the laptop's own lights are on."""
    glows = []

    @staticmethod
    def make(name, color, rough=.5, metal=0.0, glow=0.0, grain=0.0, coat=0.0, shine=.5):
        m = bpy.data.materials.new(name)
        m.use_nodes = True
        b = m.node_tree.nodes["Principled BSDF"]
        b.inputs["Base Color"].default_value = (*color, 1)
        b.inputs["Roughness"].default_value = rough
        b.inputs["Metallic"].default_value = metal
        b.inputs["Coat Weight"].default_value = coat
        b.inputs["Specular IOR Level"].default_value = shine
        if grain:
            n = m.node_tree.nodes.new("ShaderNodeTexNoise")
            c = m.node_tree.nodes.new("ShaderNodeTexCoord")
            u = m.node_tree.nodes.new("ShaderNodeBump")
            n.inputs["Scale"].default_value = 18
            u.inputs["Strength"].default_value = grain
            u.inputs["Distance"].default_value = .02
            m.node_tree.links.new(c.outputs["Object"], n.inputs["Vector"])
            m.node_tree.links.new(n.outputs["Fac"], u.inputs["Height"])
            m.node_tree.links.new(u.outputs["Normal"], b.inputs["Normal"])
        if glow:
            b.inputs["Emission Color"].default_value = (1, 1, 1, 1)
            Mats.glows.append((b, glow))
        return m


# ---- shapes
def finish(bm, name, mat, bevel=0.0, steps=3, matrix=None):
    me = bpy.data.meshes.new(name)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bm.to_mesh(me)
    bm.free()
    o = bpy.data.objects.new(name, me)
    bpy.context.collection.objects.link(o)
    me.materials.append(mat)
    if bevel:
        b = o.modifiers.new("bevel", "BEVEL")
        b.width, b.segments, b.limit_method, b.angle_limit = bevel, steps, "ANGLE", math.radians(40)
        for f in me.polygons:
            f.use_smooth = True
        o.modifiers.new("normals", "WEIGHTED_NORMAL")
    if matrix:
        o.matrix_world = matrix
    return o


def outline(x0, y0, x1, y1, radius=0.0, steps=8):
    if radius <= 0:
        return [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
    out = []
    for cx, cy, a in [(x1 - radius, y1 - radius, 0), (x0 + radius, y1 - radius, 90), (x0 + radius, y0 + radius, 180), (x1 - radius, y0 + radius, 270)]:
        for i in range(steps + 1):
            t = math.radians(a + 90 * i / steps)
            out.append((cx + radius * math.cos(t), cy + radius * math.sin(t)))
    return out


def solid(points, z0, z1, name, mat, bevel=0.0, taper=0.0, upright=False, matrix=None, steps=3):
    """An outline made thick, from z0 to z1. `upright` stands it up: the outline is x and z, the thickness y."""
    cx, cy = sum(p[0] for p in points) / len(points), sum(p[1] for p in points) / len(points)
    bm = bmesh.new()
    at = (lambda x, y, z: (x, z, y)) if upright else (lambda x, y, z: (x, y, z))
    low = [bm.verts.new(at(x, y, z0)) for x, y in points]
    high = [bm.verts.new(at(x - taper * (1 if x > cx else -1), y - taper * (1 if y > cy else -1), z1)) for x, y in points]
    bm.faces.new(low)
    bm.faces.new(high)
    for i in range(len(points)):
        j = (i + 1) % len(points)
        bm.faces.new((low[i], low[j], high[j], high[i]))
    return finish(bm, name, mat, bevel, steps, matrix)


def flat(shapes, z, name, mat, upright=False, matrix=None):
    """Many thin shapes lying on a surface."""
    bm = bmesh.new()
    for s in shapes:
        bm.faces.new([bm.verts.new((x, z, y) if upright else (x, y, z)) for x, y in s])
    o = finish(bm, name, mat, matrix=matrix)
    for p in o.data.polygons:
        if (p.normal.z < 0) != upright and not upright:
            p.flip()
    return o


def write(words, x, y, z, size, mat, matrix=None):
    c = bpy.data.curves.new(words, "FONT")
    c.body, c.size, c.align_x, c.align_y = words, size, "CENTER", "CENTER"
    o = bpy.data.objects.new(words, c)
    o.location = (x, y, z)
    bpy.context.collection.objects.link(o)
    c.materials.append(mat)
    return o


def cut(target, tool):
    b = target.modifiers.new("cut", "BOOLEAN")
    b.operation, b.object, b.solver = "DIFFERENCE", tool, "EXACT"
    target.modifiers.move(len(target.modifiers) - 1, 0)
    tool.hide_render = True


# ---- screens
def wallpaper(family, ratio):
    """A picture of our own for each screen."""
    w, h = 960, int(960 / ratio)
    y, x = np.mgrid[0:h, 0:w].astype(float)
    x, y = x / w, y / h  # y goes up
    c = lambda s: np.array([int(s[i:i + 2], 16) / 255 for i in (0, 2, 4)])
    fade = lambda a, b, t: c(a) * (1 - np.clip(t, 0, 1)[..., None]) + c(b) * np.clip(t, 0, 1)[..., None]

    def light(img, mask, color, k=1.0):
        return img + c(color) * (np.clip(mask, 0, 1) * k)[..., None]

    soft = lambda d, r: np.exp(-(d / r) ** 2)
    if family == "strix":
        img = fade("0a0818", "2a0720", x * .7 + y * .3)
        img = light(img, soft(np.hypot(x - .72, (y - .45) * .6), .32), "e01848", .75)
        img = light(img, soft(np.hypot(x - .2, (y - .7) * .6), .34), "3a22d8", .7)
        for i, (at, wide, tint) in enumerate([(.30, .055, "4a38ff"), (.42, .055, "a828d8"), (.54, .055, "ff2860"), (.655, .03, "ff6a50"), (.72, .012, "ff9a80")]):
            d = x - (at + (y - .5) * .30)
            inside = (np.abs(d) < wide / 1.25) & (np.abs(y - .5) < .27)
            img = np.where(inside[..., None], fade("08060e", tint, .45 + .9 * (y - .1)), img)
            img = light(img, soft(np.maximum(np.abs(d) - wide / 1.25, 0), .02) * (np.abs(y - .5) < .27) * ~inside, tint, .35)
        img = light(img, soft(y - .1, .004) * (np.abs(x - .5) < .36), "ff2850", .7)
    elif family == "tuf":
        img = fade("0c0f12", "2b2a24", y)
        img = light(img, soft(np.hypot(x - .5, (y - .5) * .62), .30), "e0701c", .55)
        for r, k in [(.21, 1.0), (.27, .45), (.33, .22), (.40, .1)]:
            ax, ay = np.abs(x - .5) * ratio, np.abs(y - .5)
            hexagon = np.maximum(ax * .866 + ay * .5, ay)
            img = light(img, soft(hexagon - r * 1.15, .006 if k < 1 else .013), "ff9a3c", k)
        img = light(img, ((x * ratio + y) * 26 % 1 < .06) * (y < .2), "ffffff", .05)
    elif family == "zephyrus":
        img = fade("0c0b1c", "1d1030", y)
        for i in range(26):
            line = .5 + .26 * np.sin(x * 4.2 + i * .11) * np.cos(x * 1.7 + i * .05) + (i - 13) * .013
            img = light(img, soft(y - line, .0035 + .0004 * i), ["7a5cff", "c050ff", "40c8ff"][i % 3], .34 + .3 * (i % 5 == 0))
        img = light(img, soft(np.hypot(x - .65, y - .55), .35), "6a30c0", .4)
    elif family == "flow":
        img = fade("04141a", "0c0a20", x)
        img = light(img, soft(np.hypot(x - .2, y - .3), .4), "0090a0", .6)
        img = light(img, soft(np.hypot(x - .85, y - .75), .4), "b02890", .55)
        for i in range(9):
            d = np.abs(np.hypot((x - 1.02) * ratio, y + .05) - (.45 + i * .13))
            img = light(img, soft(d, .008), "9ff0ff" if i % 2 else "ff80d8", .5 - i * .035)
    elif family == "proart":
        img = fade("0c0c10", "1a1920", y)
        turn = np.degrees(np.arctan2(y + .12, (x - .5) * ratio))
        far = np.hypot((x - .5) * ratio, y + .12)
        for i, tint in enumerate(["8a4dff", "2e8cff", "24c0b0", "6ad06a", "ffc23c", "ff7a36", "ff3f68"]):
            d = turn - (30 + i * 20)
            leaf = np.clip((11.5 * np.sin(np.clip((far - .18) / .78, 0, 1) * math.pi) ** .55 - np.abs(d)) * 1.6, 0, 1)
            img = img * (1 - leaf[..., None] * .92) + fade("101014", tint, .25 + .6 * far + d * .025) * leaf[..., None] * .92
    elif family == "zenbook":
        img = fade("2a5a94", "a8d0e8", y)
        for i in range(7):
            line = .16 + i * .075 + .07 * np.sin(x * 3.1 + i * .75) + .10 * (x - .5) * (1 if i % 2 else -1)
            img = np.where((y < line)[..., None], img * .72 + c(["f0c890", "8fb8d8", "e8a878"][i % 3]) * .30 * soft(y - line, .12)[..., None] + c("0c2450") * .20, img)
        img = light(img, soft(np.hypot((x - .68) * ratio, y - .72), .055) > .5, "ffe2b8", .85)
    else:
        img = fade("e8edf6", "b8cdf4", y)
        for i, tint in enumerate(["ffb84a", "ff7a59", "f0508c", "8a5cf0", "3f7cf0"]):
            mid = .30 + i * .085 + .16 * np.sin(x * 3.4 + .5 + i * .16)
            inside = np.abs(y - mid) < .052 + .02 * np.sin(x * 5 + i)
            img = np.where(inside[..., None], fade(tint, "ffffff", (y - mid) * 5 + .12), img)
    rgba = np.dstack([np.clip(img, 0, 1), np.ones((h, w))]).astype(np.float32)
    im = bpy.data.images.new("screen", w, h)
    im.pixels.foreach_set(rgba.ravel())
    im.pack()
    return im


# ---- keyboard
def rows(f):
    """Keys as (left, width, bottom, height, name), in key widths from the lower left."""
    fn = ["Esc"] + [f"F{i}" for i in range(1, 13)] + ["Prt", "Del"]
    table = [
        [(1, n) for n in fn],
        [(1, n) for n in "`1234567890-="] + [(2, "Back")],
        [(1.5, "Tab")] + [(1, n) for n in "QWERTYUIOP[]"] + [(1.5, "\\")],
        [(1.75, "Caps")] + [(1, n) for n in "ASDFGHJKL;'"] + [(2.25, "Enter")],
        [(2.25, "Shift")] + [(1, n) for n in "ZXCVBNM,./"] + ([(1.75, "Shift"), (1, "^")] if f["arrows"] == "full" else [(2.75, "Shift")]),
        [(1.25, "Ctrl"), (1, "Fn"), (1, "#"), (1.25, "Alt"), (5.5, ""), (1, "Alt"), (1, "Ctrl")],
    ]
    out, y = [], 5.0
    for i, line in enumerate(table):
        high = .62 if i == 0 else 1.0
        x = 0.0
        for w, n in line:
            out.append((x, w, y, high, n))
            x += w
        y -= 1
    low = 0.0
    if f["arrows"] == "full":
        out += [(12, 1, low, 1, "<"), (13, 1, low, 1, "v"), (14, 1, low, 1, ">")]
    else:
        out += [(12, 1, low, .5, "<"), (13, 1, low, .5, "v"), (13, 1, low + .5, .5, "^"), (14, 1, low, .5, ">")]
    if f["side"]:
        out += [(15.25, 1, y, .62 if y == 5 else 1, n) for y, n in zip([5, 4, 3, 2, 1, 0], ["", "+", "II", "<<", ">>", "End"])]
    if f["numpad"]:
        for r, line in enumerate(["....", "N/*-", "789+", "456 ", "123E", "0 . "]):
            for k, n in enumerate(line):
                if n == " ":
                    continue
                w = 2 if n == "0" else 1
                tall = 2 if n in "+E" else 1
                y = 5 - r - (tall - 1)
                out.append((15.2 + k * .93, w * .93, y, .62 if r == 0 else tall, "" if r == 0 else {"N": "Num", "E": "Ent"}.get(n, n)))
    return out


# ---- one laptop
def build(name, f):
    W, D, H, lid = f["w"], f["d"], f["h"], f["lid"]
    body = Mats.make("body", f["body"], f["rough"], .75, grain=.12)
    dim = tuple(v * .45 for v in f["body"])
    trim = Mats.make("trim", tuple(max(v, .008) for v in dim), .5, .4)
    black = Mats.make("black", (.006, .006, .007), .55)
    glass = Mats.make("bezel", (.006, .006, .007), .5, shine=.12)
    well = Mats.make("well", tuple(v * .6 for v in f["key"]), .6)
    cap = Mats.make("key", f["key"], .52)
    pale = f["key"][0] > .2
    ink = Mats.make("ink", (.05, .05, .055) if pale else (.55, .55, .57), .6, glow=5.0)
    leak = Mats.make("leak", well.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value[:3], .6, glow=1.8 if pale else 3.4)
    milk = Mats.make("milk", (.30, .30, .31), .35, glow=.38, coat=.3)

    # Base: a thick slab, narrower below.
    r = f["radius"]
    slab = .38 * H if f["hinge"] != "tablet" else H
    deck = solid(outline(-W / 2, 0, W / 2, D, r), -slab, 0, "deck", body, bevel=min(.14, slab * .3), steps=4)
    if f["hinge"] != "tablet":
        inset = .55 if f["bar"] else .8
        solid(outline(-W / 2 + inset, inset * (1.4 if f["bar"] else 1), W / 2 - inset, D - .5, r), -H, -slab + .05, "belly", trim, bevel=.12, taper=-.35)
        # The notch that opens the lid.
        flat([outline(-2.4, -.004, 2.4, .02)], -.02, "notch", black)
    if f["bar"]:
        for side in (-1, 1):
            foot = [(side * (W / 2 - .7), .5), (side * (W / 2 - 7), .5), (side * (W / 2 - 7.8), 2.2), (side * (W / 2 - .7), 2.2)]
            solid(foot, -H - .35, -H + .1, "foot", black, bevel=.1)
        glow = Mats.make("bar", (.5, .5, .5), .3, glow=4.5)
        solid(outline(-W / 2 + .25, .1, W / 2 - .25, .9, .2), -slab - .42, -slab - .04, "bar", glow, bevel=.08)

    # Keyboard.
    pitch, gap = f["pitch"], .27 if f["hot"] or f["bar"] else .24
    keys = rows(f)
    wide = max(k[0] + k[1] for k in keys) * pitch
    deep = (5 + .62) * pitch
    left = -wide / 2
    hinge_room = {"blocks": 4.0, "notch": 4.0, "bar": 2.0, "tablet": 1.5}[f["hinge"]] + (1.3 if f["extra"] else 0)
    if f["hinge"] == "bar" and not f["extra"]:
        hinge_room = 1.9
    front = D - hinge_room - deep
    m = .22
    tool = solid(outline(left - m, front - m, left + wide + m, front + deep + m, .3), -.22, .5, "tool", well)
    cut(deck, tool)
    solid(outline(left - m - .02, front - m - .02, left + wide + m + .02, front + deep + m + .02, .3), -.30, -.205, "floor", well)
    pads, hot = [], []

    def key(x, y, w, h, n, z=-.2, size=None):
        lit = len(n) == 1 and n in f["hot"]
        solid(outline(x + gap / 2, y + gap / 2, x + w - gap / 2, y + h - gap / 2, .16, 4), z + .06, z + .26, "key", milk if lit else cap, bevel=.05, taper=.045, steps=2)
        pads.append(outline(x + gap / 2 - .055, y + gap / 2 - .055, x + w - gap / 2 + .055, y + h - gap / 2 + .055, .16, 3))
        if n and not lit:
            small = len(n) > 1
            write(n, x + w / 2, y + h / 2, z + .264, size or (min(.44, h * .42) if small else min(.74, h * .6)), ink)

    for x, w, y, h, n in keys:
        key(left + x * pitch, front + y * pitch, w * pitch, h * pitch, n)
    flat(pads, -.196, "leaks", leak)
    pads = []
    if f["extra"]:
        for i in range(f["extra"]):
            x = left + (1.05 + i * 1.02) * pitch
            y = front + deep + .55
            solid(outline(x, y, x + pitch * .92, y + .78, .14, 4), -.02, .10, "extra", cap, bevel=.05, steps=2)
            write(["-", "+", "o", "*", "="][i], x + pitch * .46, y + .39, .104, .5, ink)
        pads = [outline(left + (1.05 + i * 1.02) * pitch - .05, front + deep + .5, left + (1.05 + i * 1.02) * pitch + pitch * .92 + .05, front + deep + 1.38, .14, 3) for i in range(f["extra"])]
        flat(pads, .006, "leaks 2", leak)
    # Power button.
    if f["hinge"] != "tablet" and f["extra"]:
        px, py = left + wide - .9, front + deep + 1.0
        sides = 6 if name == "tuf" else 32
        ring = lambda q: [(px + q * math.cos(2 * math.pi * i / sides), py + q * .82 * math.sin(2 * math.pi * i / sides)) for i in range(sides)]
        solid(ring(.78), -.02, .03, "power ring", milk if name == "tuf" else body, bevel=.02)
        solid(ring(.62), .0, .08, "power", cap, bevel=.04)

    # Touchpad.
    pw, pd, px = f["pad"]
    pd = min(pd, front - m - .75)
    py = (front - m - pd) / 2 - .05
    pad = Mats.make("pad", tuple(v * .8 for v in f["body"]), f["rough"] * .85, .55)
    flat([outline(px - pw / 2 - .07, py - .07, px + pw / 2 + .07, py + pd + .07, .35)], .004, "pad edge", black)
    flat([outline(px - pw / 2, py, px + pw / 2, py + pd, .3)], .008, "pad", pad)
    if f["digits"]:
        lit = Mats.make("digits", (.8, .8, .82), .5)
        b = lit.node_tree.nodes["Principled BSDF"]
        b.inputs["Emission Color"].default_value = (.85, .9, 1, 1)
        lit["own"] = 1.0
        b.inputs["Emission Strength"].default_value = .75
        cols, lines = pw * .74 / 4, pd * .86 / 4
        for r_, line in enumerate(["789/", "456x", "123-", "0.=+"]):
            for c_, n in enumerate(line):
                write(n, px + (c_ - 1.5) * cols, py + pd / 2 + (1.5 - r_) * lines, .012, min(.95, lines * .62), lit)
        thin = [outline(px + (c_ - 1) * cols - .015, py + pd / 2 + (1.5 - r_) * lines - .3, px + (c_ - 1) * cols + .015, py + pd / 2 + (1.5 - r_) * lines + .3) for r_ in range(4) for c_ in range(3)]
        flat(thin, .012, "digit lines", lit)
    if f.get("dial"):
        line = Mats.make("dial", (.16, .16, .17), .4)
        cx, cy = px - pw / 2 + 2.6, py + pd - 2.5
        bm = bmesh.new()
        for q, t in [(1.85, .045), (.75, .035)]:
            n = 72
            a = [bm.verts.new((cx + (q - t) * math.cos(2 * math.pi * i / n), cy + (q - t) * math.sin(2 * math.pi * i / n), .013)) for i in range(n)]
            b = [bm.verts.new((cx + (q + t) * math.cos(2 * math.pi * i / n), cy + (q + t) * math.sin(2 * math.pi * i / n), .013)) for i in range(n)]
            for i in range(n):
                bm.faces.new((a[i], b[i], b[(i + 1) % n], a[(i + 1) % n]))
        finish(bm, "dial", line)

    # Speakers beside the keyboard.
    if f.get("speakers"):
        dots = []
        room = (W - wide) / 2 - m
        for side in (-1, 1):
            mid = side * (wide / 2 + m + room / 2)
            for i in range(-4, 5):
                for j in range(int(deep / .30)):
                    x, y = mid + i * .27, front + .1 + j * .30 + (i % 2) * .15
                    dots.append([(x + .072 * math.cos(math.pi * k / 4), y + .072 * math.sin(math.pi * k / 4)) for k in range(8)])
        flat(dots, .004, "speakers", black)

    # Behind the keyboard.
    hy = D - {"blocks": 2.5, "notch": 2.1, "bar": .45, "tablet": .2}[f["hinge"]]
    slash = lambda x, y, w, h, lean: [(x, y), (x + w, y), (x + w + lean, y + h), (x + lean, y + h)]
    if f["hinge"] == "blocks":
        solid([(-W / 2 + 3, hy - .8), (W / 2 - 3, hy - .8), (W / 2 - 3.5, D - .1), (-W / 2 + 3.5, D - .1)], -.05, .55, "rear", trim, bevel=.12)
        flat([slash(-W / 2 + 7.2 + i * .34, hy - .55, .16, .55, .22) for i in range(9)] + [slash(W / 2 - 10.6 + i * .34, hy - .55, .16, .55, .22) for i in range(9)], .556, "vents", black)
        smoke = Mats.make("smoke", (.10, .10, .11), .18, coat=.6)
        solid([(-W / 2 + 3.1, hy - .86), (-2.0, hy - .86), (-3.0, hy + .5), (-W / 2 + 3.1, hy + .5)], .3, .60, "smoked", smoke, bevel=.08)
        flat([slash(-W / 2 + 7.2 + i * .34, hy - .6, .15, .6, .22) for i in range(9)], .606, "vents 2", black)
        accent = Mats.make("accent", (.36, .55, .02), .4)
        flat([[(W / 2 - 11.3, front - m - .45), (W / 2 - 11.1, front - m - .45), (W / 2 - .9, 1.15), (W / 2 - .9, .98)]], .006, "accent", accent)
    if f["hinge"] == "notch":
        solid([(-W / 2 + 2.6, hy - .5), (W / 2 - 2.6, hy - .5), (W / 2 - 3.6, D - .1), (-W / 2 + 3.6, D - .1)], -.05, .35, "rear", trim, bevel=.12)
        flat([slash(W / 2 - 13.5 + i * .52, front + deep + .55, .2, 1.05, .62) for i in range(15)], .005, "vents", black)
        led = Mats.make("led", (.5, .5, .5), .4)
        flat([outline(-.9 + i * .6, hy - .95, -.72 + i * .6, hy - .88) for i in range(4)], .006, "leds", led)
    if f["hinge"] == "bar":
        solid(outline(-W / 2 + 2.6, D - .75, W / 2 - 2.6, D - .02), -.2, .16, "hinge", trim, bevel=.12)

    # Lid, built upright and leaned back.
    lean = {"tablet": 14}.get(f["hinge"], 9)
    foot = {"blocks": 1.15, "notch": .75, "bar": .12, "tablet": .02}[f["hinge"]]
    M = Matrix.Translation((0, hy, foot)) @ Matrix.Rotation(-math.radians(lean), 4, "X")
    L = W / 2 - (.12 if f["hinge"] == "blocks" else .02)
    thick = {"tablet": 1.25, "blocks": .75, "notch": .8}.get(f["hinge"], .5)
    if f["hinge"] == "notch":
        shape = [(-L, 1.0), (-L + 1.6, 0), (L - 1.6, 0), (L, 1.0), (L, lid - .8), (L - .8, lid), (-L + .8, lid), (-L, lid - .8)]
    elif f["hinge"] == "blocks":
        shape = [(-L, .5), (-L + .5, 0), (L - .5, 0), (L, .5), (L, lid - .3), (L - .3, lid), (4.2, lid), (3.7, lid + .32), (-3.7, lid + .32), (-4.2, lid), (-L + .3, lid), (-L, lid - .3)]
    else:
        shape = outline(-L, 0, L, lid, f["radius"])
    solid(shape, 0, thick, "lid", trim if f["hinge"] in ("blocks", "notch") else body, bevel=.08, upright=True, matrix=M)
    face = [(x * (1 - .16 / L), .16 + (y / lid) * (lid - .32)) for x, y in shape]
    solid(face, -.03, .02, "bezel", glass, bevel=.02, upright=True, matrix=M)
    sx, sy0, sy1 = L - f["bezel"], f["chin"], lid - f["bezel"] - (.25 if f["hinge"] != "tablet" else 0)
    screen = bpy.data.materials.new("screen")
    screen.use_nodes = True
    t = screen.node_tree
    b = t.nodes["Principled BSDF"]
    img = t.nodes.new("ShaderNodeTexImage")
    img.image = wallpaper(name, 2 * sx / (sy1 - sy0))
    b.inputs["Base Color"].default_value = (.004, .004, .005, 1)
    b.inputs["Specular IOR Level"].default_value = 0
    t.links.new(img.outputs["Color"], b.inputs["Emission Color"])
    b.inputs["Emission Strength"].default_value = 1.0
    screen["own"] = 1.0
    s = flat([[(-sx, sy0), (sx, sy0), (sx, sy1), (-sx, sy1)]], -.035, "screen", screen, upright=True, matrix=M)
    uv = s.data.uv_layers.new()
    for loop in s.data.loops:
        v = s.data.vertices[loop.vertex_index].co
        uv.data[loop.index].uv = ((v.x + sx) / (2 * sx), (v.z - sy0) / (sy1 - sy0))
    lens = lid - f["bezel"] / 2 - .13
    eye = Mats.make("lens", (.02, .02, .035), .1, coat=1)
    flat([[(.13 * math.cos(math.pi * k / 10), lens + .13 * math.sin(math.pi * k / 10)) for k in range(20)]], -.034, "lens", eye, upright=True, matrix=M)
    if f["hinge"] in ("blocks", "notch"):
        for side in (-1, 1):
            x = side * (L - (2.0 if f["hinge"] == "blocks" else 3.6))
            wide_ = .62 if f["hinge"] == "blocks" else 1.5
            solid(outline(x - wide_, hy - .45, x + wide_, hy + .9, .2), -.1, foot + (.9 if f["hinge"] == "blocks" else .3), "hinge", trim, bevel=.16)
    if f["hinge"] == "tablet":
        # Air slots along the tablet's upper edge, and the stand behind it.
        flat([slash(-L + 2 + i * .5, lid - .52, .3, .14, .06) for i in range(12)] + [slash(L - 8 + i * .5, lid - .52, .3, .14, .06) for i in range(12)], -.036, "slots", trim, upright=True, matrix=M)
    return dict(keys=(left, front, left + wide, front + deep + (1.4 if f["extra"] else 0)), bar=(-W / 2, 0, W / 2, -slab - .42) if f["bar"] else None, lid=M, top=lid + .35, half=L)


# ---- picture
def area(name, at, to, size, power, color=(1, 1, 1)):
    l = bpy.data.lights.new(name, "AREA")
    l.shape, l.size, l.size_y, l.energy, l.color = "RECTANGLE", size[0], size[1], power, color
    o = bpy.data.objects.new(name, l)
    o.location = at
    o.rotation_euler = (Vector(to) - Vector(at)).to_track_quat("-Z", "Y").to_euler()
    o.visible_camera = False
    bpy.context.collection.objects.link(o)
    return o


def shoot(name):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    Mats.glows = []
    f = FAMILIES[name]
    s = bpy.context.scene
    place = build(name, f)
    W, D, H = f["w"], f["d"], f["h"]

    far, up = W * 2.35, W * .87
    cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam"))
    s.collection.objects.link(cam)
    cam.location, cam.rotation_euler = (0, -far, up), (math.radians(90), 0, 0)
    pixels = WIDE * .985 * far / W
    cam.data.lens, cam.data.sensor_width = pixels / WIDE * 36, 36
    cam.data.clip_end = 1000
    low = pixels * (up + H + (.35 if f["bar"] else 0)) / far
    cam.data.shift_y = -(low - (HIGH / 2 - 48)) / WIDE
    s.camera = cam
    s.render.resolution_x, s.render.resolution_y = WIDE, HIGH
    bpy.context.view_layer.update()

    def spot(x, y, z):
        v = world_to_camera_view(s, cam, Vector((x, y, z)))
        return [v.x, 1 - v.y]

    x0, y0, x1, y1 = place["keys"]
    a, b, c, d = spot(x0, y1 + .5, 0), spot(x1, y1 + .5, 0), spot(x0, y0 - 1.0, 0), spot(x1, y0 - 1.0, 0)
    info = dict(keys=[[a[1], a[0], b[0]], [c[1], c[0], d[0]]], bar=None)
    if place["bar"]:
        top = spot(0, 0, -.3)[1]
        info["bar"] = [[top - .012, 0, 1], [1, 0, 1]]
    v = place["lid"] @ Vector((0, 0, place["top"]))
    print(name, "top edge at", spot(*v)[1], "info", info)
    json.dump(info, open(os.path.join(OUT, name + ".json"), "w"))

    lights = [
        area("key", (-W * .9, -W * .5, W * 1.7), (0, D * .5, 0), (W * 1.2, W * .8), 30000),
        area("fill", (W * 1.2, -W * .6, W * 1.2), (0, D * .5, 0), (W, W), 11000, (.9, .94, 1)),
        area("front", (0, -W * 1.6, W * .25), (0, 0, 0), (W * 1.6, W * .3), 9000),
        area("rim left", (-W * 1.1, D * 1.7, W * .8), (-W * .45, D, W * .3), (W * .4, W), 9000, (.85, .92, 1)),
        area("rim right", (W * 1.1, D * 1.7, W * .8), (W * .45, D, W * .3), (W * .4, W), 9000, (1, .92, .9)),
        area("sweep", (0, D * 2.4, W * 2.0), (0, D * .3, 0), (W * 2.2, W * .5), 20000),
    ]
    boost = {"proart": 1.0, "flow": .85, "tuf": 1.05, "zenbook": 1.4, "vivobook": 1.15}.get(name, 1.0)
    for l in lights:
        l.data.energy *= boost
    world = bpy.data.worlds.new("w")
    s.world = world
    world.use_nodes = True
    back = world.node_tree.nodes["Background"]
    back.inputs[0].default_value, back.inputs[1].default_value = (.6, .65, .75, 1), .22 * boost

    s.render.engine = "CYCLES"
    p = bpy.context.preferences.addons["cycles"].preferences
    for kind in ("OPTIX", "CUDA"):
        try:
            p.compute_device_type = kind
            p.get_devices()
            for dev in p.devices:
                dev.use = dev.type == kind
            s.cycles.device = "GPU"
            break
        except TypeError:
            continue
    s.cycles.samples = 48 if QUICK else 384
    s.cycles.use_denoising = True
    s.cycles.denoiser = "OPENIMAGEDENOISE"
    s.render.film_transparent = True
    s.view_settings.view_transform = "Standard"
    s.view_settings.look = "None"
    s.render.image_settings.file_format, s.render.image_settings.color_mode = "PNG", "RGBA"
    s.render.filepath = os.path.join(OUT, name + ".png")
    bpy.ops.render.render(write_still=True)

    # Only the laptop's own lights.
    for l in lights:
        l.hide_render = True
    back.inputs[1].default_value = 0
    for m in bpy.data.materials:
        if m.get("own"):
            m.node_tree.nodes["Principled BSDF"].inputs["Emission Strength"].default_value = 0
    for node, k in Mats.glows:
        node.inputs["Emission Strength"].default_value = k * .22
    s.render.film_transparent = False
    s.render.image_settings.color_mode = "BW"
    s.render.filepath = os.path.join(OUT, name + "-light.png")
    bpy.ops.render.render(write_still=True)


names = [a for a in ARGS[1:] if not a.startswith("--")] or list(FAMILIES)
os.makedirs(OUT, exist_ok=True)
for n in names:
    shoot(n)
