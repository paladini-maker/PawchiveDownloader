#!/usr/bin/env python3
"""Small UI sound effects for the Pawchive Downloader product film.

All synthesised here with numpy, no samples. Kept short and quiet so they sit
on top of the music without poking out; raise them in the edit if needed.

  python3 site/media-tools/film/audio/sfx.py [out_dir]

Writes 48 kHz stereo 24-bit WAVs into out_dir (default site/.media-work/film/audio):
  click.wav  ~40 ms   soft UI click
  pop.wav    ~150 ms  sticker pop / slap
  peel.wav   ~0.6 s   sticker peeling off its backing (swept noise + adhesive crackle)
  done.wav   ~0.6 s   two-note chime (C6 -> F6) for "download finished"
  whoosh.wav ~0.5 s   soft transition
"""
import sys
import wave
from pathlib import Path

import numpy as np

OUT = Path(sys.argv[1] if len(sys.argv) > 1 else Path(__file__).resolve().parents[3] / '.media-work' / 'film' / 'audio')
SR = 48000
rng = np.random.default_rng(2026)


def tt(dur):
    return np.arange(int(round(dur * SR))) / SR


def band(x, lo, hi, soft=0.25):
    """Zero-phase band-pass in the frequency domain with soft (log) edges."""
    X = np.fft.rfft(x)
    f = np.fft.rfftfreq(len(x), 1 / SR) + 1e-9
    lf = np.log2(f)
    m = np.ones_like(f)
    if lo:
        m *= 1 / (1 + np.exp(-(lf - np.log2(lo)) / soft * 4))
    if hi:
        m *= 1 / (1 + np.exp((lf - np.log2(hi)) / soft * 4))
    return np.fft.irfft(X * m, len(x))


def swept_noise(dur, centre, width_oct, seed=0):
    """White noise through a band that moves: centre(t) gives the centre in Hz."""
    r = np.random.default_rng(seed)
    n = int(round(dur * SR))
    N, H = 1024, 128
    pad = N
    x = r.standard_normal(n + 2 * pad)
    win = np.hanning(N)
    out = np.zeros_like(x)
    norm = np.zeros_like(x)
    f = np.fft.rfftfreq(N, 1 / SR) + 1e-9
    for s in range(0, len(x) - N, H):
        t = (s + N / 2 - pad) / SR
        fc = centre(min(max(t, 0.0), dur))
        mask = np.exp(-0.5 * (np.log2(f / fc) / width_oct) ** 2)
        seg = np.fft.irfft(np.fft.rfft(x[s:s + N] * win) * mask, N) * win
        out[s:s + N] += seg
        norm[s:s + N] += win ** 2
    out = out / np.maximum(norm, 1e-3)
    return out[pad:pad + n]


def fades(x, a=0.0005, b=0.005):
    na, nb = int(a * SR), int(b * SR)
    shape = (-1, 1) if x.ndim == 2 else (-1,)
    if na:
        x[:na] *= (np.sin(np.linspace(0, np.pi / 2, na)) ** 2).reshape(shape)
    if nb:
        x[-nb:] *= (np.cos(np.linspace(0, np.pi / 2, nb)) ** 2).reshape(shape)
    return x


def stereo(mono, pan=0.0):
    """Mono to stereo, pan -1..1 (equal power, unity in the centre)."""
    a = (pan + 1) * np.pi / 4
    L, R = mono * np.cos(a) * np.sqrt(2), mono * np.sin(a) * np.sqrt(2)
    return np.stack([L, R], axis=1)


def norm_peak(x, db):
    return x / (np.max(np.abs(x)) + 1e-12) * 10 ** (db / 20)


def write(name, x):
    x = np.clip(x, -1, 1)
    pcm = np.round(x * (2 ** 23 - 1)).astype('<i4')
    b = pcm.reshape(-1).view(np.uint8).reshape(-1, 4)[:, :3].tobytes()
    with wave.open(str(OUT / name), 'wb') as w:
        w.setnchannels(2)
        w.setsampwidth(3)
        w.setframerate(SR)
        w.writeframes(b)
    print(f'{name:11s} {len(x) / SR * 1000:6.0f} ms  peak {20 * np.log10(np.max(np.abs(x))):6.1f} dBFS')


