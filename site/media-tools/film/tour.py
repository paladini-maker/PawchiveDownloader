"""The steps of the film's tour of the demo, run by footage.py (as `f`).
Each beat() starts a chapter and its caption. The caption words are each
language's film.cues in site/content/<lang>.json, keyed by the beat's id."""
from selenium.webdriver.common.keys import Keys


def tour(f):
    f.wait(1.4)
    f.beat('paste')
    f.type_into(f.find(css='input.selectable'), f.CREATOR)
    f.wait(3.0)

    f.beat('pick')
    for i in (0, 1, 2):
        f.click(f.find(css='.row .check', nth=i), dur=0.45, settle=0.45)
    f.wait(0.8)
    f.click(f.find('ZIP archive'), settle=1.3)
    f.click(f.find('Separate files'), settle=0.9)

    f.beat('download')
    f.click(f.find(css='footer .primary, button.primary', nth=0), settle=1.4)
    f.click(f.find('Downloads'), settle=1.6)
    f.click(f.find(css='.card .close button'), dur=0.6, settle=1.4)
    try:
        f.click(f.find('Show 9 items'), settle=2.8)
    except RuntimeError:
        print('no Show 9 items', flush=True)
        f.wait(2.8)

    f.beat('links')
    f.click(f.find('Browse'), settle=1.6)
    f.click(f.find(css='.row button[aria-label="Open post"]', nth=0), settle=2.2)
    f.click(f.find('3 links'), settle=3.6)

    f.beat('library')
    f.click(f.find('Library'), settle=2.0)
    f.click(f.find(css='.tile', nth=1), settle=2.2)
    f.d.switch_to.active_element.send_keys(Keys.ARROW_RIGHT)
    f.wait(1.6)
    f.d.switch_to.active_element.send_keys(Keys.ESCAPE)
    f.wait(0.8)

    f.beat('watch')
    f.click(f.find('Watchlist'), settle=2.6)
    f.click(f.find('Tools'), settle=3.2)

    f.beat('looks')
    f.click(f.find('Settings'), settle=1.6)
    for name in ['Night ink', 'Sketchbook', 'Riso print', 'Blueprint', 'Neon', 'Sticker pack']:
        f.click(f.find(name), dur=0.5, settle=1.3)
    f.wait(0.6)
    f.beat('end')
