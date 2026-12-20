"""Puts the film together: the Blender intro, the recorded tour, the outro,
the music cut to length, a click for every click, and the chapter times.

  python3 site/media-tools/film/assemble.py WORK_DIR

WORK_DIR holds intro/ and outro/ (PNG frames from blender/), footage/
(footage.mkv and beats.json from footage.py) and audio/ (from audio/).
Writes site/media/film/film.mp4, poster.webp and film.json; the site's
build turns film.json and each language's film.cues into captions.
"""
import json
import subprocess
import sys
import wave
from pathlib import Path

import numpy as np

WORK = Path(sys.argv[1])
OUT = Path(__file__).resolve().parents[2] / 'media' / 'film'
OUT.mkdir(parents=True, exist_ok=True)
FPS = 30
W, H = 1440, 810
RATE = 48000
BAR = 2.5  # the music: 96 BPM in 4/4, first downbeat of the body at 4 s

INTRO = len(list((WORK / 'intro').glob('*.png'))) / FPS
OUTRO_FRAMES = len(list((WORK / 'outro').glob('*.png')))
OUTRO = OUTRO_FRAMES / FPS

shot = json.loads((WORK / 'footage' / 'beats.json').read_text())
dur = float(subprocess.check_output(
    ['ffprobe', '-v', 'error', '-show_entries', 'format=duration', '-of', 'csv=p=0',
     str(WORK / 'footage' / 'footage.mkv')]))
# ffmpeg started before the tour's clock and stopped just after it.
off = dur - shot['length']
beats = {b['id']: b['at'] + off for b in shot['beats']}
fs = beats['paste'] - 1.0          # a second of the start page first
fe = beats['end']
tour = fe - fs


def film(t_video):
    return round(INTRO + (t_video - fs), 3)


outro_at = INTRO + tour
# Hold the outro's last frame until the music's last bar lands where the
# outro's stickers have settled: (length - 4) on the bar grid.
natural = outro_at + OUTRO + 1.0
length = 8 + BAR * np.ceil((natural - 8) / BAR)
hold = length - outro_at - OUTRO

# --------------------------------------------------------------- video
vf = (
    f"[0:v]scale={W}:{H}:flags=lanczos,fps={FPS},format=yuv420p,setsar=1[a];"
    f"[1:v]trim=start={fs:.3f}:end={fe:.3f},setpts=PTS-STARTPTS,fps={FPS},format=yuv420p,setsar=1[b];"
    f"[2:v]scale={W}:{H}:flags=lanczos,fps={FPS},tpad=stop_mode=clone:stop_duration={hold:.3f},"
    f"format=yuv420p,setsar=1[c];"
    "[a][b][c]concat=n=3:v=1:a=0[v]"
)
subprocess.run(
    ['ffmpeg', '-y', '-loglevel', 'error',
     '-framerate', str(FPS), '-i', str(WORK / 'intro' / '%04d.png'),
     '-i', str(WORK / 'footage' / 'footage.mkv'),
     '-framerate', str(FPS), '-i', str(WORK / 'outro' / '%04d.png'),
     '-filter_complex', vf, '-map', '[v]',
     '-c:v', 'libx264', '-preset', 'slow', '-crf', '21', '-tune', 'animation',
     '-pix_fmt', 'yuv420p', '-an', str(WORK / 'video.mp4')],
    check=True)

# --------------------------------------------------------------- audio


def load(name):
    raw = subprocess.check_output(
        ['ffmpeg', '-v', 'error', '-i', str(WORK / 'audio' / name),
         '-f', 'f32le', '-ac', '2', '-ar', str(RATE), '-'])
    return np.frombuffer(raw, dtype=np.float32).reshape(-1, 2).copy()


n = int(round(length * RATE))
mix = np.zeros((n, 2), dtype=np.float32)


def put(sound, at, gain=1.0):
    i = int(round(at * RATE))
    if i >= n:
        return
    j = min(n, i + len(sound))
    mix[i:j] += sound[: j - i] * gain


music = load('music.wav')
cut = length - 5.0          # where the ending crossfades in, on the bar grid
fade = int(1.0 * RATE)
a = music[: int((cut + 1.0) * RATE)].copy()
a[-fade:] *= np.linspace(1, 0, fade, dtype=np.float32)[:, None]
b = music[int(103.0 * RATE): int(108.0 * RATE)].copy()
b[:fade] *= np.linspace(0, 1, fade, dtype=np.float32)[:, None]
put(a, 0)
put(b, cut)

click, pop, whoosh, done = (load(f) for f in ('click.wav', 'pop.wav', 'whoosh.wav', 'done.wav'))
for c in shot['clicks']:
    t = film(c + off)
    if INTRO <= t < outro_at:
        put(click, t, 0.9)
put(pop, 11 / FPS, 1.0)                       # the sticker slaps down
put(whoosh, INTRO - 0.25, 0.8)
put(whoosh, outro_at - 0.25, 0.8)
for k, f in enumerate(range(8, 58, 7)):       # the small stickers pop in
    put(pop, outro_at + f / FPS, 0.55 + 0.05 * (k % 3))
# The three posts finish right after Download is pressed.
put(done, film(shot['clicks'][next(i for i, c in enumerate(shot['clicks'])
                                   if c + off > beats['download'])] + off) + 1.1, 0.9)

peak = float(np.abs(mix).max())
if peak > 0.89:
    mix *= 0.89 / peak
pcm = (np.clip(mix, -1, 1) * 32767).astype('<i2')
with wave.open(str(WORK / 'mix.wav'), 'wb') as w:
    w.setnchannels(2)
    w.setsampwidth(2)
    w.setframerate(RATE)
    w.writeframes(pcm.tobytes())

subprocess.run(
    ['ffmpeg', '-y', '-loglevel', 'error', '-i', str(WORK / 'video.mp4'), '-i', str(WORK / 'mix.wav'),
     '-map', '0:v', '-map', '1:a', '-c:v', 'copy', '-c:a', 'aac', '-b:a', '160k',
     '-shortest', '-movflags', '+faststart', str(OUT / 'film.mp4')],
    check=True)

# --------------------------------------------------------------- poster
subprocess.run(
    ['ffmpeg', '-y', '-loglevel', 'error', '-ss', f"{film(beats['download']) - 0.4:.2f}",
     '-i', str(OUT / 'film.mp4'), '-frames:v', '1', '-c:v', 'libwebp', '-quality', '86',
     str(OUT / 'poster.webp')],
    check=True)

# --------------------------------------------------------------- times
order = ['paste', 'pick', 'download', 'links', 'library', 'watch', 'looks']
# Each part starts on screen with its first click, a moment after its beat.
starts = [
    round(film(next(c for c in shot['clicks'] if c + off >= beats[k]) + off) - 0.3, 2)
    for k in order
]
cues = []
for i, k in enumerate(order):
    end = starts[i + 1] - 0.15 if i + 1 < len(order) else outro_at - 0.1
    cues.append({'id': k, 'start': starts[i], 'end': round(end, 3)})
cues.append({'id': 'outro', 'start': round(outro_at + 1.0, 3), 'end': round(length - 0.05, 3)})
info = {'length': round(length, 3), 'chapters': [int(s) for s in starts], 'cues': cues}
(OUT / 'film.json').write_text(json.dumps(info, indent=1) + '\n')
print(json.dumps(info))
