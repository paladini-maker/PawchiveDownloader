# The website

The project's site on GitHub Pages: a home page and a guide in the app's nine languages, with a live demo of the real interface and a short film.

## Build it

From the repository root:

```sh
pnpm install
node site/build.mjs
```

The pages land in `site/dist`. The build also makes the live demo by running `vite build --mode demo`, which uses the app's demo data and never contacts the real sites.

## What's where

- `content/` holds the words, one file per language. `en.json` is the source.
- `static/` holds the stylesheet, the script and the icons.
- `media/` holds the screenshots and the film, made with the tools in `media-tools/`. `media-tools/README.md` says what to install and what to run to make them again.
- `media-tools/shots.py` takes the screenshots from the demo in WebKitGTK.
- `media-tools/film/` makes the film: `blender/` renders the intro and outro, `audio/` writes the music and sounds, `footage.py` records the demo, and `assemble.py` puts it together.
