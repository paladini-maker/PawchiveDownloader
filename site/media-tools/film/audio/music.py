#!/usr/bin/env python3
"""Background music for the Pawchive Downloader product film.

Everything is generated here: the notes are written out below, saved as a
standard MIDI file by a tiny writer (no mido needed), rendered with
FluidSynth and the FluidR3 GM soundfont, then given a light lo-fi treatment
(tape wobble, soft saturation, low-pass) and levelled with ffmpeg.

  python3 site/media-tools/film/audio/music.py [out_dir]

Writes into out_dir (default site/.media-work/film/audio):
  music.wav        full track, 48 kHz stereo, 108.0 s
  intro_sting.wav  the 4 s logo sting rendered on its own (clean tail)
  music.mid        the arrangement as MIDI (type 1, one track per instrument)
  intro_sting.mid

Layout of the full track (96 BPM, one bar = 2.5 s):
  0.0 - 4.0    intro sting (free time, ends on a ringing Fmaj9)
  4.0 - 104.0  body, 40 bars:
      bars  0- 3   4.0- 14.0  groove comes in (EP, bass, brushes)
      bars  4-11  14.0- 34.0  vibraphone theme, call and answer
      bars 12-15  34.0- 44.0  marimba takes the theme an octave down
      bars 16-23  44.0- 64.0  bridge: new chords, marimba/vibes theme B, ride
      bars 24-31  64.0- 84.0  breakdown: kalimba arpeggios, pad, no kick at first
      bars 32-39  84.0-104.0  last pass of the theme, vibes + marimba
  104.0 - 108.0 ending: Fmaj9 rolled and left to ring, faded to silence
"""
import json
import math
import random
import struct
import subprocess
import sys
from pathlib import Path

import numpy as np

OUT = Path(sys.argv[1] if len(sys.argv) > 1 else Path(__file__).resolve().parents[3] / '.media-work' / 'film' / 'audio')
SF2 = '/usr/share/sounds/sf2/FluidR3_GM.sf2'
SR = 48000
BPM = 96
BEAT = 60.0 / BPM          # 0.625 s
BAR = 4 * BEAT             # 2.5 s
PPQ = 480
INTRO = 4.0                # body starts here
BODY_BARS = 40
END_AT = INTRO + BODY_BARS * BAR   # 104.0, final chord
LENGTH = 108.0
SWING = 0.08               # offbeat 8ths land at 0.58 of the beat

TARGET_LUFS = -20.0
PEAK_DB = -14.0

# channels
EP, BASS, VIB, MAR, PAD, KAL, CEL, DR = 0, 1, 2, 3, 4, 5, 6, 9
#           program, volume, pan, reverb, chorus
SETUP = {
    EP:   (4,   64, 52, 50, 40),   # Rhodes EP
    BASS: (32,  93, 64, 20, 0),    # acoustic bass, plucked
    VIB:  (11, 127, 78, 62, 10),   # vibraphone
    MAR:  (12, 107, 46, 50, 0),    # marimba
    PAD:  (89,  60, 64, 70, 50),   # warm pad
    KAL:  (108, 106, 84, 55, 0),    # kalimba
    CEL:  (8,   70, 70, 70, 0),    # celesta
    DR:   (40, 105, 64, 38, 0),    # brush kit (bank 128)
}

# drum notes in the GM/GS brush kit
KICK, STICK, TAP, SLAP, SWIRL = 36, 37, 38, 39, 40
HAT, PHAT, OHAT, CRASH, RIDE, BELL, SHAKER = 42, 44, 46, 49, 51, 53, 82

