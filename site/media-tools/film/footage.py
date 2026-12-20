"""Records the film's app footage: the live demo driven in WebKitGTK, with
a drawn pointer, grabbed from the X display by ffmpeg.

  python3 -m http.server 8811 -d site/dist &
  GDK_SCALE=2 xvfb-run -a -s "-screen 0 2800x1800x24" \\
    python3 site/media-tools/film/footage.py OUT_DIR [--dry]

Writes OUT_DIR/footage.mkv (2560x1440, 30 fps) and OUT_DIR/beats.json,
the second at which each part of the tour starts, for chapters and captions.
--dry skips the recording and saves a screenshot at each beat instead.
"""
import json
import os
import subprocess
import sys
import time
from pathlib import Path

from selenium import webdriver
from selenium.webdriver.webkitgtk.options import Options
from selenium.webdriver.webkitgtk.service import Service

OUT = Path(sys.argv[1])
DRY = '--dry' in sys.argv
OUT.mkdir(parents=True, exist_ok=True)
W, H = 1440, 810
URL = 'http://127.0.0.1:8811/demo/?lang=en&look=sticker'
CREATOR = 'https://pawchive.pw/patreon/user/48151623'

opts = Options()
opts.binary_location = '/usr/lib/x86_64-linux-gnu/webkit2gtk-4.1/MiniBrowser'
opts.add_argument('--automation')
d = webdriver.WebKitGTK(options=opts, service=Service('/usr/bin/WebKitWebDriver'))
d.set_window_rect(0, 0, W, H)
time.sleep(0.5)
iw, ih = d.execute_script('return [innerWidth, innerHeight]')
d.set_window_rect(0, 0, W + (W - iw), H + (H - ih))
time.sleep(0.5)
rect = d.get_window_rect()
iw, ih = d.execute_script('return [innerWidth, innerHeight]')
assert (iw, ih) == (W, H), (iw, ih)
SCALE = int(os.environ.get('GDK_SCALE', '1'))
# The page sits at the bottom of the window, under the browser's toolbar.
OX = rect['x'] * SCALE + (rect['width'] - W) * SCALE
OY = rect['y'] * SCALE + (rect['height'] - H) * SCALE

d.get(URL)
time.sleep(3)

POINTER = r"""
if (!document.getElementById('film-pointer')) {
  const p = document.createElement('div');
  p.id = 'film-pointer';
  p.innerHTML = '<svg viewBox="0 0 32 32" width="34" height="34"><path d="M5 3 L5 25 L11 19.5 L15.5 29 L19.5 27 L15 18 L23 18 Z" fill="#fff" stroke="#100c22" stroke-width="2.4" stroke-linejoin="round"/></svg>';
  Object.assign(p.style, {position: 'fixed', left: '0', top: '0', zIndex: 2147483647,
    pointerEvents: 'none', transform: 'translate(640px, 420px)',
    transition: 'transform 0.7s cubic-bezier(.45,.05,.25,1)',
    filter: 'drop-shadow(2px 3px 0 #100c22)'});
  const r = document.createElement('div');
  r.id = 'film-ring';
  Object.assign(r.style, {position: 'fixed', left: '0', top: '0', width: '44px', height: '44px',
    margin: '-22px 0 0 -22px', borderRadius: '50%', border: '3px solid #ffb547',
    zIndex: 2147483646, pointerEvents: 'none', opacity: '0'});
  document.documentElement.append(p, r);
}
"""

T0 = None
beats = []
clicks = []
rec = None


def now():
    return time.monotonic() - T0 if T0 else 0.0


def beat(name):
    beats.append({'id': name, 'at': round(now(), 2)})
    print(f'{now():6.2f} {name}', flush=True)
    if DRY:
        d.save_screenshot(str(OUT / f'beat-{len(beats):02d}-{name}.png'))


def wait(s):
    time.sleep(s)


