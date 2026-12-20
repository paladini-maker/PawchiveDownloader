"""Narrates the film in one language and muxes it with the music.

Uses Kokoro v1.0 (Apache-2.0) through kokoro-onnx, run locally. Get the model
files from the kokoro-onnx releases and point KOKORO_DIR at them:

  pip install kokoro-onnx misaki[ja,zh] soundfile numpy
  KOKORO_DIR=~/kokoro python3 site/media-tools/film/voice/narrate.py en af_heart

The voices used are listed in site/media/film/voice.json.
"""
import json, os, sys, subprocess, tempfile
from pathlib import Path
import numpy as np, soundfile as sf
from kokoro_onnx import Kokoro
lang, voice = sys.argv[1], sys.argv[2]
ROOT = Path(__file__).resolve().parents[3]
FILM = ROOT / 'site/media/film'
MODELS = Path(os.environ.get('KOKORO_DIR', '.')).expanduser()
WORK = Path(tempfile.mkdtemp(prefix='film-voice-'))
meta = json.load(open(f'{FILM}/film.json'))
LENGTH = 85.5
cues = meta['cues']
texts = json.load(open(ROOT / f'site/content/{lang}.json'))['film']['cues']
k = Kokoro(str(MODELS / 'kokoro-v1.0.onnx'), str(MODELS / 'voices-v1.0.bin'))
g2p = None
if lang == 'ja':
    from misaki import ja; g2p = ja.JAG2P()
elif lang == 'zh_CN':
    from misaki import zh; g2p = zh.ZHG2P()

import re
SAY = {'6 つ': 'むっつ', '9 つ': 'ここのつ'} if lang == 'ja' else {}
LATIN = re.compile(r'[A-Za-z][A-Za-z0-9-]*(?:\s+[A-Za-z][A-Za-z0-9-]*)*')

def phonemes(text):
    for a, b in SAY.items(): text = text.replace(a, b)
    r = g2p(text); ph = r[0] if isinstance(r, tuple) else r
    for w in LATIN.findall(text):
        pat = r'\s*-\s*'.join(r'\s+'.join(map(re.escape, part.split())) for part in w.split('-'))
        en = k.tokenizer.phonemize(w, 'en-us')
        ph, n = re.subn(pat, ' ' + en + ' ', ph)
        assert n >= 1, (w, ph)
    for a, b in {'、': ',', '，': ',', '。': '.', '：': ':', '；': ';', '！': '!', '？': '?'}.items(): ph = ph.replace(a, b + ' ')
    ph = re.sub(r' +', ' ', ph).strip()
    bad = sorted(set(c for c in ph if c not in k.tokenizer.vocab))
    assert not bad, (bad, ph)
    return ph

def speak(text, speed):
    if g2p:
        return k.create(phonemes(text), voice=voice, speed=speed, is_phonemes=True)
    code = {'en': 'en-us', 'es': 'es', 'fr': 'fr-fr', 'pt_BR': 'pt-br'}[lang]
    return k.create(text, voice=voice, speed=speed, lang=code)

def trim(a, sr, thr=0.01, pad=0.03):
    idx = np.where(np.abs(a) > thr)[0]
    if len(idx) == 0: return a
    s = max(0, idx[0] - int(pad * sr)); e = min(len(a), idx[-1] + int(pad * sr))
    return a[s:e]

SR = 24000
track = np.zeros(int(LENGTH * SR) + SR, dtype=np.float32)
report = []
for i, c in enumerate(cues):
    limit = (cues[i + 1]['start'] if i + 1 < len(cues) else LENGTH) - 0.3
    at = c['start'] + 0.25
    avail = limit - at
    for speed in (1.0, 1.05, 1.10, 1.15, 1.20, 1.25):
        a, sr = speak(texts[c['id']], speed)
        assert sr == SR
        a = trim(np.asarray(a, dtype=np.float32), sr)
        dur = len(a) / sr
        if dur <= avail: break
    fits = dur <= avail
    sf.write(f'{WORK}/{lang}-{c["id"]}.wav', a, sr)
    p = int(at * SR); track[p:p + len(a)] += a
    report.append(dict(ph=phonemes(texts[c['id']]) if g2p else None, id=c['id'], speed=speed, dur=round(dur, 2), avail=round(avail, 2), fits=fits,
                       over=round(max(0, dur - avail), 2)))
track = track[:int(LENGTH * SR)]
vo = f'{WORK}/{lang}-track.wav'
sf.write(vo, track, SR)
out = f'{FILM}/film-{lang}.mp4'
filt = ';'.join([
    '[1:a]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo,apad,atrim=0:85.5,asplit=2[vo][sc]',
    '[0:a]aformat=sample_fmts=fltp:channel_layouts=stereo,apad,atrim=0:85.5[bed]',
    '[bed][sc]sidechaincompress=threshold=0.02:ratio=8:attack=20:release=400[duck]',
    '[duck][vo]amix=inputs=2:normalize=0:weights=1 1.6,loudnorm=I=-16:TP=-1.5,aresample=48000[a]'])
subprocess.run(['ffmpeg', '-y', '-loglevel', 'error', '-i', f'{FILM}/film.mp4', '-i', vo, '-filter_complex', filt,
                '-map', '0:v', '-map', '[a]', '-c:v', 'copy', '-c:a', 'aac', '-b:a', '160k', '-ar', '48000',
                '-t', '85.5', '-movflags', '+faststart', out], check=True)
print(json.dumps(dict(lang=lang, out=out, cues=report)))