# chord name -> (bass root, quality, voicing)
CHORDS = {
    'Fmaj9':  (41, 'maj', [57, 60, 64, 67]),
    'Em7b5':  (40, 'min', [55, 58, 62]),
    'A7':     (45, 'dom', [55, 61, 65]),
    'Dm9':    (38, 'min', [53, 57, 60, 64]),
    'Gm9':    (43, 'min', [53, 57, 58, 62]),
    'C13':    (36, 'dom', [52, 57, 58, 62]),
    'Bbmaj9': (46, 'maj', [57, 60, 62, 65]),
    'Am7':    (45, 'min', [55, 60, 62, 64]),
    'Gm7':    (43, 'min', [53, 58, 62, 65]),
    'C7sus':  (36, 'dom', [53, 58, 62, 67]),
    'C7':     (36, 'dom', [52, 58, 62]),
}
PA = [[('Fmaj9', 0, 4)], [('Em7b5', 0, 2), ('A7', 2, 2)],
      [('Dm9', 0, 4)], [('Gm9', 0, 2), ('C13', 2, 2)]]
PB = [[('Bbmaj9', 0, 4)], [('Am7', 0, 4)],
      [('Gm7', 0, 4)], [('C7sus', 0, 2), ('C7', 2, 2)]]
PC = [[('Dm9', 0, 4)], [('Bbmaj9', 0, 4)],
      [('Am7', 0, 4)], [('Gm9', 0, 2), ('C13', 2, 2)]]
FORM = PA * 4 + PB * 2 + PC * 2 + PA * 2          # 40 bars

# themes: (beat from phrase start, note, length in beats)
A1 = [(0.5, 72, .5), (1, 76, .5), (1.5, 79, 1), (2.5, 81, .5), (3, 79, .5), (3.5, 76, .5),
      (4, 74, 1), (5, 70, .5), (5.5, 74, .5), (6, 73, 1), (7, 76, .5), (7.5, 79, .5),
      (8, 77, 1.5), (9.5, 76, .5), (10, 74, .5), (10.5, 69, 1), (11.5, 72, .5),
      (12, 70, .5), (12.5, 74, .5), (13, 77, 1), (14, 76, .5), (14.5, 74, .5), (15, 69, 1)]
A2 = [(0.5, 72, .5), (1, 76, .5), (1.5, 79, .5), (2, 81, .5), (2.5, 84, 1), (3.5, 81, .5),
      (4, 79, 1), (5, 74, .5), (5.5, 76, .5), (6, 73, .5), (6.5, 76, .5), (7, 76, .5), (7.5, 79, .5),
      (8, 81, 1), (9, 79, .5), (9.5, 77, .5), (10, 76, 1), (11, 74, .5), (11.5, 72, .5),
      (12, 74, 1), (13, 70, .5), (13.5, 69, .5), (14, 67, 1), (15, 64, .5), (15.5, 67, .5)]
B1 = [(0, 74, .5), (.5, 77, .5), (1.5, 81, .5), (2, 79, .5), (2.5, 77, .5), (3, 74, 1),
      (4.5, 72, .5), (5, 76, .5), (5.5, 79, .5), (6, 76, .5), (6.5, 72, .5), (7, 69, 1),
      (8, 70, .5), (8.5, 74, .5), (9, 77, .5), (9.5, 81, 1), (10.5, 79, .5), (11, 77, 1),
      (12, 79, 1), (13, 77, .5), (13.5, 79, .5), (14, 76, 1.5), (15.5, 72, .5)]
B2 = [(0, 77, 1.5), (1.5, 74, .5), (2, 72, .5), (2.5, 69, 1.5),
      (4, 72, 1.5), (5.5, 76, .5), (6, 79, 1), (7, 76, 1),
      (8, 74, 1), (9, 77, 1), (10, 81, 1), (11, 79, .5), (11.5, 77, .5),
      (12, 77, 1), (13, 79, 1), (14, 76, 1), (15, 72, .5), (15.5, 74, .5)]
BRK = [(0, 81, 2), (2, 79, 1), (3, 77, 1), (4, 77, 3), (7, 76, 1),
       (8, 76, 2), (10, 72, 1), (11, 74, 1), (12, 70, 1), (13, 69, 1), (14, 67, 1.5), (15.5, 69, .5)]


def swing(beat):
    whole = math.floor(beat + 1e-9)
    frac = beat - whole
    if abs(frac - 0.5) < 1e-6:
        frac += SWING
    elif abs(frac - 0.25) < 1e-6 or abs(frac - 0.75) < 1e-6:
        frac += SWING / 2
    return whole + frac