def find(text=None, css=None, within=None, nth=0):
    """The element with exactly this visible text (the smallest one), or a CSS match."""
    js = r"""
    const [text, css, within, nth] = arguments;
    const root = within ? document.querySelector(within) : document;
    if (css) { const all = [...root.querySelectorAll(css)].filter(e => e.offsetParent || e.getClientRects().length); return all[nth] || null; }
    const cands = [...root.querySelectorAll('button, a, label, [role=tab], [role=radio], [role=switch], li, span, div')]
      .filter(e => e.textContent.trim() === text && e.getClientRects().length);
    const hit = cands.filter(e => !cands.some(o => o !== e && e.contains(o)));
    let el = hit[nth] || null;
    while (el && !['BUTTON','A','LABEL'].includes(el.tagName) && !el.getAttribute('role') && el.parentElement && el.parentElement.tagName !== 'BODY') {
      if (getComputedStyle(el).cursor === 'pointer') break;
      el = el.parentElement;
    }
    return el;
    """
    el = d.execute_script(js, text, css, within, nth)
    if el is None:
        raise RuntimeError(f'not found: {text or css}')
    return el


def point(el, dur=0.7):
    d.execute_script(POINTER)
    d.execute_script(
        """const r = arguments[0].getBoundingClientRect();
        const p = document.getElementById('film-pointer');
        p.style.transitionDuration = arguments[1] + 's';
        p.style.transform = `translate(${r.left + Math.min(r.width/2, 60)}px, ${r.top + r.height/2}px)`;""",
        el, dur)
    time.sleep(dur + 0.15)


def click(el, dur=0.7, settle=0.6):
    d.execute_script('arguments[0].scrollIntoView({block: "nearest", behavior: "smooth"})', el)
    time.sleep(0.25)
    point(el, dur)
    d.execute_script(
        """const r = arguments[0].getBoundingClientRect();
        const g = document.getElementById('film-ring');
        g.style.left = (r.left + Math.min(r.width/2, 60)) + 'px'; g.style.top = (r.top + r.height/2) + 'px';
        g.animate([{opacity: .95, transform: 'scale(.35)'}, {opacity: 0, transform: 'scale(1.25)'}], {duration: 420, easing: 'ease-out'});
        arguments[0].click();""", el)
    clicks.append(round(now(), 2))
    time.sleep(settle)


def type_into(el, text, per=0.035):
    from selenium.webdriver.common.keys import Keys
    click(el, settle=0.2)
    for ch in text:
        el.send_keys(ch)
        time.sleep(per)
    time.sleep(0.4)
    el.send_keys(Keys.ENTER)


def scroll(css, by, dur=1.2):
    d.execute_script(
        """const e = document.querySelector(arguments[0]) || document.scrollingElement;
        e.scrollBy({top: arguments[1], behavior: 'smooth'});""", css, by)
    time.sleep(dur)



# --------------------------------------------------------------- record
if not DRY:
    rec = subprocess.Popen(
        ['ffmpeg', '-y', '-loglevel', 'error', '-f', 'x11grab', '-draw_mouse', '0',
         '-framerate', '30', '-video_size', f'{W*SCALE}x{H*SCALE}',
         '-i', f'{os.environ["DISPLAY"]}+{OX},{OY}',
         '-c:v', 'libx264', '-preset', 'ultrafast', '-crf', '10', '-pix_fmt', 'yuv444p',
         str(OUT / 'footage.mkv')],
        stdin=subprocess.PIPE)
    time.sleep(1.0)
T0 = time.monotonic()

d.execute_script(POINTER)
from tour import tour  # noqa: E402  (the steps live in tour.py, beside this file)
tour(sys.modules[__name__])

time.sleep(0.8)
if rec:
    rec.stdin.write(b'q')
    rec.stdin.flush()
    rec.wait(timeout=60)
(OUT / 'beats.json').write_text(json.dumps({'length': round(now(), 2), 'beats': beats, 'clicks': clicks}, indent=1))
d.quit()