def click():
    t = tt(0.040)
    tick = np.sin(2 * np.pi * 2300 * t) * np.exp(-t / 0.0022) * 0.55
    body = np.sin(2 * np.pi * 950 * t) * np.exp(-t / 0.006) * 0.45
    grit = band(rng.standard_normal(len(t)), 2000, 7000) * np.exp(-t / 0.0012)
    grit = grit / np.max(np.abs(grit)) * 0.25
    x = fades(tick + body + grit, a=0.0004, b=0.012)
    return stereo(norm_peak(x, -18))


def pop():
    t = tt(0.150)
    f = 170 + 560 * np.exp(-t / 0.016)
    ph = 2 * np.pi * np.cumsum(f) / SR
    env = (1 - np.exp(-t / 0.0012)) * np.exp(-t / 0.032)
    body = np.sin(ph) * env
    thump = np.sin(2 * np.pi * 105 * t) * (1 - np.exp(-t / 0.002)) * np.exp(-t / 0.04) * 0.35
    slap = band(rng.standard_normal(len(t)), 1400, 5500) * np.exp(-t / 0.005)
    slap = slap / np.max(np.abs(slap)) * 0.4
    x = fades(body + thump + slap, a=0.0003, b=0.03)
    return stereo(norm_peak(x, -14))


def peel():
    dur = 0.6
    t = tt(dur)
    centre = lambda s: 800 * (5200 / 800) ** (s / dur)          # rising sweep
    hiss = np.stack([swept_noise(dur, centre, 0.7, seed=s) for s in (1, 2, 3)], axis=1)
    hiss = 0.7 * hiss[:, [0]] + 0.3 * hiss[:, 1:]                 # mostly centred, a bit wide
    # adhesive crackle: sparse little ticks that get denser as it lets go
    rate = 90 + 260 * (t / dur) ** 1.5
    ticks = (rng.random(len(t)) < rate / SR) * rng.uniform(0.2, 1.0, len(t))
    crackle = band(ticks, 2500, 9000)
    crackle = np.stack([crackle, np.roll(crackle, 23)], axis=1)
    crackle /= np.max(np.abs(crackle)) + 1e-12
    hiss /= np.max(np.abs(hiss)) + 1e-12
    env = np.clip(t / 0.07, 0, 1) ** 1.5 * (0.75 + 0.25 * t / dur)
    env *= np.cos(np.clip((t - 0.46) / 0.14, 0, 1) * np.pi / 2) ** 2
    x = (hiss * 0.8 + crackle * 0.45) * env[:, None]
    x[-240:] *= np.linspace(1, 0, 240)[:, None]
    return norm_peak(x, -18)


def bell(t, f0, amp):
    env = (1 - np.exp(-t / 0.0015))
    tone = (np.sin(2 * np.pi * f0 * t) * np.exp(-t / 0.28)
            + 0.10 * np.sin(2 * np.pi * 2 * f0 * t) * np.exp(-t / 0.12)
            + 0.16 * np.sin(2 * np.pi * 4 * f0 * t) * np.exp(-t / 0.05))
    return amp * env * tone


def done():
    t = tt(0.6)
    x = np.zeros((len(t), 2))
    for start, f0, amp, pan in ((0.0, 1046.50, 0.8, -0.2), (0.11, 1396.91, 1.0, 0.2)):
        k = int(start * SR)
        x[k:] += stereo(bell(t[:len(t) - k], f0, amp), pan)
    x[-int(0.08 * SR):] *= (np.cos(np.linspace(0, np.pi / 2, int(0.08 * SR))) ** 2)[:, None]
    return norm_peak(x, -15)


def whoosh():
    dur = 0.5
    t = tt(dur)
    centre = lambda s: 350 * np.exp(np.log(2200 / 350) * np.sin(np.pi * s / dur) ** 1.2)
    n = swept_noise(dur, centre, 0.9, seed=7)
    env = np.sin(np.pi * np.clip(t / dur, 0, 1) ** 0.85) ** 2.2
    mono = n / np.max(np.abs(n)) * env
    pan = np.linspace(-0.6, 0.6, len(t))                         # drifts left to right
    a = (pan + 1) * np.pi / 4
    x = np.stack([mono * np.cos(a), mono * np.sin(a)], axis=1) * np.sqrt(2)
    return norm_peak(fades(x, a=0.002, b=0.02), -18)


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    write('click.wav', click())
    write('pop.wav', pop())
    write('peel.wav', peel())
    write('done.wav', done())
    write('whoosh.wav', whoosh())


if __name__ == '__main__':
    main()