def at(bar, beat):
    return INTRO + (bar * 4 + swing(beat)) * BEAT


class Song:
    def __init__(self, seed):
        self.notes = []
        self.rng = random.Random(seed)

    def note(self, ch, sec, key, vel, dur, jit=0.006, vj=5):
        r = self.rng
        if jit:
            sec += max(-2.5 * jit, min(2.5 * jit, r.gauss(0, jit)))
        vel = int(max(1, min(127, vel + r.randint(-vj, vj))))
        self.notes.append((max(0.0, sec), ch, key, vel, max(0.03, dur)))

    def chord(self, ch, sec, keys, vel, dur, strum=0.012, jit=0.006):
        base = sec + (self.rng.gauss(0, jit) if jit else 0)
        for i, k in enumerate(keys):
            self.note(ch, base + i * strum, k, vel - 2 * i, dur - i * strum, jit=0.0015)

    def phrase(self, ch, bar, notes, vel, shift=0, accent=True):
        for b, k, d in notes:
            v = vel + (6 if accent and abs(b - round(b)) < 1e-6 else 0)
            start = at(bar, b)
            end = at(bar, b + d)
            self.note(ch, start, k + shift, v, (end - start) * 0.92)


# ---------------------------------------------------------------- the parts

def sting(s):
    fmaj = [53, 57, 60, 64, 67]
    s.note(DR, 0.02, SWIRL, 34, 1.0, jit=0)
    s.note(PAD, 0.0, 53, 46, 3.0, jit=0)
    for k in [57, 60, 64]:
        s.note(PAD, 0.0, k, 46, 3.0, jit=0)
    for i, k in enumerate([72, 77, 81, 84]):            # rising vibes run
        s.note(VIB, 0.28 + i * 0.14, k, 56 + 5 * i, 0.6, jit=0.004)
    land = 0.95                                          # the logo lands here
    s.chord(EP, land, fmaj, 70, 2.4, strum=0.02, jit=0)
    s.note(BASS, land, 41, 88, 2.3, jit=0)
    s.note(VIB, land, 88, 72, 2.6, jit=0)
    s.note(CEL, land + 0.01, 89, 52, 1.6, jit=0)
    s.note(DR, land, KICK, 66, 0.3, jit=0)
    s.note(DR, land, BELL, 40, 1.0, jit=0)
    for t, k, v in [(1.55, 79, 58), (1.72, 84, 64)]:     # little "ta-da" tag
        s.note(MAR, t, k, v, 0.4, jit=0.003)
        s.note(KAL, t + 0.005, k, v - 10, 0.5, jit=0.003)


def timeline():
    out = []
    for bar, spec in enumerate(FORM):
        for name, b, ln in spec:
            out.append((bar, b, ln, name))
    return out


def ep_part(s, tl):
    # (beat, length in beats, velocity); lengths run into the next hit so the
    # comping never leaves a hole
    for i, (bar, b, ln, name) in enumerate(tl):
        keys = CHORDS[name][2]
        if 24 <= bar < 32:
            hits = [(0, ln, 54)]
        elif bar >= 32:
            hits = [(0, 1.62, 64), (1.5, 1.05, 48), (2.5, .8, 54), (3.25, .75, 40)] if ln == 4 \
                else [(0, 1.62, 62), (1.5, .5, 46)]
        elif bar >= 16:
            hits = [(0, 1.62, 60), (1.5, 1.5, 48), (3, 1.0, 50)] if ln == 4 \
                else [(0, 1.62, 60), (1.5, .5, 44)]
        else:
            hits = [(0, 2.62, 62), (2.5, .55, 46), (3, 1.0, 50)] if ln == 4 \
                else [(0, 1.62, 60), (1.5, .5, 44)]
        for hb, hd, hv in hits:
            start = at(bar, b + hb)
            end = INTRO + (bar * 4 + b + hb + hd) * BEAT
            s.chord(EP, start, keys, hv, end - start,
                    strum=s.rng.choice([0.008, 0.012, 0.018]))


