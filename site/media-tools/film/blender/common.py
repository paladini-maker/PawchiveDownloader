"""Shared scene parts for the Pawchive Downloader film clips (intro.py, outro.py).

Everything here is built from code: the die-cut app icon sticker (its outline
is traced from assets/icon-1024.png, the render of scripts/draw-icon.py), the
small accent stickers, the dark purple backdrop, a hard sun for the offset drop
shadow and flat two-step toon materials for Eevee.

Colors come from the "Sticker pack" look (src/ui/styles/looks.css).
"""
import argparse
import math
import os
import sys
from array import array
from pathlib import Path

import bpy

REPO = Path(__file__).resolve().parents[4]
ICON_PNG = REPO / "assets" / "icon-1024.png"
# Rendered frames go here unless --out says otherwise (kept out of git).
WORK = REPO / "site" / ".media-work" / "film"

BG = "#1c1736"
SHADOW = "#100c22"
PAPER = "#fbfaff"
PAPER_EDGE = "#c4bbef"
INK = "#2a2040"
ACCENTS = {
    "orange": "#ffb547",
    "pink": "#ff7aa2",
    "green": "#5fd3a0",
    "blue": "#7cc4ff",
    "purple": "#8b7cf6",
}

# The icon render covers this many world units (draw-icon.py's ortho camera).
ICON_SPAN = 1.44
ICON_CENTER_Y = -0.035
# Polar origin of the die-cut outline: roughly the middle of the paw.
STICKER_ORIGIN = (0.0, -0.06)
REST_Z = 0.19  # stickers float a hair above the backdrop, like the UI's cards
THICKNESS = 0.022

# The UI's shadow is 4px right, 6px down: light comes from the upper left.
SUN_ELEVATION = math.radians(68)
SUN_HEADING = math.atan2(-6, 4)  # direction the shadow falls, in the xy plane


# ------------------------------------------------------------------ args
def parse_args(default_out):
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    p = argparse.ArgumentParser()
    p.add_argument("--out", default=default_out, help="folder for 0001.png ...")
    p.add_argument("--frames", default=None, help="a-b, or a single frame")
    p.add_argument("--percent", type=int, default=100, help="resolution percentage")
    p.add_argument("--samples", type=int, default=24, help="Eevee render samples")
    p.add_argument("--blend", default=None, help="also save the scene as a .blend")
    p.add_argument("--no-render", action="store_true")
    return p.parse_args(argv)


# ---------------------------------------------------------------- colors
def lin(h):
    h = h.lstrip("#")
    srgb = [int(h[i : i + 2], 16) / 255 for i in (0, 2, 4)]
    return tuple(c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in srgb)


def rgba(h):
    return (*lin(h), 1.0)


# ------------------------------------------------------------- materials
def _toon_factor(nt, low, threshold=0.42):
    """Diffuse light, snapped to two steps: low in shade, 1 in light."""
    n = nt.nodes
    diff = n.new("ShaderNodeBsdfDiffuse")
    diff.inputs["Color"].default_value = (1, 1, 1, 1)
    s2r = n.new("ShaderNodeShaderToRGB")
    nt.links.new(diff.outputs[0], s2r.inputs[0])
    ramp = n.new("ShaderNodeValToRGB")
    ramp.color_ramp.interpolation = "CONSTANT"
    ramp.color_ramp.elements[0].color = (low, low, low, 1)
    ramp.color_ramp.elements[1].position = threshold
    ramp.color_ramp.elements[1].color = (1, 1, 1, 1)
    nt.links.new(s2r.outputs["Color"], ramp.inputs["Fac"])
    return ramp.outputs["Color"]


