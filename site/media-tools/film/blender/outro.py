"""Outro clip: the app icon sticker sits in the middle of the dark purple
backdrop, small die-cut accent stickers (star, plus, heart, sparkle, dots) pop
in around it one after another, then everything holds perfectly still for the
last second, a clean frame for a caption. No text. 120 frames at 30 fps (4 s).

Usage (headless):
  blender -b --factory-startup --python site/media-tools/film/blender/outro.py -- \
      [--out site/.media-work/film/outro] [--frames 1-120] [--percent 100] [--samples 24]
"""
import math
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import common as C  # noqa: E402

FRAMES = 120
HOLD_FROM = 86  # from here to the end nothing moves at all
REST_TILT = -6.0

args = C.parse_args(str(C.WORK / "outro"))
scene, mats = C.setup_scene(args, FRAMES)

sticker = C.icon_sticker(mats)
sticker.location = (0, 0, C.REST_Z)
sticker.rotation_euler = (0, 0, math.radians(REST_TILT))

# kind, color, size, position, resting tilt (degrees), frame it pops in
ACCENTS = [
    ("star", "orange", 0.22, (-1.52, 0.66), 12, 8),
    ("plus", "green", 0.16, (1.4, 0.86), -9, 15),
    ("heart", "pink", 0.18, (1.66, -0.28), 10, 22),
    ("sparkle", "blue", 0.17, (-1.72, -0.42), -6, 29),
    ("dot", "purple", 0.075, (-0.98, 1.14), 0, 36),
    ("plus", "orange", 0.1, (1.14, -0.98), 16, 43),
    ("star", "blue", 0.11, (-1.18, -1.0), -14, 50),
    ("dot", "pink", 0.06, (2.08, 0.48), 0, 57),
]
ACCENT_Z = C.REST_Z * 0.7

for i, (kind, color, size, (x, y), tilt, start) in enumerate(ACCENTS):
    obj = C.accent_sticker(mats, kind, color, size, seed=i + 1.0)
    spin = 28 if i % 2 == 0 else -28
    for f in range(1, FRAMES + 1):
        t = C.on_twos(f) - start
        if t < 0:
            s, z, rz = 0.001, ACCENT_Z + 0.3, tilt + spin
        else:
            s = max(C.ease_out_back(t / 8.0, 2.4), 0.001)
            k = min(t / 6.0, 1.0)
            z = ACCENT_Z + 0.3 * (1 - k) ** 2
            rz = tilt + spin * math.cos(t * 0.6) * math.exp(-t * 0.28)
            if t >= 16:
                s, z, rz = 1.0, ACCENT_Z, tilt
        obj.location = (x, y, z)
        obj.scale = (s, s, s)
        obj.rotation_euler = (0, 0, math.radians(rz))
        for path in ("location", "scale", "rotation_euler"):
            obj.keyframe_insert(path, frame=f)
        for part in [obj, *obj.children]:
            part.hide_render = t < 0
            part.keyframe_insert("hide_render", frame=f)
    for part in [obj, *obj.children]:
        C.key_constant(part)

# The big sticker gives a small happy wiggle as the first accent lands.
for f in range(1, FRAMES + 1):
    t = C.on_twos(f) - 8
    rz = REST_TILT
    hop = 0.0
    if 0 <= t < 14:
        rz += 2.2 * math.sin(t * 0.9) * math.exp(-t * 0.25)
        hop = 0.05 * math.sin(math.pi * min(t / 6.0, 1.0))
    sticker.location = (0, 0, C.REST_Z + hop)
    sticker.rotation_euler = (0, 0, math.radians(rz))
    sticker.keyframe_insert("location", frame=f)
    sticker.keyframe_insert("rotation_euler", frame=f)
C.key_constant(sticker)

# Camera: a barely-there drift that stops dead before the hold.
cam = C.camera(scene, lens=50)
for f in range(1, FRAMES + 1):
    t = C.ease_in_out((f - 1) / (HOLD_FROM - 1))
    C.aim(cam, 7.2 - 0.25 * t, 10.5 - 0.5 * t, 1.5 - 1.5 * t, target=(0.0, -0.04, 0))
    cam.keyframe_insert("location", frame=f)
    cam.keyframe_insert("rotation_euler", frame=f)
C.key_linear(cam)

C.render(scene, args)