def bass_part(s, tl):
    for i, (bar, b, ln, name) in enumerate(tl):
        r, q, _ = CHORDS[name]
        nxt = CHORDS[tl[i + 1][3]][0] if i + 1 < len(tl) else 41
        third = r + (3 if q == 'min' else 4)
        fifth = r + 7
        appr = nxt - 1 if s.rng.random() < 0.7 else nxt + 1
        if 16 <= bar < 24:                      # walking quarters in the bridge
            pat = [(0, r, .9, 86), (1, third, .9, 72), (2, fifth, .9, 76), (3, appr, .9, 70)] \
                if ln == 4 else [(0, r, .9, 86), (1, fifth, .9, 72)]
        elif 24 <= bar < 28:
            pat = [(0, r, 2.4, 80), (2.5, fifth, 1.2, 64)] if ln == 4 \
                else [(0, r, 1.8, 78)]
        elif ln == 4:
            pat = [(0, r, 1.45, 88), (1.5, fifth, .45, 70), (2.5, r, .45, 72),
                   (3, fifth if s.rng.random() < .5 else r + 12, .4, 62), (3.5, appr, .4, 68)]
        elif b == 0:
            pat = [(0, r, 1.0, 86), (1.5, fifth, .4, 68)]
        else:
            pat = [(0, r, 1.0, 84), (1.5, appr, .4, 66)]
        for pb, k, d, v in pat:
            start = at(bar, b + pb)
            s.note(BASS, start, k, v, d * BEAT, jit=0.005)


def drums_bar(s, bar, style, shaker=False, fill=False):
    def hit(beat, key, vel, dur=0.2):
        s.note(DR, at(bar, beat), key, vel, dur, jit=0.004, vj=4)

    upto = 2 if fill else 4
    if style == 'intro':
        hit(0, SWIRL, 38, 1.0)
        hit(2, SWIRL, 34, 1.0)
        if bar == 0:
            hit(0, KICK, 58)
        for e in range(upto * 2):
            hit(e / 2, HAT, 26 if e % 2 == 0 else 18)
    elif style in ('light', 'full', 'brk2'):
        hit(0, KICK, 74 if style == 'full' else 62)
        if style == 'full':
            hit(2.5, KICK, 56)
            if s.rng.random() < 0.35:
                hit(1.75, KICK, 40)
        for b in (1, 3):
            if b < upto:
                hit(b, SLAP if style == 'full' else TAP, 64 if style == 'full' else 52)
        if style == 'full' and not fill:
            hit(2.75, TAP, 24)
        for e in range(upto * 2):
            hit(e / 2, HAT, 32 if e % 2 == 0 else 22)
        if style != 'full':
            hit(0, SWIRL, 26, 1.0)
    elif style == 'ride':
        hit(0, KICK, 70)
        hit(2.5, KICK, 52)
        for b in (1, 3):
            if b < upto:
                hit(b, SLAP, 60)
                hit(b, PHAT, 30)
        for b in range(upto):
            hit(b, RIDE, 32 if b % 2 == 0 else 28, 0.6)
            if b in (1, 3):
                hit(b + 0.5, RIDE, 20, 0.3)
    elif style == 'brk':
        hit(0, SWIRL, 40, 1.0)
        hit(2, SWIRL, 34, 1.0)
        for e in range(upto * 2):
            hit(e / 2, HAT, 22 if e % 2 == 0 else 15)
    if shaker:
        for e in range(16):
            hit(e / 4, SHAKER, 22 if e % 2 == 0 else 14)
    if fill:
        for j, b in enumerate([2, 2.5, 3, 3.25, 3.5, 3.75]):
            hit(b, TAP, 30 + j * 6)
        hit(3.5, KICK, 46)


