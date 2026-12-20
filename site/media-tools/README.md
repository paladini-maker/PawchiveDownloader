# Remaking the site's pictures and film

Everything in `site/media/` comes from the scripts in this folder: the
screenshots of the demo, and the film with its music, clicks and voice-over.
This page says what to install and what to run, in order.

It was all made on Ubuntu 24.04. Other Linux systems should work if they have
the same packages; Windows and macOS don't have WebKitGTK, which the
screenshots and the film's footage are recorded in.

## What to install

System packages:

```sh
sudo apt install blender ffmpeg fluidsynth fluid-soundfont-gm xvfb \
  webkit2gtk-driver gir1.2-webkit2-4.1 fonts-noto-cjk
```

- Blender renders the film's intro and outro (Blender 4.0 from apt works).
- FluidSynth plays the music, with the FluidR3 GM soundfont from
  `fluid-soundfont-gm` (`music.py` looks for it at
  `/usr/share/sounds/sf2/FluidR3_GM.sf2`).
- ffmpeg records the screen and puts the film together.
- xvfb, the WebKit driver and the CJK fonts are for driving the demo in
  WebKitGTK, the engine the app uses on Linux, without a screen.

Python packages:

```sh
pip install selenium Pillow numpy
# only for the voice-over:
pip install kokoro-onnx==0.6.1 "misaki[ja,zh]" soundfile
```

The site itself needs Node and pnpm, as in `site/README.md`.

## The voice model (download it yourself)

The voice-over uses Kokoro v1.0, run locally through kokoro-onnx. The model
files are big (the main one is about 310 MB), so they are not in this
repository. Get them from the kokoro-onnx release called **model files v1.0**
(tag `model-files-v1.0`):

https://github.com/thewh1teagle/kokoro-onnx/releases/tag/model-files-v1.0

Download `kokoro-v1.0.onnx` and `voices-v1.0.bin` into a folder outside the
repository, for example `~/kokoro`, and point `KOKORO_DIR` at it. The
smaller fp16 and int8 versions in the same release were not tried.

The Kokoro weights are Apache-2.0 (see the Kokoro-82M model's own page on
Hugging Face). The voice used for each language is listed in
`site/media/film/voice.json`. Kokoro has no German, Russian or Korean voice,
so those languages get captions only.

## Run order

Work files (frames, recordings, sounds) go to `site/.media-work/`, which git
ignores. Run everything from the repository root.

1. Build the site and serve it. The scripts drive the demo from
   `site/dist/demo`, which uses demo data and never touches the real sites.

   ```sh
   node site/build.mjs
   python3 -m http.server 8811 -d site/dist &
   ```

2. Screenshots, in every language or the ones you name. `ONLY=looks` redoes
   just the hero picture in each look, `ONLY=bridge` just the extension
   picture.

   ```sh
   GDK_SCALE=2 xvfb-run -a -s "-screen 0 3400x2400x24" \
     python3 site/media-tools/shots.py [en ja ...]
   ```

3. The film's app footage. The steps of the tour are in `film/tour.py`;
   `--dry` saves a picture at each step instead of recording.

   ```sh
   GDK_SCALE=2 xvfb-run -a -s "-screen 0 2800x1800x24" \
     python3 site/media-tools/film/footage.py site/.media-work/film/footage
   ```

4. The intro and outro. They use `assets/icon-1024.png`, which
   `pnpm icons` renders from `scripts/draw-icon.py`.

   ```sh
   blender -b --factory-startup --python site/media-tools/film/blender/intro.py
   blender -b --factory-startup --python site/media-tools/film/blender/outro.py
   ```

5. The music and the click sounds, then a check of their levels.

   ```sh
   python3 site/media-tools/film/audio/music.py
   python3 site/media-tools/film/audio/sfx.py
   python3 site/media-tools/film/audio/check_audio.py
   ```

6. Put the film together. This writes `site/media/film/film.mp4`,
   `poster.webp` and `film.json` (the chapter and caption times).

   ```sh
   python3 site/media-tools/film/assemble.py site/.media-work/film
   ```

7. The voice-over, once per voiced language, with that language's voice from
   `voice.json`. Each run writes `site/media/film/film-<lang>.mp4`. It reads
   the words from `film.cues` in `site/content/<lang>.json` and speeds a line
   up a little when it would run into the next one.

   ```sh
   KOKORO_DIR=~/kokoro python3 site/media-tools/film/voice/narrate.py en af_heart
   KOKORO_DIR=~/kokoro python3 site/media-tools/film/voice/narrate.py ja jf_alpha
   # zh_CN zf_xiaoxiao, es ef_dora, fr ff_siwis, pt_BR pf_dora
   ```

   `voice/cue.py` speaks a single line, handy for trying a voice.

8. Build the site again. The build makes the captions for all nine
   languages from `film.json` and each language's `film.cues`, so changing a
   caption only needs this step (and step 7 for voiced languages).

If you change the tour, the times in `film.json` change with it, and the
voice-over has to be made again for every voiced language.

## Not made by a script

The link preview picture, `site/static/og.png` (1200 x 630), is a saved
image with nothing here to remake it. Edit or replace it by hand.
