#!/usr/bin/env python3
"""Sanity checks for the film audio: format, duration, peak, loudness, and
spectrogram/waveform pictures of the music (nothing here plays audio).

  python3 site/media-tools/film/audio/check_audio.py [out_dir]
"""
import json
import subprocess
import sys
from pathlib import Path

import numpy as np

OUT = Path(sys.argv[1] if len(sys.argv) > 1 else Path(__file__).resolve().parents[3] / '.media-work' / 'film' / 'audio')
SR = 48000


def probe(p):
    j = json.loads(subprocess.run(['ffprobe', '-v', 'error', '-show_streams', '-show_format',
                                   '-of', 'json', str(p)], capture_output=True, text=True).stdout)
    s = j['streams'][0]
    return float(j['format']['duration']), int(s['sample_rate']), int(s['channels']), s['codec_name']


def samples(p):
    raw = subprocess.run(['ffmpeg', '-v', 'error', '-i', str(p), '-f', 'f32le', '-ac', '2', '-'],
                         capture_output=True).stdout
    return np.frombuffer(raw, dtype='<f4').reshape(-1, 2)


def ebur128(p):
    txt = subprocess.run(['ffmpeg', '-hide_banner', '-nostats', '-i', str(p), '-af',
                          'ebur128=peak=true', '-f', 'null', '-'],
                         capture_output=True, text=True).stderr
    summ = txt[txt.rindex('Summary:'):]
    vals = {}
    for line in summ.splitlines():
        line = line.strip()
        for key in ('I:', 'LRA:', 'Peak:'):
            if line.startswith(key):
                vals[key[:-1]] = line.split()[1]
    return vals


def max_short_term(p):
    txt = subprocess.run(['ffmpeg', '-hide_banner', '-nostats', '-i', str(p), '-af',
                          'ebur128', '-f', 'null', '-'], capture_output=True, text=True).stderr
    st = [float(l.split(' S:')[1].split()[0]) for l in txt.splitlines() if ' S:' in l and 't:' in l]
    return max(st) if st else float('nan')


def main():
    for p in sorted(OUT.glob('*.wav')):
        dur, sr, ch, codec = probe(p)
        x = samples(p)
        pk = 20 * np.log10(np.max(np.abs(x)) + 1e-12)
        clipped = int(np.sum(np.abs(x) >= 0.999))
        line = f'{p.name:16s} {dur:8.3f} s  {sr} Hz  {ch} ch  {codec:10s} sample peak {pk:6.2f} dBFS  clipped {clipped}'
        if dur > 3:
            e = ebur128(p)
            line += f"  I {e.get('I')} LUFS  LRA {e.get('LRA')} LU  true peak {e.get('Peak')} dBTP  max short-term {max_short_term(p):.1f} LUFS"
        print(line)

    m = OUT / 'music.wav'
    if m.exists():
        x = samples(m)
        print('\nmusic.wav, RMS per section (dBFS):')
        for a, b, name in [(0, 4, 'intro sting'), (4, 14, 'groove in'), (14, 34, 'vibes theme'),
                           (34, 44, 'marimba theme'), (44, 64, 'bridge'), (64, 84, 'breakdown'),
                           (84, 104, 'last theme'), (104, 106, 'ending ring'), (106, 108, 'fade')]:
            seg = x[int(a * SR):int(b * SR)]
            r = 20 * np.log10(np.sqrt(np.mean(seg.astype(np.float64) ** 2)) + 1e-12)
            print(f'  {a:5.1f}-{b:5.1f} s  {name:14s} {r:6.1f}')
        tail = np.abs(x[-int(0.05 * SR):]).max()
        print(f'  last 50 ms peak: {20 * np.log10(tail + 1e-12):.1f} dBFS')
        subprocess.run(['ffmpeg', '-v', 'error', '-y', '-i', str(m), '-lavfi',
                        'showspectrumpic=s=1600x600:legend=1:scale=log:fscale=lin:stop=16000',
                        str(OUT / 'music_spectrogram.png')], check=True)
        subprocess.run(['ffmpeg', '-v', 'error', '-y', '-i', str(m), '-lavfi',
                        'showwavespic=s=1600x300:split_channels=1:scale=lin',
                        str(OUT / 'music_waveform.png')], check=True)
        print('pictures:', OUT / 'music_spectrogram.png', OUT / 'music_waveform.png')


if __name__ == '__main__':
    main()