def drum_part(s):
    for bar in range(BODY_BARS):
        fill = bar in (15, 23, 31, 39)
        if bar < 2:
            drums_bar(s, bar, 'intro')
        elif bar < 4:
            drums_bar(s, bar, 'light')
        elif bar < 16:
            drums_bar(s, bar, 'full', shaker=bar >= 8, fill=fill)
        elif bar < 24:
            drums_bar(s, bar, 'ride', fill=fill)
        elif bar < 28:
            drums_bar(s, bar, 'brk')
        elif bar < 32:
            drums_bar(s, bar, 'brk2', shaker=True, fill=fill)
        else:
            drums_bar(s, bar, 'full', shaker=True, fill=fill)
    s.note(DR, at(16, 0), CRASH, 34, 1.5, jit=0)
    s.note(DR, at(32, 0), CRASH, 36, 1.5, jit=0)
    s.note(DR, at(24, 0), BELL, 30, 1.0, jit=0)


def marimba_roll(s, bar, notes, vel, shift):
    """Theme on marimba; long notes become soft 16th rolls, as a player would."""
    for b, k, d in notes:
        start = at(bar, b)
        if d >= 1:
            n = int(d * 4)
            for j in range(n):
                t = start + j * BEAT / 4
                s.note(MAR, t, k + shift, vel - (0 if j == 0 else 14 + 2 * (j % 2)), BEAT / 4, jit=0.003)
        else:
            s.note(MAR, start, k + shift, vel + (5 if abs(b - round(b)) < 1e-6 else 0),
                   (at(bar, b + d) - start) * 0.9)


def lead_parts(s):
    s.phrase(VIB, 4, A1, 74)
    s.phrase(VIB, 8, A2, 76)
    marimba_roll(s, 12, A1, 72, -12)
    s.phrase(MAR, 16, B1, 74)
    s.phrase(VIB, 20, B2, 72)
    s.phrase(MAR, 20, B2, 52, shift=-12, accent=False)
    s.phrase(VIB, 28, BRK, 66)
    s.phrase(VIB, 32, A1, 76)
    s.phrase(MAR, 32, A1, 50, shift=-12, accent=False)
    s.phrase(VIB, 36, A2, 78)
    s.phrase(MAR, 36, A2, 52, shift=-12, accent=False)
    s.note(CEL, at(32, 0), 89, 40, 1.2, jit=0)


def kalimba_part(s, tl):
    order = [0, 2, 1, 3, 2, 0, 3, 1]
    for bar, b, ln, name in tl:
        if not 24 <= bar < 32:
            continue
        tones = [k + 12 for k in CHORDS[name][2]]
        steps = int(ln * 2)
        for e in range(steps):
            if bar >= 28 and e % 2 == 1:
                continue                       # thinner once the vibes come in
            k = tones[order[(e + int(b * 2)) % 8] % len(tones)]
            v = 72 if e % 2 == 0 else 58
            s.note(KAL, at(bar, b + e / 2), k, v, BEAT * 0.9, jit=0.005)


def pad_part(s, tl):
    for bar, b, ln, name in tl:
        start = at(bar, b)
        end = at(bar, b + ln)
        vel = 44 if bar >= 24 else 30          # a whisper under the first half
        for k in CHORDS[name][2]:
            s.note(PAD, start, k, vel, end - start + 0.05, jit=0)


def pickup(s):
    """Full track only: carries the sting into the groove so there is no dip."""
    for k in [53, 57, 60, 64]:
        s.note(PAD, 2.9, k, 34, 1.25, jit=0)
    s.note(DR, 3.3, SWIRL, 30, 0.7, jit=0)
    s.note(BASS, at(-1, 3), 48, 62, 0.4, jit=0)       # C ...
    s.note(BASS, at(-1, 3.5), 40, 66, 0.4, jit=0)     # E ... into F on the downbeat
    s.note(DR, at(-1, 3.5), TAP, 26, 0.2, jit=0)


