"""Intro clip: the app icon, as a die-cut sticker, is slapped down onto the dark
purple backdrop, bounces once, settles with a slight tilt, then the camera
pushes in softly. No text. 105 frames at 30 fps (3.5 s), 1920x1080.

Usage (headless):
  blender -b --factory-startup --python site/media-tools/film/blender/intro.py -- \
      [--out site/.media-work/film/intro] [--frames 1-105] [--percent 100] [--samples 24]
"""
import math
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import common as C  # noqa: E402

FRAMES = 105
IMPACT = 11  # frame the sticker hits the backdrop
REST_TILT = -6.0  # degrees, the playful final tilt

args = C.parse_args(str(C.WORK / "intro"))
scene, mats = C.setup_scene(args, FRAMES)

sticker = C.icon_sticker(mats)
bend = C.add_curl(sticker)

cam = C.camera(scene, lens=50)


def sticker_pose(f):
    """Location, rotation (degrees) and paper curl (degrees) at frame f."""
    if f <= IMPACT:
        # Thrown in from the upper left, falling faster as it comes.
        t = (f - 1) / (IMPACT - 1)
        k = 0.55 * t + 0.45 * t * t
        z = 2.4 + (C.REST_Z - 2.4) * k
        x = -0.55 * (1 - k) ** 1.2
        y = 0.12 * (1 - k) ** 1.2
        rz = -38 + 36 * k
        rx = 24 * (1 - k)
        ry = -16 * (1 - k)
        curl = -(58 * (1 - k) + 8)  # edges trail upward as it falls
        return (x, y, z), (rx, ry, rz), curl
    # Impact: the paper flattens with a snap, hops once, settles.
    t = f - IMPACT
    hop = 0.0
    if t < 9:
        hop = 0.3 * math.sin(math.pi * t / 9)
    elif t < 15:
        hop = 0.06 * math.sin(math.pi * (t - 9) / 6)
    z = C.REST_Z + hop
    rz = REST_TILT + 4.5 * math.cos(t * 0.55) * math.exp(-t * 0.16)
    rx = 5.0 * math.sin(t * 0.7) * math.exp(-t * 0.2)
    ry = -4.0 * math.sin(t * 0.6 + 0.8) * math.exp(-t * 0.22)
    curl = 12 * math.cos(t * 0.95) * math.exp(-t * 0.3) if t > 0 else -8
    if t > 26:
        rx = ry = curl = 0.0
        rz = REST_TILT
    return (0.0, 0.0, z), (rx, ry, rz), curl


for f in range(1, FRAMES + 1):
    loc, rot, curl = sticker_pose(C.on_twos(f))
    sticker.location = loc
    sticker.rotation_euler = [math.radians(a) for a in rot]
    bend.angle = math.radians(curl)
    sticker.keyframe_insert("location", frame=f)
    sticker.keyframe_insert("rotation_euler", frame=f)
    bend.keyframe_insert("angle", frame=f)
C.key_constant(sticker)

# Camera: holds while the sticker lands, then a soft push with a little drift.
for f in range(1, FRAMES + 1):
    t = C.ease_in_out((f - 24) / (FRAMES - 24 - 4))
    C.aim(cam, 7.6 - 1.25 * t, 13 - 3 * t, -4 + 5 * t, target=(0.02, -0.06 + 0.02 * t, 0))
    cam.keyframe_insert("location", frame=f)
    cam.keyframe_insert("rotation_euler", frame=f)
C.key_linear(cam)

C.render(scene, args)
