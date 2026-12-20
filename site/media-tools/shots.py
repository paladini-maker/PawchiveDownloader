"""Screenshots of the live demo for the website, in every language.

Runs the demo (site/dist/demo) in WebKitGTK, the engine the app itself uses
on Linux, at twice the pixel density. Needs xvfb-run, WebKitWebDriver,
selenium and Pillow:

  python3 -m http.server 8811 -d site/dist &
  GDK_SCALE=2 xvfb-run -a -s "-screen 0 3400x2400x24" python3 site/media-tools/shots.py [locales...]

ONLY=bridge redoes the extension picture; ONLY=looks takes the hero picture in
every look but the Sticker pack.
"""
import io
import os
import sys
import time
from pathlib import Path

from PIL import Image
from selenium import webdriver
from selenium.webdriver.common.by import By
from selenium.webdriver.common.keys import Keys
from selenium.webdriver.webkitgtk.options import Options
from selenium.webdriver.webkitgtk.service import Service

BASE = 'http://127.0.0.1:8811/demo/'
OUT = Path(__file__).resolve().parent.parent / 'media' / 'shots'
LOCALES = sys.argv[1:] or ['en', 'ja', 'ko', 'zh_CN', 'es', 'pt_BR', 'ru', 'de', 'fr']
ONLY = os.environ.get('ONLY', '')
CREATOR = 'https://pawchive.pw/patreon/user/48151623'

opts = Options()
opts.binary_location = '/usr/lib/x86_64-linux-gnu/webkit2gtk-4.1/MiniBrowser'
opts.add_argument('--automation')
d = webdriver.WebKitGTK(options=opts, service=Service('/usr/bin/WebKitWebDriver'))


def size(w, h):
    """Makes the page itself w by h CSS pixels."""
    d.set_window_rect(0, 0, w, h)
    time.sleep(0.4)
    iw, ih = d.execute_script('return [innerWidth, innerHeight]')
    d.set_window_rect(0, 0, w + (w - iw), h + (h - ih))
    time.sleep(0.4)


def load(query, hash_=''):
    d.get('about:blank')
    d.get(f'{BASE}?{query}{hash_}')
    time.sleep(3)


def open_creator():
    for _ in range(20):
        found = d.find_elements(By.CSS_SELECTOR, 'input.selectable')
        if found:
            break
        time.sleep(0.5)
    else:
        raise RuntimeError(f'no link bar on {d.current_url}')
    field = found[0]
    field.click()
    field.send_keys(CREATOR)
    field.send_keys(Keys.ENTER)
    time.sleep(2.5)
    d.execute_script('document.activeElement && document.activeElement.blur()')


def pass_setup():
    """Allows what the Android setup screen asks for, then moves past it."""
    for _ in range(12):
        if not d.find_elements(By.CSS_SELECTOR, '.setup'):
            return
        go = d.find_elements(By.CSS_SELECTOR, '.setup footer button')[0]
        if go.is_enabled():
            go.click()
        else:
            d.find_elements(By.CSS_SELECTOR, '.setup .action button')[0].click()
        time.sleep(0.8)
    raise RuntimeError('setup screen did not close')


def bridge_on():
    """Turns the browser extension setting on, so the pairing shows."""
    d.execute_script(
        "const s = document.getElementById('s-bridge');"
        "s.querySelector('[role=switch], input[type=checkbox]')?.click();"
    )
    time.sleep(1)
    d.execute_script("document.getElementById('s-bridge').scrollIntoView({block: 'center'})")
    time.sleep(1.2)


def save(loc, name):
    png = d.get_screenshot_as_png()
    img = Image.open(io.BytesIO(png)).convert('RGB')
    (OUT / loc).mkdir(parents=True, exist_ok=True)
    img.save(OUT / loc / f'{name}.webp', 'WEBP', quality=86, method=6)
    print(loc, name, img.size, flush=True)


for loc in LOCALES:
    q = f'lang={loc}&look=sticker'
    if ONLY == 'looks':
        # The hero picture in every other look, for the site's look switcher.
        size(1440, 900)
        for look in ['ink', 'sketchbook', 'riso', 'blueprint', 'neon', 'standard']:
            load(f'lang={loc}&look={look}')
            open_creator()
            save(loc, f'hero-{look}')
        continue
    if ONLY == 'bridge':
        size(900, 700)
        load(q, '#settings/bridge')
        bridge_on()
        save(loc, 'bridge')
        continue
    size(1440, 900)
    load(q)
    open_creator()
    save(loc, 'hero')

    load(q, '#downloads')
    save(loc, 'demo')

    size(900, 700)
    load(q, '#settings/bridge')
    # The app reads the section from the address only when it navigates.
    bridge_on()
    save(loc, 'bridge')

    size(390, 844)
    pq = f'{q}&platform=android'
    load(pq)
    save(loc, 'phone-setup')
    pass_setup()
    time.sleep(1)
    save(loc, 'phone-start')
    open_creator()
    save(loc, 'phone-creator')
    load(pq, '#downloads')
    pass_setup()
    time.sleep(1)
    save(loc, 'phone-downloads')
    load(pq, '#library')
    pass_setup()
    time.sleep(1)
    save(loc, 'phone-library')

d.quit()