def ending(s):
    t = END_AT
    s.chord(EP, t, [53, 57, 60, 64, 67, 72], 66, 3.6, strum=0.035, jit=0)
    s.note(BASS, t, 41, 84, 3.4, jit=0)
    s.note(BASS, t, 29, 50, 3.4, jit=0)
    for k in [53, 57, 60, 64]:
        s.note(PAD, t, k, 46, 3.0, jit=0)
    s.note(VIB, t, 77, 72, 3.6, jit=0)
    for i, k in enumerate([81, 84, 88]):
        s.note(VIB, t + 0.32 + i * 0.16, k, 60 - 4 * i, 3.2, jit=0.003)
    s.note(CEL, t + 0.8, 89, 42, 2.0, jit=0)
    s.note(DR, t, KICK, 60, 0.3, jit=0)
    s.note(DR, t, CRASH, 30, 2.0, jit=0)
    s.note(DR, t, SWIRL, 30, 1.0, jit=0)


def build_full():
    s = Song(seed=96)
    sting(s)
    pickup(s)
    tl = timeline()
    ep_part(s, tl)
    bass_part(s, tl)
    drum_part(s)
    lead_parts(s)
    kalimba_part(s, tl)
    pad_part(s, tl)
    ending(s)
    return s


def build_sting():
    s = Song(seed=96)
    sting(s)
    return s


# ---------------------------------------------------------------- MIDI writer

def vlq(n):
    out = [n & 0x7F]
    n >>= 7
    while n:
        out.append((n & 0x7F) | 0x80)
        n >>= 7
    return bytes(reversed(out))


def mtrk(events):
    events.sort(key=lambda e: (e[0], e[1]))
    data = bytearray()
    last = 0
    for tick, _, b in events:
        data += vlq(tick - last) + b
        last = tick
    data += b'\x00\xff\x2f\x00'
    return b'MTrk' + struct.pack('>I', len(data)) + bytes(data)


def tick(sec):
    return int(round(sec * BPM / 60.0 * PPQ))


NAMES = {EP: 'Rhodes', BASS: 'Bass', VIB: 'Vibes', MAR: 'Marimba', PAD: 'Pad',
         KAL: 'Kalimba', CEL: 'Celesta', DR: 'Brushes'}


def write_midi(path, song, end_sec):
    conductor = [
        (0, 0, b'\xff\x03' + vlq(len(b'Pawchive film')) + b'Pawchive film'),
        (0, 0, b'\xff\x51\x03' + struct.pack('>I', int(60_000_000 / BPM))[1:]),
        (0, 0, b'\xff\x58\x04\x04\x02\x18\x08'),
        (0, 0, b'\xff\x59\x02\x00\x00'),
        (tick(INTRO), 0, b'\xff\x06\x04body'),
        (tick(END_AT), 0, b'\xff\x06\x06ending'),
        (tick(end_sec), 0, b'\xff\x06\x03end'),
    ]
    tracks = [mtrk(conductor)]
    by_ch = {}
    for n in song.notes:
        by_ch.setdefault(n[1], []).append(n)
    for ch in sorted(SETUP):
        prog, vol, pan, rev, cho = SETUP[ch]
        nm = NAMES[ch].encode()
        ev = [(0, 0, b'\xff\x03' + vlq(len(nm)) + nm)]
        ev += [(0, 0, bytes([0xC0 | ch, prog])),
               (0, 0, bytes([0xB0 | ch, 7, vol])),
               (0, 0, bytes([0xB0 | ch, 10, pan])),
               (0, 0, bytes([0xB0 | ch, 91, rev])),
               (0, 0, bytes([0xB0 | ch, 93, cho]))]
        notes = sorted(by_ch.get(ch, []))
        # no overlapping copies of one key on one channel: cut the earlier one
        nxt_on = {}
        fixed = []
        for sec, _, key, vel, dur in reversed(notes):
            end = sec + dur
            if key in nxt_on:
                end = min(end, nxt_on[key] - 0.004)
            nxt_on[key] = sec
            fixed.append((sec, key, vel, max(end, sec + 0.02)))
        for sec, key, vel, end in fixed:
            t0, t1 = tick(sec), max(tick(end), tick(sec) + 1)
            ev.append((t0, 2, bytes([0x90 | ch, key, vel])))
            ev.append((t1, 1, bytes([0x80 | ch, key, 0])))
        tracks.append(mtrk(ev))
    hdr = b'MThd' + struct.pack('>IHHH', 6, 1, len(tracks), PPQ)
    Path(path).write_bytes(hdr + b''.join(tracks))