def _grain(nt, amount=0.03, scale=260.0):
    """Fine paper grain, multiplies a color by about 1 +- amount."""
    n = nt.nodes
    coord = n.new("ShaderNodeTexCoord")
    noise = n.new("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = scale
    noise.inputs["Detail"].default_value = 3.0
    nt.links.new(coord.outputs["Object"], noise.inputs["Vector"])
    rng = n.new("ShaderNodeMapRange")
    rng.inputs["From Min"].default_value = 0.3
    rng.inputs["From Max"].default_value = 0.7
    rng.inputs["To Min"].default_value = 1 - amount
    rng.inputs["To Max"].default_value = 1 + amount
    nt.links.new(noise.outputs["Fac"], rng.inputs["Value"])
    return rng.outputs["Result"]


def _mix(nt, fac, a, b, blend="MIX"):
    m = nt.nodes.new("ShaderNodeMixRGB")
    m.blend_type = blend
    if isinstance(fac, float):
        m.inputs["Fac"].default_value = fac
    else:
        nt.links.new(fac, m.inputs["Fac"])
    for sock, val in ((m.inputs["Color1"], a), (m.inputs["Color2"], b)):
        if isinstance(val, tuple):
            sock.default_value = val
        else:
            nt.links.new(val, sock)
    return m.outputs["Color"]


def _new_mat(name):
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    nt = mat.node_tree
    for node in list(nt.nodes):
        nt.nodes.remove(node)
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    emit = nt.nodes.new("ShaderNodeEmission")
    nt.links.new(emit.outputs[0], out.inputs["Surface"])
    return mat, nt, emit


def toon_mat(name, color, low=0.8, grain=0.0, threshold=0.42):
    """Flat color that drops to `low` brightness in shade or shadow."""
    mat, nt, emit = _new_mat(name)
    col = _mix(nt, _toon_factor(nt, low, threshold), rgba(color), (1, 1, 1, 1), "MULTIPLY")
    if grain:
        col = _mix(nt, 1.0, col, _gray(nt, _grain(nt, grain)), "MULTIPLY")
    nt.links.new(col, emit.inputs["Color"])
    return mat


def _gray(nt, value_socket):
    comb = nt.nodes.new("ShaderNodeCombineColor")
    for i in range(3):
        nt.links.new(value_socket, comb.inputs[i])
    return comb.outputs[0]


def backdrop_mat():
    """Backdrop: #1c1736 in light, exactly #100c22 where a sticker's shadow falls."""
    mat, nt, emit = _new_mat("Backdrop")
    fac = _toon_factor(nt, 0.0, 0.2)
    m = nt.nodes.new("ShaderNodeMixRGB")
    m.inputs["Color1"].default_value = rgba(SHADOW)
    m.inputs["Color2"].default_value = rgba(BG)
    sep = nt.nodes.new("ShaderNodeSeparateColor")
    nt.links.new(fac, sep.inputs[0])
    nt.links.new(sep.outputs[0], m.inputs["Fac"])
    col = _mix(nt, 1.0, m.outputs["Color"], _gray(nt, _grain(nt, 0.022, 240.0)), "MULTIPLY")
    nt.links.new(col, emit.inputs["Color"])
    return mat


def icon_face_mat(image):
    """The sticker's printed face: the icon over white paper, with toon light."""
    mat, nt, emit = _new_mat("IconFace")
    n = nt.nodes
    uv = n.new("ShaderNodeUVMap")
    tex = n.new("ShaderNodeTexImage")
    tex.image = image
    tex.extension = "CLIP"
    tex.interpolation = "Cubic"
    nt.links.new(uv.outputs["UV"], tex.inputs["Vector"])
    paper = _mix(nt, 1.0, rgba(PAPER), _gray(nt, _grain(nt, 0.025, 320.0)), "MULTIPLY")
    base = _mix(nt, tex.outputs["Alpha"], paper, tex.outputs["Color"])
    col = _mix(nt, 1.0, base, _toon_factor(nt, 0.8), "MULTIPLY")
    nt.links.new(col, emit.inputs["Color"])
    return mat


# ------------------------------------------------------------- geometry
def gaussian_smooth(values, sigma):
    n = len(values)
    k = int(sigma * 3) + 1
    w = [math.exp(-0.5 * (i / sigma) ** 2) for i in range(-k, k + 1)]
    s = sum(w)
    return [sum(w[j + k] * values[(i + j) % n] for j in range(-k, k + 1)) / s for i in range(n)]


def dilate_radial(points, border, count):
    """Outer edge of the union of disks of radius `border` around `points`,
    as one radius per angle (the shape must be star-shaped about the origin)."""
    b2 = border * border
    radii = []
    pts = [(x, y, x * x + y * y) for x, y in points]
    for i in range(count):
        a = 2 * math.pi * i / count
        dx, dy = math.cos(a), math.sin(a)
        best = 0.0
        for x, y, r2 in pts:
            proj = dx * x + dy * y
            if proj <= 0:
                continue
            perp2 = r2 - proj * proj
            if perp2 < b2:
                t = proj + math.sqrt(b2 - perp2)
                if t > best:
                    best = t
        radii.append(best)
    return radii


def icon_silhouette(image, count=720):
    """Outermost opaque pixel of the icon along rays from STICKER_ORIGIN."""
    w, h = image.size
    px = array("f", [0.0]) * (w * h * 4)
    image.pixels.foreach_get(px)
    alpha = px[3::4]
    ox = (STICKER_ORIGIN[0] / ICON_SPAN + 0.5) * w
    oy = ((STICKER_ORIGIN[1] - ICON_CENTER_Y) / ICON_SPAN + 0.5) * h
    pts = []
    rmax = 0.75 * w
    for i in range(count):
        a = 2 * math.pi * i / count
        dx, dy = math.cos(a), math.sin(a)
        r = rmax
        while r > 0:
            x, y = int(ox + dx * r), int(oy + dy * r)
            if 0 <= x < w and 0 <= y < h and alpha[y * w + x] > 0.5:
                break
            r -= 0.5
        rw = r / w * ICON_SPAN
        pts.append((rw * dx + STICKER_ORIGIN[0], rw * dy + STICKER_ORIGIN[1]))
    return pts


def polar_mesh(name, center, radii, rings=16, uv_of=None):
    """A flat disk-like mesh whose rim follows radii (one per angle)."""
    cx, cy = center
    n = len(radii)
    verts = [(cx, cy, 0.0)]
    for j in range(1, rings + 1):
        s = j / rings
        s = 1 - (1 - s) ** 1.6  # denser toward the rim, for bending
        for i in range(n):
            a = 2 * math.pi * i / n
            verts.append((cx + math.cos(a) * radii[i] * s, cy + math.sin(a) * radii[i] * s, 0.0))
    faces = [(0, 1 + i, 1 + (i + 1) % n) for i in range(n)]
    for j in range(rings - 1):
        r0, r1 = 1 + j * n, 1 + (j + 1) * n
        for i in range(n):
            i2 = (i + 1) % n
            faces.append((r0 + i, r1 + i, r1 + i2, r0 + i2))
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata(verts, [], faces)
    if uv_of:
        layer = mesh.uv_layers.new(name="UVMap")
        for loop in mesh.loops:
            x, y, _ = verts[loop.vertex_index]
            layer.data[loop.index].uv = uv_of(x, y)
    for p in mesh.polygons:
        p.use_smooth = True
    return mesh


def die_cut(obj, rim_mat, thickness=THICKNESS):
    """Paper thickness: solidify downward, with its own color on the cut edge."""
    obj.data.materials.append(rim_mat)
    sol = obj.modifiers.new("Paper", "SOLIDIFY")
    sol.thickness = thickness
    sol.offset = -1.0
    sol.use_rim = True
    sol.material_offset_rim = 1
    sol.use_even_offset = True
    return sol


def link(obj, parent=None):
    bpy.context.scene.collection.objects.link(obj)
    if parent:
        obj.parent = parent
    return obj


def flat_mesh(name, points, z, mat):
    """A filled flat polygon (fan from its first point's centroid)."""
    cx = sum(p[0] for p in points) / len(points)
    cy = sum(p[1] for p in points) / len(points)
    verts = [(cx, cy, z)] + [(x, y, z) for x, y in points]
    n = len(points)
    faces = [(0, 1 + i, 1 + (i + 1) % n) for i in range(n)]
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata(verts, [], faces)
    mesh.materials.append(mat)
    return bpy.data.objects.new(name, mesh)


def wobble(t, seed, octaves=((1.0, 1.0), (2.3, 0.5), (5.1, 0.22))):
    """Smooth pseudo-noise in about [-1, 1] (same as scripts/draw-icon.py)."""
    total = sum(a for _, a in octaves)
    return sum(a * math.sin(t * f * 2 * math.pi + seed * (1.7 + f)) for f, a in octaves) / total


def ink_ring(name, points, width, z, mat, seed=1.0, wiggle=0.25):
    """A closed brush-pen outline with a slightly varying width."""
    n = len(points)
    left, right = [], []
    for i, (x, y) in enumerate(points):
        a, b = points[i - 1], points[(i + 1) % n]
        dx, dy = b[0] - a[0], b[1] - a[1]
        d = math.hypot(dx, dy) or 1.0
        nx, ny = -dy / d, dx / d
        w = width * (1 + wiggle * wobble(i / n * 2, seed))
        left.append((x + nx * w / 2, y + ny * w / 2, z))
        right.append((x - nx * w / 2, y - ny * w / 2, z))
    faces = [(i, (i + 1) % n, n + (i + 1) % n, n + i) for i in range(n)]
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata(left + right, [], faces)
    mesh.materials.append(mat)
    return bpy.data.objects.new(name, mesh)


def chaikin(points, rounds=3):
    for _ in range(rounds):
        out = []
        for i in range(len(points)):
            (x0, y0), (x1, y1) = points[i], points[(i + 1) % len(points)]
            out += [(0.75 * x0 + 0.25 * x1, 0.75 * y0 + 0.25 * y1), (0.25 * x0 + 0.75 * x1, 0.25 * y0 + 0.75 * y1)]
        points = out
    return points


def resample(points, count):
    """count points evenly spaced along a closed polygon."""
    seg = []
    total = 0.0
    n = len(points)
    for i in range(n):
        (x0, y0), (x1, y1) = points[i], points[(i + 1) % n]
        L = math.hypot(x1 - x0, y1 - y0)
        seg.append((x0, y0, x1, y1, total, L))
        total += L
    out, k = [], 0
    for j in range(count):
        t = total * j / count
        while seg[k][4] + seg[k][5] < t and k < n - 1:
            k += 1
        x0, y0, x1, y1, s0, L = seg[k]
        f = (t - s0) / L if L else 0
        out.append((x0 + (x1 - x0) * f, y0 + (y1 - y0) * f))
    return out


# ---------------------------------------------------------------- shapes
def shape_points(kind, size):
    """Closed outline of a small accent sticker, centered on the origin."""
    if kind == "star":
        pts = []
        for i in range(10):
            a = math.pi / 2 + i * math.pi / 5
            r = size if i % 2 == 0 else size * 0.5
            pts.append((r * math.cos(a), r * math.sin(a)))
        return resample(chaikin(pts, 3), 160)
    if kind == "plus":
        a, b = size, size * 0.36
        pts = [(b, a), (b, b), (a, b), (a, -b), (b, -b), (b, -a), (-b, -a), (-b, -b), (-a, -b), (-a, b), (-b, b), (-b, a)]
        return resample(chaikin(pts, 3), 160)
    if kind == "sparkle":
        pts = []
        for i in range(64):
            a = 2 * math.pi * i / 64
            r = size * (0.3 + 0.7 * abs(math.cos(2 * a)) ** 3.2)
            pts.append((r * math.cos(a + math.pi / 4 * 0), r * math.sin(a)))
        return resample(chaikin(pts, 2), 160)
    if kind == "heart":
        pts = []
        for i in range(120):
            t = 2 * math.pi * i / 120
            x = 16 * math.sin(t) ** 3
            y = 13 * math.cos(t) - 5 * math.cos(2 * t) - 2 * math.cos(3 * t) - math.cos(4 * t)
            pts.append((x / 17 * size, (y + 2.5) / 17 * size))
        return resample(chaikin(pts, 1), 160)
    if kind == "dot":
        return [(size * math.cos(2 * math.pi * i / 96), size * math.sin(2 * math.pi * i / 96)) for i in range(96)]
    raise ValueError(kind)


# ------------------------------------------------------------------ build
class Mats:
    def __init__(self):
        self.backdrop = backdrop_mat()
        self.paper = toon_mat("Paper", PAPER, 0.8, grain=0.02)
        self.edge = toon_mat("PaperEdge", PAPER_EDGE, 0.7)
        self.ink = toon_mat("Ink", INK, 0.85)
        self.white = toon_mat("Shine", "#ffffff", 0.85)
        self.accent = {k: toon_mat(k, v, 0.78) for k, v in ACCENTS.items()}
        self.dark_accent = {k: toon_mat(k + "Shade", _darker(v, 0.8), 0.78) for k, v in ACCENTS.items()}


def _darker(h, f):
    h = h.lstrip("#")
    return "#" + "".join(f"{int(int(h[i:i + 2], 16) * f):02x}" for i in (0, 2, 4))


def setup_scene(args, frames):
    for obj in list(bpy.data.objects):
        bpy.data.objects.remove(obj, do_unlink=True)
    scene = bpy.context.scene
    scene.render.engine = "BLENDER_EEVEE"
    scene.render.resolution_x, scene.render.resolution_y = 1920, 1080
    scene.render.resolution_percentage = args.percent
    scene.render.fps = 30
    scene.frame_start, scene.frame_end = 1, frames
    if args.frames:
        a, _, b = args.frames.partition("-")
        scene.frame_start, scene.frame_end = int(a), int(b or a)
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.color_mode = "RGB"
    scene.render.image_settings.compression = 30
    scene.render.film_transparent = False
    scene.render.filter_size = 1.2
    scene.view_settings.view_transform = "Standard"
    scene.view_settings.look = "None"
    ee = scene.eevee
    ee.taa_render_samples = args.samples
    ee.use_soft_shadows = True  # with a tiny sun angle: crisp at rest, soft-edged when high
    ee.shadow_cascade_size = "4096"
    ee.shadow_cube_size = "2048"
    ee.use_shadow_high_bitdepth = True
    ee.use_gtao = False
    ee.use_bloom = False
    ee.use_ssr = False
    world = bpy.data.worlds.new("World")
    world.color = (0, 0, 0)
    scene.world = world

    # Hard sun: the shadow falls 4 right, 6 down, like the UI's box-shadow.
    sun_data = bpy.data.lights.new("Sun", "SUN")
    sun_data.energy = math.pi  # a white diffuse face then reads N.L
    sun_data.angle = math.radians(0.8)
    sun_data.use_contact_shadow = False
    sun_data.shadow_cascade_count = 1
    sun_data.shadow_cascade_max_distance = 11.0
    sun_data.shadow_cascade_fade = 0.0
    sun_data.shadow_buffer_bias = 0.02
    sun = bpy.data.objects.new("Sun", sun_data)
    # Direction the light travels: along the shadow heading, and down.
    dx, dy = math.cos(SUN_HEADING), math.sin(SUN_HEADING)
    d = (dx * math.cos(SUN_ELEVATION), dy * math.cos(SUN_ELEVATION), -math.sin(SUN_ELEVATION))
    sun.rotation_euler = _look_rotation(d)
    link(sun)

    mats = Mats()
    bd = bpy.data.meshes.new("Backdrop")
    s = 40
    bd.from_pydata([(-s, -s, 0), (s, -s, 0), (s, s, 0), (-s, s, 0)], [], [(0, 1, 2, 3)])
    bd.materials.append(mats.backdrop)
    link(bpy.data.objects.new("Backdrop", bd))
    return scene, mats


def _look_rotation(direction):
    """Euler rotation that points an object's -Z along direction."""
    from mathutils import Vector

    return Vector(direction).to_track_quat("-Z", "Y").to_euler()


def camera(scene, lens=50.0):
    cam_data = bpy.data.cameras.new("Camera")
    cam_data.lens = lens
    cam_data.clip_start = 0.05
    cam_data.clip_end = 100
    cam = link(bpy.data.objects.new("Camera", cam_data))
    scene.camera = cam
    return cam


def aim(cam, distance, pitch_deg, yaw_deg, target=(0, 0, 0)):
    """Places the camera `distance` from target, tilted `pitch_deg` off straight down."""
    from mathutils import Vector

    p, y = math.radians(pitch_deg), math.radians(yaw_deg)
    off = Vector((math.sin(y) * math.sin(p), -math.cos(y) * math.sin(p), math.cos(p))) * distance
    cam.location = Vector(target) + off
    cam.rotation_euler = (-off).to_track_quat("-Z", "Y").to_euler()


def icon_sticker(mats, border=0.085):
    """The app icon as a die-cut sticker. Its origin is the paw's middle."""
    image = bpy.data.images.load(str(ICON_PNG), check_existing=True)
    ink = icon_silhouette(image)
    ox, oy = STICKER_ORIGIN
    rel = [(x - ox, y - oy) for x, y in ink]
    radii = dilate_radial(rel, border, 720)
    # Die cutters round off small notches; a hand cut wobbles a little.
    radii = gaussian_smooth(radii, 4.0)
    radii = [r * (1 + 0.006 * wobble(i / len(radii), 3.3)) for i, r in enumerate(radii)]

    def uv_of(x, y):
        return ((x + ox) / ICON_SPAN + 0.5, (y + oy - ICON_CENTER_Y) / ICON_SPAN + 0.5)

    mesh = polar_mesh("IconSticker", (0, 0), radii, rings=22, uv_of=uv_of)
    mesh.materials.append(icon_face_mat(image))
    obj = bpy.data.objects.new("IconSticker", mesh)
    link(obj)
    die_cut(obj, mats.edge)
    return obj


def accent_sticker(mats, kind, color, size, seed=1.0, border=None):
    """A small die-cut sticker: colored shape, inked outline, white border."""
    border = border if border is not None else 0.05 + size * 0.12
    pts = shape_points(kind, size)
    radii = dilate_radial(pts, border, 240)
    radii = gaussian_smooth(radii, 4.0)
    base = bpy.data.objects.new(f"Sticker_{kind}_{seed}", polar_mesh(f"Base_{kind}", (0, 0), radii, rings=4))
    base.data.materials.append(mats.paper)
    link(base)
    die_cut(base, mats.edge, THICKNESS * 0.8)
    fill = flat_mesh(f"Fill_{kind}", pts, 0.0015, mats.accent[color])
    link(fill, base)
    # A darker crescent on the lower right, like the icon's beans.
    shade_pts = [(x * 0.96 + size * 0.05, y * 0.96 - size * 0.05) for x, y in pts]
    lit_pts = [(x * 0.97 - size * 0.02, y * 0.97 + size * 0.02) for x, y in pts]
    link(flat_mesh(f"Shade_{kind}", shade_pts, 0.0018, mats.dark_accent[color]), base)
    link(flat_mesh(f"Lit_{kind}", lit_pts, 0.0021, mats.accent[color]), base)
    link(ink_ring(f"Ink_{kind}", pts, 0.022 + size * 0.04, 0.0026, mats.ink, seed=seed), base)
    sx, sy = -size * 0.32, size * 0.3
    if kind == "sparkle":
        sx, sy = -size * 0.08, size * 0.42
    if kind == "plus":
        sx, sy = -size * 0.08, size * 0.55
    rot = 0.6 if kind not in ("sparkle", "plus") else 1.57
    shine = []
    for i in range(24):
        a = 2 * math.pi * i / 24
        ex, ey = size * 0.11 * math.cos(a), size * 0.065 * math.sin(a)
        shine.append((sx + ex * math.cos(rot) - ey * math.sin(rot), sy + ex * math.sin(rot) + ey * math.cos(rot)))
    link(flat_mesh(f"ShineDot_{kind}", shine, 0.003, mats.white), base)
    return base


def add_curl(obj):
    """Paper curl: a bend whose arc runs along the sticker's x axis and lifts
    its left and right edges out of its plane (positive angle: edges up)."""
    pivot = bpy.data.objects.new(obj.name + "CurlPivot", None)
    link(pivot, obj)
    pivot.rotation_euler = (math.radians(-90), 0, 0)
    mod = obj.modifiers.new("Curl", "SIMPLE_DEFORM")
    mod.deform_method = "BEND"
    mod.deform_axis = "Z"
    mod.origin = pivot
    mod.angle = 0.0
    return mod


# -------------------------------------------------------------- animation
def ease_in_out(t):
    t = min(max(t, 0.0), 1.0)
    return t * t * (3 - 2 * t)


def ease_out_back(t, s=1.7):
    t = min(max(t, 0.0), 1.0) - 1
    return t * t * ((s + 1) * t + s) + 1


def on_twos(frame, start=1):
    """Stop-motion timing: each pose is held for two frames."""
    return frame - ((frame - start) % 2)


def key_constant(obj):
    ad = obj.animation_data
    if ad and ad.action:
        for fc in ad.action.fcurves:
            for kp in fc.keyframe_points:
                kp.interpolation = "CONSTANT"


def key_linear(obj):
    ad = obj.animation_data
    if ad and ad.action:
        for fc in ad.action.fcurves:
            for kp in fc.keyframe_points:
                kp.interpolation = "LINEAR"


def render(scene, args):
    os.makedirs(args.out, exist_ok=True)
    scene.render.filepath = os.path.join(args.out, "####")
    if args.blend:
        bpy.ops.wm.save_as_mainfile(filepath=args.blend)
    if not args.no_render:
        bpy.ops.render.render(animation=True)
