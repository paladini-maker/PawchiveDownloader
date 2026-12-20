"""Speak one film cue in one language. Usage: cue.py LANG CUE VOICE OUT [speed]"""
import json, os, sys
from pathlib import Path

import soundfile as sf
from kokoro_onnx import Kokoro
lang, cue, voice, out = sys.argv[1:5]
speed = float(sys.argv[5]) if len(sys.argv) > 5 else 1.0
text = json.load(open(Path(__file__).resolve().parents[3] / f'site/content/{lang}.json'))['film']['cues'][cue]
MODELS = Path(os.environ.get('KOKORO_DIR', '.')).expanduser()
k = Kokoro(str(MODELS / 'kokoro-v1.0.onnx'), str(MODELS / 'voices-v1.0.bin'))
if lang == 'ja':
    from misaki import ja
    r = ja.JAG2P()(text); ph = r[0] if isinstance(r, tuple) else r
    a, sr = k.create(ph, voice=voice, speed=speed, is_phonemes=True)
elif lang == 'zh_CN':
    from misaki import zh
    r = zh.ZHG2P()(text); ph = r[0] if isinstance(r, tuple) else r
    a, sr = k.create(ph, voice=voice, speed=speed, is_phonemes=True)
else:
    code = {'en': 'en-us', 'es': 'es', 'fr': 'fr-fr', 'pt_BR': 'pt-br'}[lang]
    a, sr = k.create(text, voice=voice, speed=speed, lang=code)
sf.write(out, a, sr); print(out, round(len(a) / sr, 2), '|', text)