# ---------------------------------------------------------------- audio

def run(cmd, **kw):
    return subprocess.run(cmd, check=True, capture_output=True, **kw)


def render(mid, wav):
    run(['fluidsynth', '-ni', '-q', '-g', '0.5', '-r', str(SR), '-O', 'float', '-T', 'wav',
         '-o', 'synth.reverb.room-size=0.55', '-o', 'synth.reverb.level=0.75',
         '-o', 'synth.reverb.damp=0.4', '-o', 'synth.polyphony=256',
         '-F', str(wav), SF2, str(mid)])


def load(path):
    raw = run(['ffmpeg', '-v', 'error', '-i', str(path), '-f', 'f32le', '-ac', '2',
               '-ar', str(SR), '-']).stdout
    return np.frombuffer(raw, dtype='<f4').reshape(-1, 2).astype(np.float64)


def wobble(x):
    """Gentle tape wobble: a slowly drifting delay of under a millisecond."""
    n = len(x)
    t = np.arange(n) / SR
    d = 0.0006 * np.sin(2 * np.pi * 0.33 * t) + 0.00025 * np.sin(2 * np.pi * 1.7 * t + 1.1)
    src = (t - d - 0.001) * SR
    idx = np.arange(n)
    return np.stack([np.interp(src, idx, x[:, c]) for c in range(2)], axis=1)


GROUPS = {'bass': [BASS], 'drums': [DR], 'keys': [EP, VIB, MAR, PAD, KAL, CEL]}
# soft-clip knee as a multiple of the stem's typical (95th percentile) peak
GROUP_DRIVE = {'bass': 0.85, 'drums': 0.7, 'keys': 1.0}


def rms(x):
    on = np.abs(x).max(axis=1) > 1e-4
    return float(np.sqrt(np.mean(x[on] ** 2))) if on.any() else 0.0


def typical_peak(x):
    w = SR // 100
    n = len(x) // w
    p = np.abs(x[:n * w]).max(axis=1).reshape(n, w).max(axis=1)
    return float(np.percentile(p[p > 1e-4], 95))


def shape(x, ref):
    """tanh soft clip: linear well below ref, rounds peaks off towards ref."""
    return ref * np.tanh(x / ref)


def saturate(x, scale):
    """Soft tape-ish saturation; scale maps the full track's peak to 1."""
    return np.tanh(1.3 * x * scale) / np.tanh(1.3) * 0.5   # peak -6 dBFS into the chain


def fit(x, seconds, fade_in=0.0, fade_out=None):
    n = int(round(seconds * SR))
    if len(x) < n:
        x = np.vstack([x, np.zeros((n - len(x), 2))])
    x = x[:n].copy()
    if fade_in:
        k = int(fade_in * SR)
        x[:k] *= (np.sin(np.linspace(0, np.pi / 2, k)) ** 2)[:, None]
    if fade_out:
        a, b = int(fade_out[0] * SR), int(fade_out[1] * SR)
        x[a:b] *= (np.cos(np.linspace(0, np.pi / 2, b - a)) ** 2)[:, None]
        x[b:] = 0
    return x


def chain(x, out, gain_db, tmp, limit=True):
    x.astype('<f4').tofile(tmp)
    lim = 10 ** ((PEAK_DB - 0.2) / 20)
    af = ('highpass=f=30:p=2,lowpass=f=11000:p=2,'
          'acompressor=threshold=-22dB:ratio=2.5:attack=25:release=280:knee=6:makeup=1,'
          f'volume={gain_db:.3f}dB')
    if limit:   # fast look-ahead limiter: shaves transients, latency compensated
        af += f',alimiter=limit={lim:.5f}:attack=1.5:release=30:level=0:latency=1'
    run(['ffmpeg', '-v', 'error', '-y', '-f', 'f32le', '-ar', str(SR), '-ac', '2', '-i', str(tmp),
         '-af', af, '-c:a', 'pcm_s24le', str(out)])


def limiter_report(a, b):
    """How hard the limiter worked: share of 10 ms windows reduced by more than N dB."""
    w = SR // 100
    n = min(len(a), len(b)) // w
    pa = np.abs(a[:n * w]).max(1).reshape(n, w).max(1)
    pb = np.abs(b[:n * w]).max(1).reshape(n, w).max(1)
    on = pa > 1e-3
    gr = 20 * np.log10(pa[on] / np.maximum(pb[on], 1e-9))
    return ', '.join(f'>{t} dB {np.mean(gr > t) * 100:.1f}%' for t in (1, 2, 3, 6))


def loudness(path):
    p = subprocess.run(['ffmpeg', '-hide_banner', '-i', str(path), '-af',
                        'loudnorm=print_format=json', '-f', 'null', '-'],
                       capture_output=True, text=True)
    txt = p.stderr
    j = json.loads(txt[txt.rindex('{'):txt.rindex('}') + 1])
    return float(j['input_i']), float(j['input_tp']), float(j['input_lra'])


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    work = OUT / '_work'
    work.mkdir(exist_ok=True)

    full = build_full()
    write_midi(OUT / 'music.mid', full, LENGTH + 1.0)
    st = build_sting()
    write_midi(OUT / 'intro_sting.mid', st, 4.6)

    # Render bass, brushes and everything else apart so each can be shaped on
    # its own: the plucked bass and the brushes carry most of the peaks, and a
    # little tape-style saturation on them keeps the bed even without a hard
    # limiter. The sting reuses the full track's settings so its level matches.
    stems_full, stems_sting = {}, {}
    for g, chans in GROUPS.items():
        for song, name, end, store in ((full, 'music', LENGTH + 1.0, stems_full),
                                       (st, 'sting', 4.6, stems_sting)):
            part = Song(0)
            part.notes = [n for n in song.notes if n[1] in chans]
            write_midi(work / f'{name}_{g}.mid', part, end)
            render(work / f'{name}_{g}.mid', work / f'{name}_{g}.wav')
            store[g] = load(work / f'{name}_{g}.wav')
    n_full = max(len(v) for v in stems_full.values())
    n_st = max(len(v) for v in stems_sting.values())
    xm = np.zeros((n_full, 2))
    xs = np.zeros((n_st, 2))
    for g, drive in GROUP_DRIVE.items():
        a, b = stems_full[g], stems_sting[g]
        ref = typical_peak(a) * drive
        shaped = shape(a, ref)
        match = rms(a) / (rms(shaped) + 1e-12)        # keep the stem's level
        xm[:len(a)] += shaped * match
        xs[:len(b)] += shape(b, ref) * match

    xm = wobble(xm)
    xs = wobble(xs)
    scale = 1.0 / (np.max(np.abs(xm)) + 1e-12)   # same scale for both, so the
    xm = fit(saturate(xm, scale), LENGTH,           # sting keeps its in-track level
             fade_in=0.35, fade_out=(105.9, LENGTH))
    xs = fit(saturate(xs, scale), 4.0, fade_in=0.35, fade_out=(3.3, 4.0))

    gain = 0.0
    for _ in range(8):
        chain(xm, OUT / 'music.wav', gain, work / 'pre.f32')
        i, tp, lra = loudness(OUT / 'music.wav')
        print(f'gain {gain:+.2f} dB -> I {i:.2f} LUFS, TP {tp:.2f} dBTP, LRA {lra:.1f}')
        if abs(i - TARGET_LUFS) < 0.1:
            break
        gain += (TARGET_LUFS - i) * 1.15
    chain(xm, work / 'nolimit.wav', gain, work / 'pre.f32', limit=False)
    print('limiter gain reduction:', limiter_report(load(work / 'nolimit.wav'), load(OUT / 'music.wav')))
    chain(xs, OUT / 'intro_sting.wav', gain, work / 'pre.f32')

    for f in work.iterdir():
        f.unlink()
    work.rmdir()
    print('done:', OUT / 'music.wav', OUT / 'intro_sting.wav')


if __name__ == '__main__':
    main()
