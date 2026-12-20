// Builds the website into site/dist: a home page and a guide in each of the
// app's nine languages, the live demo, and a 404 page. No dependencies beyond
// the app's own (vite, to load the hand-drawn icons). Run from the repo root:
//   node site/build.mjs            (BASE=/PawchiveDownloader/ by default)
//   node site/build.mjs --no-demo  (skip rebuilding the live demo)
import { execFileSync } from 'node:child_process';
import {
  cpSync,
  existsSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';
import * as art from './lib/art.mjs';
import { CHECKED, ROWS, TOOLS } from './lib/compare.mjs';
import { comparisonStrings, readComparison } from './lib/comparison.mjs';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');
const SITE = join(ROOT, 'site');
const DIST = join(SITE, 'dist');
const BASE = process.env.BASE ?? '/PawchiveDownloader/';
const ORIGIN = process.env.ORIGIN ?? 'https://voxdroid.github.io';
const WITH_DEMO = !process.argv.includes('--no-demo');

const KOFI = 'https://ko-fi.com/izeno/shop/pawchivedownloader';
const REPO = 'https://github.com/VoxDroid/PawchiveDownloader';
const EXT_REPO = 'https://github.com/VoxDroid/PawchiveDownloader-BrowserExtension';
const KEMONO_REPO = 'https://github.com/VoxDroid/KemonoDownloader';
const BLOB = `${REPO}/blob/main`;

// The version and its date when the site was built. The page asks GitHub for
// the newest published release and swaps these in (static/site.js).
const VERSION = JSON.parse(readFileSync(join(ROOT, 'package.json'), 'utf8')).version;
const RELEASE_DATE =
  readFileSync(join(ROOT, 'CHANGELOG.md'), 'utf8').match(
    new RegExp(`^## \\[${VERSION.replace(/\./g, '\\.')}\\] - (\\d{4}-\\d{2}-\\d{2})`, 'm'),
  )?.[1] ?? new Date().toISOString().slice(0, 10);

// App locale, site folder, html lang, name in its own language.
const LOCALES = [
  ['en', '', 'en', 'English'],
  ['ja', 'ja', 'ja', '日本語'],
  ['ko', 'ko', 'ko', '한국어'],
  ['zh_CN', 'zh-cn', 'zh-CN', '简体中文'],
  ['es', 'es', 'es', 'Español'],
  ['pt_BR', 'pt-br', 'pt-BR', 'Português (Brasil)'],
  ['ru', 'ru', 'ru', 'Русский'],
  ['de', 'de', 'de', 'Deutsch'],
  ['fr', 'fr', 'fr', 'Français'],
].map(([code, dir, tag, name]) => ({ code, dir, tag, name }));

const HAND_LOOKS = ['sticker', 'ink', 'sketchbook', 'riso', 'blueprint', 'neon'];
// Every look the site can wear: the six hand-drawn ones and the app's plain
// Standard look.
const LOOKS = [...HAND_LOOKS, 'standard'];

// ------------------------------------------------------------------ helpers

const esc = (s) =>
  String(s).replace(
    /[&<>"']/g,
    (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c],
  );

/** Text without the `code` and **bold** marks, for the search index. */
const plain = (s) => String(s).replace(/`|\*\*/g, '');

/** Escapes, then turns `code` and **bold** into markup. */
const md = (s) =>
  esc(s)
    .replace(/`([^`]+)`/g, '<code>$1</code>')
    .replace(/\*\*(.+?)\*\*/g, '<strong>$1</strong>');

const fill = (s, vars) => s.replace(/\{(\w+)\}/g, (m, k) => (k in vars ? vars[k] : m));

const read = (p) => JSON.parse(readFileSync(p, 'utf8'));

function write(path, text) {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, text);
}

/** Relative path from a page's folder to the site root, ending in a slash. */
const up = (pageDir) => (pageDir ? '../'.repeat(pageDir.split('/').filter(Boolean).length) : './');

// ------------------------------------------------------------------ inputs

/** Fills keys a translation doesn't have yet from English. */
function withFallback(en, loc) {
  if (Array.isArray(en))
    return Array.isArray(loc) && loc.length === en.length
      ? en.map((v, i) => withFallback(v, loc[i]))
      : en;
  if (en && typeof en === 'object') {
    const out = {};
    for (const k of Object.keys(en)) out[k] = withFallback(en[k], loc?.[k]);
    // A dictionary keyed by English text (the comparison's) is empty in
    // English, so its entries come from the translation as they are.
    if (!Object.keys(en).length && loc && typeof loc === 'object') return { ...loc };
    return out;
  }
  return loc ?? en;
}
const enContent = read(join(SITE, 'content', 'en.json'));
const content = Object.fromEntries(
  LOCALES.map((l) => [
    l.code,
    withFallback(enContent, read(join(SITE, 'content', `${l.code}.json`))),
  ]),
);
const appText = Object.fromEntries(
  LOCALES.map((l) => [l.code, read(join(ROOT, 'src/lib/i18n/locales', `${l.code}.json`))]),
);

const HELP = [
  ['start', 'rocket', 'basics'],
  ['post', 'document', 'basics'],
  ['creator', 'account', 'basics'],
  ['batch', 'playlistPlus', 'basics'],
  ['search', 'search', 'basics'],
  ['sites', 'earth', 'basics'],
  ['formats', 'folderZip', 'features'],
  ['queue', 'queue', 'features'],
  ['resume', 'fileCheck', 'features'],
  ['preview', 'eyeOff', 'features'],
  ['watch', 'eye', 'features'],
  ['favorites', 'starOutline', 'features'],
  ['filters', 'filter', 'features'],
  ['naming', 'rename', 'features'],
  ['organize', 'tools', 'features'],
  ['schedule', 'clock', 'features'],
  ['library', 'database', 'features'],
  ['outside', 'external', 'features'],
  ['gallery', 'thumbnails', 'features'],
  ['portable', 'harddisk', 'features'],
  ['bridge', 'web', 'features'],
  ['network', 'network', 'features'],
  ['tray', 'tray', 'features'],
  ['polite', 'shield', 'help'],
  ['trouble', 'warning', 'help'],
  ['privacy', 'shieldLock', 'help'],
];

const SHORTCUTS = [
  ['Ctrl+L', 'shortcut.focusLink'],
  ['Ctrl+V', 'shortcut.paste'],
  ['Ctrl+Shift+B', 'shortcut.batch'],
  ['Ctrl+B', 'shortcut.sidebar'],
  ['Ctrl+1 … Ctrl+9', 'shortcut.pages'],
  ['Ctrl+,', 'shortcut.settings'],
  ['Ctrl+F', 'shortcut.search'],
  ['Alt+← / →', 'shortcut.history'],
  ['Shift+Click', 'shortcut.range'],
  ['Enter', 'shortcut.openPost'],
];

const TOKENS = [
  'site',
  'service',
  'creator',
  'creator_id',
  'post_id',
  'title',
  'published',
  'added',
  'date',
  'index',
  'count',
  'name',
  'filename',
  'ext',
  'hash',
  'role',
];

const typesTs = readFileSync(join(ROOT, 'src/lib/types.ts'), 'utf8');
const template = (key) => typesTs.match(new RegExp(`${key}: '([^']+)'`))[1];
const DEFAULT_NAMES = {
  folder: template('folderTemplate'),
  file: template('fileTemplate'),
  zip: template('archiveTemplate'),
};

/** Media made by site/media scripts, if they exist. */
const mediaDir = join(SITE, 'media');
const hasMedia = (p) => existsSync(join(mediaDir, p));
const shot = (loc, name) =>
  hasMedia(`shots/${loc}/${name}.webp`) ? `shots/${loc}/${name}.webp` : `shots/en/${name}.webp`;

// ------------------------------------------------------------------ search

/** Per language: what the search box can find, with its page and address. */
const SEARCH = {};
function found(loc, page, url, title, text = '') {
  (SEARCH[loc.code] ??= []).push({
    t: plain(title),
    p: page,
    u: `${loc.dir ? `${loc.dir}/` : ''}${url}`,
    x: plain(text).slice(0, 220),
  });
}

// ------------------------------------------------------------------ art

const iconCache = new Map();
async function icon(name, look = 'sticker') {
  const key = `${look}:${name}`;
  if (!iconCache.has(key)) iconCache.set(key, await art.icon(name, look, 'ic'));
  return iconCache.get(key);
}
/** An icon that the look switcher redraws. */
const ic = async (name) => `<span class="i" data-icon="${name}">${await icon(name)}</span>`;

// ------------------------------------------------------------------ chrome

function hreflangs(page) {
  return LOCALES.map(
    (l) =>
      `<link rel="alternate" hreflang="${l.tag}" href="${ORIGIN}${BASE}${l.dir ? `${l.dir}/` : ''}${page}">`,
  )
    .concat(`<link rel="alternate" hreflang="x-default" href="${ORIGIN}${BASE}${page}">`)
    .join('\n');
}

function head({ loc, title, description, page, root }) {
  const url = `${ORIGIN}${BASE}${loc.dir ? `${loc.dir}/` : ''}${page}`;
  return `<!doctype html>
<html lang="${loc.tag}" data-look="sticker" data-loc="${loc.code}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${esc(title)}</title>
<meta name="description" content="${esc(description)}">
<meta name="theme-color" content="#1c1736">
<link rel="canonical" href="${url}">
${hreflangs(page)}
<meta property="og:type" content="website">
<meta property="og:title" content="${esc(title)}">
<meta property="og:description" content="${esc(description)}">
<meta property="og:url" content="${url}">
<meta property="og:image" content="${ORIGIN}${BASE}assets/og.png">
<meta name="twitter:card" content="summary_large_image">
<meta name="color-scheme" content="dark light">
<link rel="icon" type="image/png" sizes="64x64" href="${root}assets/icon-64.png">
<link rel="apple-touch-icon" href="${root}assets/icon-180.png">
<link rel="preload" href="${root}assets/fonts/JetBrainsMonoNerdFont-Regular.woff2" as="font" type="font/woff2" crossorigin>
<link rel="preload" href="${root}assets/fonts/JetBrainsMonoNerdFont-Bold.woff2" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="${root}assets/site.css?v=${STAMP}">
<script>try{var l=localStorage.getItem('pd-look');if(l&&l!=='sticker'&&${JSON.stringify(LOOKS)}.includes(l))document.documentElement.dataset.look=l}catch(e){}</script>
<script defer src="${root}assets/site.js?v=${STAMP}"></script>
</head>`;
}

function langMenu(loc, c, page, root) {
  const items = LOCALES.map(
    (l) =>
      `<li><a href="${root}${l.dir ? `${l.dir}/` : ''}${page}" hreflang="${l.tag}" lang="${l.tag}"${
        l.code === loc.code ? ' aria-current="true"' : ''
      }>${esc(l.name)}</a></li>`,
  ).join('');
  return `<details class="langs">
<summary aria-label="${esc(c.nav.language)}"><span class="i" data-icon="language">${LANG_ICON}</span><span>${esc(loc.name)}</span></summary>
<ul>${items}</ul>
</details>`;
}

let LANG_ICON = '';
let UPDATE_ICON = '';
let UP_ICON = '';

/** The look switcher: every look, each with a swatch drawn in that look. */
async function lookMenu(c) {
  const names = Object.fromEntries(c.looks.items.map((l) => [l.id, l.name]));
  names.sticker ??= 'Sticker pack';
  names.standard = c.looks.standardName;
  const items = [];
  for (const l of LOOKS) {
    items.push(
      `<li><button type="button" data-wear="${l}" aria-pressed="${l === 'sticker'}"><span class="sw" data-look="${l}">${await icon('paw', l)}</span><span>${esc(names[l])}</span></button></li>`,
    );
  }
  return `<details class="pop looks-menu">
<summary aria-label="${esc(c.nav.lookTitle)}" title="${esc(c.nav.lookTitle)}">${await ic('palette')}<span class="tool-label">${esc(c.nav.look)}</span></summary>
<div class="pop-in"><p class="pop-title">${esc(c.nav.lookTitle)}</p><ul>${items.join('')}</ul></div>
</details>`;
}

async function header({ loc, c, page, root, home }) {
  const here = home ? '' : `${root}${loc.dir ? `${loc.dir}/` : ''}`;
  const base = `${root}${loc.dir ? `${loc.dir}/` : ''}`;
  const link = (id, label) => `<li><a href="${here}#${id}">${esc(label)}</a></li>`;
  const pageLink = (p, label) =>
    `<li><a href="${base}${p}"${page === p ? ' aria-current="page"' : ''}>${esc(label)}</a></li>`;
  return `<a class="skip" href="#main">${esc(c.nav.skip)}</a>
<header class="top">
<div class="bar">
<a class="brand" href="${base}" aria-label="${esc(c.nav.home)}"><img src="${root}assets/icon-64.png" width="40" height="40" alt=""><span>Pawchive<br>Downloader</span></a>
<nav id="nav" aria-label="${esc(c.nav.menu)}">
<ul>
${link('features', c.nav.features)}
${link('demo', c.nav.demo)}
${link('looks', c.nav.looks)}
${pageLink('guide/', c.nav.guide)}
${pageLink('compare/', c.nav.compare)}
${pageLink('develop/', c.nav.develop)}
</ul>
${langMenu(loc, c, page, root)}
<a class="btn primary small" href="${KOFI}">${await ic('download')}<span>${esc(c.nav.download)}</span></a>
</nav>
<div class="tools">
<button type="button" class="tool search-btn" data-search-open aria-label="${esc(c.search.title)}" title="${esc(c.search.title)}">${await ic('search')}<span class="tool-label">${esc(c.nav.search)}</span><kbd class="hotkey">Ctrl K</kbd></button>
${await lookMenu(c)}
<button class="menu-btn tool" type="button" aria-expanded="false" aria-controls="nav" data-open="${esc(c.nav.menu)}" data-close="${esc(c.nav.close)}"><span class="i" data-icon="menu">${await icon('menu')}</span><span class="label">${esc(c.nav.menu)}</span></button>
</div>
</div>
</header>
<div class="lang-banner" hidden></div>
<dialog class="search-box" aria-label="${esc(c.search.title)}" data-empty="${esc(c.search.empty)}" data-loading="${esc(c.search.loading)}" data-pages="${esc(JSON.stringify(c.search.pages))}">
<form method="dialog" class="search-in sticker">
<label class="search-field">${await ic('search')}<span class="vh">${esc(c.search.title)}</span><input type="search" autocomplete="off" spellcheck="false" placeholder="${esc(c.search.placeholder)}" data-search-input></label>
<ol class="results" role="listbox" aria-label="${esc(c.search.title)}"></ol>
<p class="search-foot"><span>${esc(c.search.hint)}</span><button type="submit" class="linklike">${esc(c.search.close)}</button></p>
</form>
</dialog>`;
}

function footer({ loc, c, page, root }) {
  const f = c.footer;
  const base = `${root}${loc.dir ? `${loc.dir}/` : ''}`;
  const langs = LOCALES.map(
    (l) =>
      `<a href="${root}${l.dir ? `${l.dir}/` : ''}${page}" hreflang="${l.tag}" lang="${l.tag}"${
        l.code === loc.code ? ' aria-current="true"' : ''
      }>${esc(l.name)}</a>`,
  ).join(' ');
  const pages = [
    [`${base}#features`, c.nav.features],
    [`${base}#film`, c.nav.film],
    [`${base}#demo`, c.nav.demo],
    [`${base}#looks`, c.nav.looks],
    [`${base}#android`, c.nav.android],
    [`${base}#extension`, c.nav.extension],
    [`${base}guide/`, c.nav.guide],
    [`${base}compare/`, c.nav.compare],
    [`${base}develop/`, c.nav.develop],
  ]
    .map(([href, label]) => `<li><a href="${href}">${esc(label)}</a></li>`)
    .join('');
  const released = fill(esc(c.release.on), {
    version: `<span data-version>${VERSION}</span>`,
    date: `<time data-release-date datetime="${RELEASE_DATE}">${longDate(loc, RELEASE_DATE)}</time>`,
  });
  return `<footer class="foot">
<div class="wrap">
<div class="foot-top">
<p class="made"><img src="${root}assets/icon-64.png" width="32" height="32" alt="">${esc(f.made)}</p>
<ul class="foot-links">
<li><a href="${KOFI}">${esc(f.links.kofi)}</a></li>
<li><a href="${REPO}">${esc(f.links.github)}</a></li>
<li><a href="${BLOB}/CHANGELOG.md">${esc(f.links.changelog)}</a></li>
<li><a href="${BLOB}/PRIVACY.md">${esc(f.links.privacy)}</a></li>
<li><a href="${REPO}/issues">${esc(f.links.issues)}</a></li>
<li><a href="${BLOB}/LICENSE">${esc(f.links.license)}</a></li>
</ul>
</div>
<div class="foot-mid">
<nav aria-label="${esc(f.pages)}"><h2>${esc(f.pages)}</h2><ul class="foot-map">${pages}</ul></nav>
<p class="release"><span class="i" data-icon="update">${UPDATE_ICON}</span><span><b>${esc(c.release.latest)}</b> <a href="${REPO}/releases/tag/v${VERSION}" data-release-link>${released}</a></span></p>
</div>
<p class="foot-langs"><span>${esc(f.languages)}</span> ${langs}</p>
<p class="disclaimer">${md(f.disclaimer)}</p>
<p class="credits">${md(f.credits)} ${md(f.voice)}</p>
</div>
<a class="to-top" href="#main" aria-label="${esc(f.top)}" title="${esc(f.top)}" hidden><span class="i" data-icon="arrowUp">${UP_ICON}</span></a>
</footer>`;
}

const longDate = (loc, iso) =>
  new Intl.DateTimeFormat(loc.tag, { dateStyle: 'long', timeZone: 'UTC' }).format(new Date(iso));

// ------------------------------------------------------------------ home

async function home(loc) {
  const c = content[loc.code];
  const page = '';
  const pageDir = loc.dir;
  const root = up(pageDir);
  const m = `${root}media/`;
  const tilt = (i) => [-2, 1.5, -1, 2, -1.5, 1, 2.5, -2.5][i % 8];

  const glance = c.glance.items
    .map(
      (g, i) =>
        `<li class="peel tone-${i % 6}" style="--r:${tilt(i)}deg"><b>${esc(g.big)}</b><span>${md(g.small)}</span></li>`,
    )
    .join('');

  const steps = c.steps.items
    .map(
      (s, i) =>
        `<li><span class="num" aria-hidden="true">${i + 1}</span><h3>${md(s.title)}</h3><p>${md(s.body)}</p></li>`,
    )
    .join('');

  const groups = [];
  for (const g of c.features.groups) {
    const items = [];
    for (const it of g.items) {
      items.push(
        `<li class="feat">${await ic(it.icon)}<div><h4>${md(it.title)}</h4><p>${md(it.body)}</p></div></li>`,
      );
    }
    groups.push(`<section class="fgroup" id="f-${g.id}" aria-labelledby="fh-${g.id}">
<h3 id="fh-${g.id}" class="tab">${md(g.title)}</h3>
<ul class="feats">${items.join('')}</ul>
</section>`);
  }

  const hosts = c.hosts.items
    .map(
      (h, i) =>
        `<li class="tag" style="--r:${tilt(i + 3)}deg"><b>${esc(h.name)}</b><span>${md(h.body)}</span></li>`,
    )
    .join('');

  const chapters = c.film.items
    .map(
      (ch, i) =>
        `<li><button type="button" data-t="${FILM.chapters[i] ?? 0}"><span class="time">${clock(FILM.chapters[i] ?? 0)}</span>${esc(ch.label)}</button></li>`,
    )
    .join('');
  const film = FILM.ready
    ? `<figure class="film sticker">
<video controls preload="none" playsinline poster="${m}film/poster.webp" width="1440" height="810" data-film>
<source src="${m}film/${filmFile(loc)}" type="video/mp4">
${LOCALES.map(
  (l) =>
    `<track kind="captions" srclang="${l.tag}" label="${esc(l.name)}" src="${m}film/captions-${l.code}.vtt"${
      l.code === loc.code ? ' default' : ''
    }>`,
).join('\n')}
<p>${esc(c.film.noVideo)} <a href="${m}film/${filmFile(loc)}" download>${esc(c.film.downloadVideo)}</a></p>
</video>
</figure>
<nav class="chapters" aria-label="${esc(c.film.chapters)}"><h3>${esc(c.film.chapters)}</h3><ol>${chapters}</ol></nav>`
    : `<p class="soon sticker">${esc(c.film.soon)}</p>`;

  const looks = [];
  for (const [i, l] of c.looks.items.entries()) {
    looks.push(`<li class="look" data-look-card="${l.id}" style="--r:${tilt(i + 1)}deg">
<div class="look-art" data-look="${l.id}">${await art.mascot(l.id, 'mascot')}<span class="look-ic">${await icon('download', l.id)}${await icon('paw', l.id)}${await icon('folder', l.id)}</span></div>
<h3>${esc(l.name)}</h3>
<p>${md(l.body)}</p>
<button type="button" class="btn secondary small" data-wear="${l.id}" aria-pressed="${l.id === 'sticker'}"><span class="off">${esc(c.looks.tryIt)}</span><span class="on">${esc(c.looks.wearing)}</span></button>
</li>`);
  }

  const androidPoints = c.android.points
    .map((p) => `<li><h3>${md(p.title)}</h3><p>${md(p.body)}</p></li>`)
    .join('');
  const androidSetup = c.android.setup
    .map(
      (s, i) =>
        `<li><span class="pill tone-${['req', 'rec', 'opt'][i]}">${esc(s.tag)}</span><h4>${md(s.title)}</h4><p>${md(s.body)}</p></li>`,
    )
    .join('');
  const phoneNames = ['start', 'creator', 'downloads', 'library'];
  const phones = c.android.shots
    .map(
      (alt, i) =>
        `<li style="--r:${tilt(i + 2)}deg"><img src="${m}${shot(loc.code, `phone-${phoneNames[i]}`)}" width="390" height="844" alt="${esc(alt)}" loading="lazy" decoding="async"></li>`,
    )
    .join('');

  const extSteps = c.extension.steps.map((s) => `<li>${md(s)}</li>`).join('');
  const carries = c.kemono.carries.map((s) => `<li>${md(s)}</li>`).join('');
  const switching = c.kemono.switch.map((s) => `<li>${md(s)}</li>`).join('');

  const cell = (v) => {
    if (v === 'y') return `<td class="y"><span>${esc(c.compare.yes)}</span></td>`;
    if (v === 'p') return `<td class="p"><span>${esc(c.compare.partly)}</span></td>`;
    if (v === 'n')
      return `<td class="n"><span aria-label="${esc(c.compare.notMentioned)}">–</span></td>`;
    if (v === 'off') return `<td class="p"><span>${esc(c.compare.off)}</span></td>`;
    if (c.compare.kinds[v]) return `<td>${esc(c.compare.kinds[v])}</td>`;
    return `<td>${esc(v)}</td>`;
  };
  const compareRows = ROWS.map(
    ([id, vals]) =>
      `<tr><th scope="row">${esc(c.compare.rows[id])}</th>${vals.map(cell).join('')}</tr>`,
  ).join('');
  const compareHead = TOOLS.map((t) =>
    t.self
      ? `<th scope="col" class="self">${esc(c.compare.thisApp)}</th>`
      : `<th scope="col"><a href="${t.url}" rel="noopener">${esc(t.name)}</a></th>`,
  ).join('');
  const checkedDate = new Intl.DateTimeFormat(loc.tag, {
    dateStyle: 'long',
    timeZone: 'UTC',
  }).format(new Date(CHECKED));

  const platforms = c.get.platforms
    .map((p) => `<li><b>${esc(p.os)}</b><span>${md(p.files)}</span></li>`)
    .join('');
  const firstRun = c.get.firstRun
    .map((p) => `<li><b>${esc(p.os)}</b><p>${md(p.body)}</p></li>`)
    .join('');
  const faq = c.faq.items
    .map(
      (q, i) =>
        `<details class="qa" id="faq-${i + 1}"><summary>${md(q.q)}</summary><p>${md(q.a)}</p></details>`,
    )
    .join('');

  const H = (id, title, text) => found(loc, 'home', `#${id}`, title, text);
  H('film', c.film.title, c.film.lead);
  H('start', c.steps.title, c.steps.items.map((x) => x.title).join(' · '));
  H('features', c.features.title, c.features.lead);
  for (const g of c.features.groups) {
    H(`f-${g.id}`, g.title, g.items.map((x) => x.title).join(' · '));
    for (const it of g.items) H(`f-${g.id}`, it.title, it.body);
  }
  H('hosts', c.hosts.title, `${c.hosts.lead} ${c.hosts.items.map((x) => x.name).join(' ')}`);
  H('demo', c.demo.title, c.demo.lead);
  H('looks', c.looks.title, `${c.looks.lead} ${c.looks.items.map((x) => x.name).join(' ')}`);
  for (const l of c.looks.items) H('looks', l.name, l.body);
  H('android', c.android.title, c.android.lead);
  for (const x of c.android.setup) H('android', x.title, x.body);
  H('extension', c.extension.title, c.extension.lead);
  H('kemono', c.kemono.title, c.kemono.lead);
  H('compare', c.compare.title, c.compare.lead.replace('{date}', ''));
  H('privacy', c.privacy.title, c.privacy.body.join(' '));
  H('get', c.get.title, `${c.get.kofiBody} ${c.get.buildBody}`);
  for (const x of c.get.firstRun) H('get', `${c.get.firstRunTitle}: ${x.os}`, x.body);
  H('faq', c.faq.title, '');
  c.faq.items.forEach((q, i) => H(`faq-${i + 1}`, q.q, q.a));

  const html = `${head({ loc, c, title: c.meta.title, description: c.meta.description, page, root })}
<body class="home">
${await header({ loc, c, page, root, home: true })}
<main id="main">

<section class="hero wrap">
<div class="hero-text">
<p class="badge" style="--r:-3deg">${fill(esc(c.hero.badge), { version: `<span data-version>${VERSION}</span>` })}</p>
<h1>${md(c.hero.title)}</h1>
<p class="lead">${md(c.hero.lead)}</p>
<div class="actions">
<a class="btn primary" href="${KOFI}">${await ic('download')}<span>${esc(c.hero.download)}</span></a>
<a class="btn secondary" href="#demo">${await ic('cursor')}<span>${esc(c.hero.demo)}</span></a>
<a class="btn ghost" href="${REPO}">${await ic('github')}<span>${esc(c.hero.source)}</span></a>
</div>
<p class="note">${md(c.hero.note)}</p>
</div>
<div class="hero-art">
<figure class="screen sticker" style="--r:1.5deg">
<img src="${m}${shot(loc.code, 'hero')}" width="1440" height="900" alt="${esc(c.hero.shotAlt)}" fetchpriority="high" decoding="async"${hasMedia(`shots/${loc.code}/hero-standard.webp`) ? ` data-hero="${m}shots/${loc.code}/hero"` : ''}>
</figure>
<div class="cat" data-mascot>${await art.mascot('sticker', 'mascot')}</div>
</div>
</section>

<section class="pitch wrap">
<h2>${md(c.pitch.title)}</h2>
<p>${md(c.pitch.body)}</p>
</section>

<section class="glance wrap" aria-labelledby="glance-h">
<h2 id="glance-h" class="vh">${esc(c.glance.title)}</h2>
<ul class="sheet">${glance}</ul>
</section>

<section id="film" class="filmsec wrap" aria-labelledby="film-h">
<h2 id="film-h">${md(c.film.title)}</h2>
<p class="lead">${md(c.film.lead)}</p>
<div class="film-grid">${film}</div>
</section>

<section id="start" class="steps wrap" aria-labelledby="steps-h">
<h2 id="steps-h">${md(c.steps.title)}</h2>
<ol class="path">${steps}</ol>
</section>

<section id="features" class="features wrap" aria-labelledby="features-h">
<h2 id="features-h">${md(c.features.title)}</h2>
<p class="lead">${md(c.features.lead)}</p>
${groups.join('\n')}
</section>

<section id="hosts" class="hosts wrap" aria-labelledby="hosts-h">
<h2 id="hosts-h">${md(c.hosts.title)}</h2>
<p class="lead">${md(c.hosts.lead)}</p>
<ul class="tags">${hosts}</ul>
<p class="aside">${await ic('lock')}<span>${md(c.hosts.passwords)}</span></p>
</section>

<section id="demo" class="demo wrap" aria-labelledby="demo-h">
<h2 id="demo-h">${md(c.demo.title)}</h2>
<p class="lead">${md(c.demo.lead)}</p>
<div class="demo-frame sticker" data-demo="${root}demo/?lang=${loc.code}&amp;look=sticker" data-phone="${root}demo/?lang=${loc.code}&amp;look=sticker&amp;platform=android" data-title="${esc(c.demo.frameTitle)}">
<img src="${m}${shot(loc.code, 'demo')}" width="1440" height="900" alt="" loading="lazy" decoding="async">
<button type="button" class="btn primary big" data-start>${await ic('play')}<span>${esc(c.demo.start)}</span></button>
<p class="loading" hidden>${esc(c.demo.loading)}</p>
</div>
<div class="demo-foot">
<p>${md(c.demo.pages)}</p>
<a class="btn ghost small" href="${root}demo/?lang=${loc.code}&amp;look=sticker" target="_blank" rel="noopener">${await ic('external')}<span>${esc(c.demo.open)}</span></a>
</div>
<p class="aside phone-only">${esc(c.demo.phone)}</p>
</section>

<section id="looks" class="looks wrap" aria-labelledby="looks-h">
<h2 id="looks-h">${md(c.looks.title)}</h2>
<p class="lead">${md(c.looks.lead)}</p>
<ul class="look-grid">${looks.join('')}</ul>
<p class="aside">${md(c.looks.standard)} <button type="button" class="linklike" data-wear="standard">${esc(c.looks.tryStandard)}</button> <button type="button" class="linklike" data-wear="sticker" data-reset hidden>${esc(c.looks.reset)}</button></p>
</section>

<section id="android" class="android wrap" aria-labelledby="android-h">
<h2 id="android-h">${md(c.android.title)}</h2>
<p class="lead">${md(c.android.lead)}</p>
<ul class="phones">${phones}</ul>
<div class="cols">
<ul class="points">${androidPoints}</ul>
<div class="setup sticker">
<h3>${md(c.android.setupTitle)}</h3>
<ul>${androidSetup}</ul>
</div>
</div>
<p class="aside">${md(c.android.notOn)}</p>
</section>

<section id="extension" class="extension wrap" aria-labelledby="ext-h">
<div class="ext-text">
<h2 id="ext-h">${md(c.extension.title)}</h2>
<p class="lead">${md(c.extension.lead)}</p>
<ol class="nums">${extSteps}</ol>
<p class="aside">${await ic('shieldLock')}<span>${md(c.extension.local)}</span></p>
<div class="actions">
<a class="btn secondary" href="${EXT_REPO}">${await ic('web')}<span>${esc(c.extension.get)}</span></a>
<a class="btn ghost" href="${EXT_REPO}">${await ic('github')}<span>${esc(c.extension.repo)}</span></a>
</div>
</div>
<figure class="ext-art sticker" style="--r:-1.5deg"><img src="${m}${shot(loc.code, 'bridge')}" width="900" height="700" alt="" loading="lazy" decoding="async"></figure>
</section>

<section id="kemono" class="kemono wrap" aria-labelledby="kemono-h">
<h2 id="kemono-h">${md(c.kemono.title)}</h2>
<p class="lead">${md(c.kemono.lead)} <a href="${KEMONO_REPO}">KemonoDownloader</a></p>
<div class="three">
<div class="sticker card"><h3>${md(c.kemono.whyTitle)}</h3><p>${md(c.kemono.why)}</p></div>
<div class="sticker card"><h3>${md(c.kemono.carriesTitle)}</h3><ul class="ticks">${carries}</ul></div>
<div class="sticker card"><h3>${md(c.kemono.switchTitle)}</h3><ul class="ticks">${switching}</ul></div>
</div>
</section>

<section id="compare" class="compare wrap" aria-labelledby="compare-h">
<h2 id="compare-h">${md(c.compare.title)}</h2>
<p class="lead">${md(fill(c.compare.lead, { date: checkedDate }))}</p>
<div class="table-wrap sticker" tabindex="0" role="region" aria-labelledby="compare-h">
<table>
<thead><tr><td></td>${compareHead}</tr></thead>
<tbody>${compareRows}</tbody>
</table>
</div>
<p class="aside small">${esc(c.compare.sizesNote)}</p>
<p><a class="btn secondary" href="compare/">${await ic('list')}<span>${esc(c.compare.fullPage)}</span></a></p>
</section>

<section id="privacy" class="privacy wrap" aria-labelledby="privacy-h">
<div class="sticker card big-card">
<h2 id="privacy-h">${md(c.privacy.title)}</h2>
${c.privacy.body.map((p) => `<p>${md(p)}</p>`).join('')}
<h3>${md(c.privacy.politeTitle)}</h3>
<p>${md(c.privacy.polite)}</p>
<p><a href="${BLOB}/PRIVACY.md">${esc(c.privacy.policy)}</a></p>
</div>
</section>

<section id="get" class="get wrap" aria-labelledby="get-h">
<h2 id="get-h">${md(c.get.title)}</h2>
<div class="get-grid">
<div class="sticker card kofi">
<h3>${md(c.get.kofiTitle)}</h3>
<p>${md(c.get.kofiBody)}</p>
<ul class="platforms">${platforms}</ul>
<a class="btn primary big" href="${KOFI}">${await ic('coffee')}<span>${esc(c.get.kofiButton)}</span></a>
</div>
<div class="sticker card build">
<h3>${md(c.get.buildTitle)}</h3>
<p>${md(c.get.buildBody)}</p>
<pre><code>git clone ${REPO}.git
cd PawchiveDownloader
pnpm install
pnpm tauri build</code></pre>
<p>${md(c.get.buildAfter)}</p>
<p><a href="${REPO}#building-it-yourself">${esc(c.get.buildGuide)}</a></p>
</div>
</div>
<h3 class="sub">${md(c.get.firstRunTitle)}</h3>
<ul class="firstrun">${firstRun}</ul>
</section>

<section id="faq" class="faq wrap" aria-labelledby="faq-h">
<h2 id="faq-h">${md(c.faq.title)}</h2>
${faq}
</section>

</main>
${footer({ loc, c, page, root })}
</body>
</html>
`;
  write(join(DIST, pageDir, 'index.html'), html);
}

// ------------------------------------------------------------------ guide

async function guide(loc) {
  const c = content[loc.code];
  const a = appText[loc.code];
  const en = appText.en;
  const t = (k) => a[k] ?? en[k] ?? k;
  const page = 'guide/';
  const pageDir = `${loc.dir ? `${loc.dir}/` : ''}guide`;
  const root = up(pageDir);
  const g = c.guide;

  const paras = (s) =>
    s
      .split('\n')
      .filter(Boolean)
      .map((p) => `<p>${esc(p)}</p>`)
      .join('');

  const groups = { basics: [], features: [], help: [] };
  const toc = { basics: [], features: [], help: [] };
  for (const [id, iconName, group] of HELP) {
    const title = t(`help.${id}.title`);
    const body = t(`help.${id}.body`);
    const andTitle = a[`help.${id}.title.android`];
    const andBody = a[`help.${id}.body.android`];
    const android =
      andBody && andBody !== body
        ? `<div class="android-note"><h4>${await ic('paw')}<span>${esc(g.android)}${andTitle && andTitle !== title ? `: ${esc(andTitle)}` : ''}</span></h4>${paras(andBody)}</div>`
        : '';
    groups[group]
      .push(`<article class="topic sticker" id="${id}" data-search="${esc(`${title} ${body} ${andBody ?? ''}`.toLowerCase())}">
<h3>${await ic(iconName)}<span>${esc(title)}</span><a class="anchor" href="#${id}" aria-label="#">#</a></h3>
${paras(body)}${android}
</article>`);
    toc[group].push(`<li><a href="#${id}">${esc(title)}</a></li>`);
    found(loc, 'guide', `guide/#${id}`, title, body);
  }

  const tokenRows = TOKENS.map(
    (k) =>
      `<tr><td><code>{${k}}</code></td><td>${esc(k === 'site' ? g.siteToken : t(`token.${k}`))}</td></tr>`,
  ).join('');
  const defaults = Object.entries(DEFAULT_NAMES)
    .map(
      ([k, v]) =>
        `<tr><th scope="row">${esc(g.namingKinds[k])}</th><td><code>${esc(v)}</code></td></tr>`,
    )
    .join('');
  const keys = SHORTCUTS.map(
    ([k, key]) =>
      `<tr><td>${k
        .split(' / ')
        .map((part) =>
          part
            .split('+')
            .map((x) => `<kbd>${esc(x)}</kbd>`)
            .join('+'),
        )
        .join(' / ')}</td><td>${esc(t(key))}</td></tr>`,
  ).join('');

  const sectionTitle = (k) => esc(t(`help.group.${k}`));
  found(loc, 'guide', 'guide/#names', g.namingTitle, `${g.namingLead} ${TOKENS.join(' ')}`);
  found(loc, 'guide', 'guide/#keys', g.shortcutsTitle, SHORTCUTS.map(([k]) => k).join(' '));
  const html = `${head({ loc, c, title: c.meta.guideTitle, description: c.meta.guideDescription, page, root })}
<body class="guide">
${await header({ loc, c, page, root, home: false })}
<main id="main" class="wrap guide-layout">
<aside class="toc">
<div class="toc-in sticker">
<label class="find"><span class="vh">${esc(g.search)}</span>${await ic('search')}<input type="search" placeholder="${esc(g.search)}" data-guide-search></label>
<nav aria-label="${esc(g.onThisPage)}">
${['basics', 'features', 'help'].map((k) => `<h2>${sectionTitle(k)}</h2><ul>${toc[k].join('')}</ul>`).join('')}
<h2>${esc(g.namingTitle)}</h2><ul><li><a href="#names">${esc(g.namingTitle)}</a></li><li><a href="#keys">${esc(g.shortcutsTitle)}</a></li></ul>
</nav>
</div>
</aside>
<div class="guide-body">
<p class="crumb"><a href="${root}${loc.dir ? `${loc.dir}/` : ''}">← ${esc(g.back)}</a></p>
<h1>${esc(g.title)}</h1>
<p class="lead">${md(g.lead)}</p>
<p class="empty sticker" hidden data-guide-empty>${esc(g.empty)}</p>
${['basics', 'features', 'help']
  .map(
    (k) =>
      `<section class="tgroup" aria-label="${sectionTitle(k)}"><h2 class="tab">${sectionTitle(k)}</h2>${groups[k].join('\n')}</section>`,
  )
  .join('\n')}
<section id="names" class="topic sticker wide" data-search="${esc(`${g.namingTitle} ${g.tokensTitle}`.toLowerCase())}">
<h2>${await ic('rename')}<span>${esc(g.namingTitle)}</span></h2>
<p>${md(g.namingLead)}</p>
<h3>${esc(g.namingDefaults)}</h3>
<div class="table-wrap"><table class="plain">${defaults}</table></div>
<h3>${esc(g.tokensTitle)}</h3>
<div class="table-wrap"><table class="plain"><thead><tr><th scope="col">${esc(g.tokenCol)}</th><th scope="col">${esc(g.meaningCol)}</th></tr></thead><tbody>${tokenRows}</tbody></table></div>
<p class="small">${md(g.tokensNote)}</p>
</section>
<section id="keys" class="topic sticker wide" data-search="${esc(`${g.shortcutsTitle} ctrl`.toLowerCase())}">
<h2>${await ic('keyboard')}<span>${esc(g.shortcutsTitle)}</span></h2>
<div class="table-wrap"><table class="plain"><thead><tr><th scope="col">${esc(g.keysCol)}</th><th scope="col">${esc(g.actionCol)}</th></tr></thead><tbody>${keys}</tbody></table></div>
<p class="small">${md(g.shortcutsNote)}</p>
</section>
</div>
</main>
${footer({ loc, c, page, root })}
</body>
</html>
`;
  write(join(DIST, pageDir, 'index.html'), html);
}

// ------------------------------------------------------------------ pages

/** Writes a page with the site's header and footer around `main`. */
async function shell({ loc, c, page, title, description, bodyClass, main }) {
  const pageDir = `${loc.dir ? `${loc.dir}/` : ''}${page.replace(/\/$/, '')}`;
  const root = up(pageDir);
  const html = `${head({ loc, c, title, description, page, root })}
<body class="${bodyClass}">
${await header({ loc, c, page, root, home: false })}
${main(root)}
${footer({ loc, c, page, root })}
</body>
</html>
`;
  write(join(DIST, pageDir, 'index.html'), html);
}

/** Lines of commands with a comment after each, and a copy button. */
function codeBlock(lines, c) {
  const width = Math.max(...lines.map(([cmd]) => cmd.length));
  const body = lines
    .map(
      ([cmd, note]) =>
        `<span class="cmd">${esc(cmd)}</span>${note && width < 64 ? `${' '.repeat(width - cmd.length + 2)}<span class="cm"># ${esc(note)}</span>` : ''}`,
    )
    .join('\n');
  const notes =
    width >= 64 && lines.some(([, n]) => n)
      ? `<ul class="code-notes">${lines
          .filter(([, n]) => n)
          .map(([cmd, n]) => `<li><code>${esc(cmd)}</code> ${esc(n)}</li>`)
          .join('')}</ul>`
      : '';
  return `<div class="code sticker"><pre><code>${body}</code></pre><button type="button" class="copy" data-copy="${esc(lines.map(([cmd]) => cmd).join('\n'))}" data-done="${esc(c.develop.copied)}">${esc(c.develop.copy)}</button></div>${notes}`;
}

/** A repository path or a web address, as a link. */
const docHref = (target) => (/^https?:/.test(target) ? target : `${BLOB}/${target}`);

const COMPARISON = readComparison(join(ROOT, 'docs/COMPARISON.md'));

async function comparePage(loc) {
  const c = content[loc.code];
  const k = c.comparePage;
  const tr = (s) => (loc.code === 'en' ? s : (k.t[s] ?? content.en.comparePage.t[s] ?? s));
  const date = longDate(loc, CHECKED);
  const toolByCol = TOOLS.map((t) => t);

  const cell = (raw) => {
    const stand = /^\*\*.*\*\*$/.test(raw);
    const v = raw.replace(/\*\*/g, '');
    const cls = stand ? ' stand' : '';
    if (v === 'Yes') return `<td class="y${cls}"><span>${esc(c.compare.yes)}</span></td>`;
    if (v === 'Partly') return `<td class="p${cls}"><span>${esc(c.compare.partly)}</span></td>`;
    if (v === '-' || v === '')
      return `<td class="n"><span aria-label="${esc(c.compare.notMentioned)}">–</span></td>`;
    const text = tr(v);
    if (/^Yes\b/.test(v)) return `<td class="y note${cls}"><i></i>${md(text)}</td>`;
    if (/^Partly\b/.test(v)) return `<td class="p note${cls}"><i></i>${md(text)}</td>`;
    return `<td class="note${cls}">${md(text)}</td>`;
  };
  const head = toolByCol
    .map((t) =>
      t.self
        ? `<th scope="col" class="self">${esc(c.compare.thisApp)}</th>`
        : `<th scope="col"><a href="${t.url}" rel="noopener">${esc(t.name)}</a></th>`,
    )
    .join('');

  const sections = COMPARISON.sections
    .map((sec) => {
      found(
        loc,
        'compare',
        `compare/#${sec.id}`,
        tr(sec.title),
        sec.rows.map((r) => tr(r.label)).join(' · '),
      );
      for (const r of sec.rows)
        found(loc, 'compare', `compare/#${sec.id}`, tr(r.label), tr(sec.title));
      return `<section id="${sec.id}" class="cmp-sec" aria-labelledby="${sec.id}-h">
<h2 id="${sec.id}-h" class="tab">${esc(tr(sec.title))}</h2>
${sec.lead.map((p) => `<p class="lead small">${md(tr(p))}</p>`).join('')}
<div class="table-wrap sticker" tabindex="0" role="region" aria-labelledby="${sec.id}-h">
<table class="cmp">
<thead><tr><td></td>${head}</tr></thead>
<tbody>${sec.rows.map((r) => `<tr><th scope="row">${md(tr(r.label))}</th>${r.cells.map(cell).join('')}</tr>`).join('')}</tbody>
</table>
</div>
</section>`;
    })
    .join('\n');

  const tools = COMPARISON.tools
    .map((t, i) => {
      const about = tr(t.about);
      const name = t.url ? `<a href="${t.url}" rel="noopener">${esc(t.name)}</a>` : esc(t.name);
      return `<li class="tool-card sticker" style="--r:${[-1, 1.2, -0.6, 0.8, -1.2, 0.5, -0.8, 1][i % 8]}deg"><h3>${name}</h3><p>${md(about)}</p></li>`;
    })
    .join('');

  const leftOut = COMPARISON.leftOut.map((x) => `<li>${md(tr(x))}</li>`).join('');

  // Where each column was checked.
  const sources = [
    [
      c.compare.thisApp,
      [
        [`${REPO}`, k.thisRepo],
        [`${REPO}/releases`, k.releases],
      ],
    ],
    [
      'whyamihere773',
      [
        [TOOLS[1].url, k.readme],
        [`${TOOLS[1].url}/releases`, k.releases],
      ],
    ],
    [
      'KToolBox',
      [
        [TOOLS[2].url, k.docs],
        ['https://github.com/Ljzd-PRO/KToolBox', k.readme],
        ['https://github.com/Ljzd-PRO/KToolBox/releases', k.releases],
      ],
    ],
    [
      'Yuvi9587',
      [
        [TOOLS[3].url, k.readme],
        [`${TOOLS[3].url}/releases`, k.releases],
      ],
    ],
    [
      'gallery-dl',
      [
        [TOOLS[4].url, k.readme],
        [`${TOOLS[4].url}/releases`, k.releases],
      ],
    ],
    [
      'kumono',
      [
        [TOOLS[5].url, k.readme],
        [`${TOOLS[5].url}/releases`, k.releases],
      ],
    ],
  ]
    .map(
      ([name, links]) =>
        `<li><b>${esc(name)}</b> ${links.map(([href, label]) => `<a href="${href}" rel="noopener">${esc(label)}</a>`).join(' · ')}</li>`,
    )
    .join('');

  found(loc, 'compare', 'compare/', k.title, fill(k.lead, { date: '' }));
  found(
    loc,
    'compare',
    'compare/#tools',
    k.toolsTitle,
    COMPARISON.tools.map((t) => t.name).join(' '),
  );
  found(loc, 'compare', 'compare/#left-out', k.leftOutTitle, COMPARISON.leftOut.map(tr).join(' '));
  found(loc, 'compare', 'compare/#sources', k.sourcesTitle, k.sourcesLead);

  const jump = COMPARISON.sections
    .map((sec) => `<li><a href="#${sec.id}">${esc(tr(sec.title))}</a></li>`)
    .concat(
      `<li><a href="#left-out">${esc(k.leftOutTitle)}</a></li>`,
      `<li><a href="#sources">${esc(k.sourcesTitle)}</a></li>`,
    )
    .join('');

  await shell({
    loc,
    c,
    page: 'compare/',
    title: c.meta.compareTitle,
    description: c.meta.compareDescription,
    bodyClass: 'comparepage',
    main: (root) => `<main id="main" class="wrap cmp-main">
<p class="crumb"><a href="${root}${loc.dir ? `${loc.dir}/` : ''}">← ${esc(c.guide.back)}</a></p>
<h1>${esc(k.title)}</h1>
<p class="lead">${md(fill(k.lead, { date }))}</p>
<div class="legend sticker">
<h2 class="vh">${esc(k.legendTitle)}</h2>
<ul>
<li class="y"><span>${esc(c.compare.yes)}</span>${esc(k.legend.yes)}</li>
<li class="p"><span>${esc(c.compare.partly)}</span>${esc(k.legend.partly)}</li>
<li class="n"><span>–</span>${esc(k.legend.none)}</li>
<li class="y stand"><span>${esc(c.compare.yes)}</span>${esc(k.legend.stand)}</li>
</ul>
</div>
<nav class="jump" aria-label="${esc(k.jump)}"><b>${esc(k.jump)}</b><ul>${jump}</ul></nav>
<section id="tools" class="cmp-sec" aria-labelledby="tools-h">
<h2 id="tools-h" class="tab">${esc(k.toolsTitle)}</h2>
<ul class="tool-cards">${tools}</ul>
</section>
${sections}
<section id="left-out" class="cmp-sec" aria-labelledby="left-out-h">
<h2 id="left-out-h" class="tab">${esc(k.leftOutTitle)}</h2>
<p class="lead">${esc(k.leftOutLead)}</p>
<ul class="ticks left-out">${leftOut}</ul>
</section>
<section id="sources" class="cmp-sec" aria-labelledby="sources-h">
<h2 id="sources-h" class="tab">${esc(k.sourcesTitle)}</h2>
<p class="lead">${esc(k.sourcesLead)} ${esc(c.compare.sizesNote)}</p>
<ul class="sources sticker card">${sources}</ul>
<p class="cmp-note">${fill(esc(k.wrong), { link: `<a href="${REPO}/issues">${esc(k.wrongLink)}</a>` })} <a href="${BLOB}/docs/COMPARISON.md">${esc(k.inEnglish)}</a></p>
</section>
</main>`,
  });
}

async function developPage(loc) {
  const c = content[loc.code];
  const d = c.develop;
  const paras = (list = []) => list.map((p) => `<p>${md(p)}</p>`).join('');
  const links = (list = []) =>
    list.length
      ? `<p class="doc-links">${list.map(([target, label]) => `<a href="${docHref(target)}" rel="noopener">${esc(label)}</a>`).join('')}</p>`
      : '';

  const sections = [];
  for (const sec of d.sections) {
    const parts = [];
    const codeFirst = ['clone', 'run', 'build'].includes(sec.id);
    if (sec.code && codeFirst) parts.push(codeBlock(sec.code, c));
    parts.push(paras(sec.body));
    if (sec.tabs) {
      parts.push(`<div class="os-tabs" data-tabs>
<div class="seg" role="tablist">${sec.tabs
        .map(
          (t, i) =>
            `<button type="button" role="tab" id="tab-${t.os}" aria-controls="pane-${t.os}" aria-selected="${i === 0}" data-os="${t.os}">${esc(t.label)}</button>`,
        )
        .join('')}</div>
${sec.tabs
  .map(
    (t, i) =>
      `<div class="pane" role="tabpanel" id="pane-${t.os}" aria-labelledby="tab-${t.os}"${i ? ' hidden' : ''}>${paras(t.body)}${t.code?.length ? codeBlock(t.code, c) : ''}${paras(t.after)}</div>`,
  )
  .join('')}
</div>`);
    }
    if (sec.code && !codeFirst && !sec.steps) parts.push(codeBlock(sec.code, c));
    if (sec.list)
      parts.push(`<ul class="ticks">${sec.list.map((x) => `<li>${md(x)}</li>`).join('')}</ul>`);
    if (sec.steps)
      parts.push(`<ol class="nums">${sec.steps.map((x) => `<li>${md(x)}</li>`).join('')}</ol>`);
    if (sec.steps && sec.code) parts.push(codeBlock(sec.code, c));
    if (sec.table)
      parts.push(
        `<div class="table-wrap"><table class="plain"><thead><tr>${sec.table.head
          .map((h) => `<th scope="col">${esc(h)}</th>`)
          .join('')}</tr></thead><tbody>${sec.table.rows
          .map(
            (r) =>
              `<tr>${r.map((x, i) => (i ? `<td>${md(x)}</td>` : `<th scope="row">${md(x)}</th>`)).join('')}</tr>`,
          )
          .join('')}</tbody></table></div>`,
      );
    if (sec.paths)
      parts.push(
        `<div class="table-wrap"><table class="plain paths"><tbody>${sec.paths
          .map(([path, what]) => `<tr><td><code>${esc(path)}</code></td><td>${md(what)}</td></tr>`)
          .join('')}</tbody></table></div>`,
      );
    parts.push(paras(sec.after));
    if (sec.code2) parts.push(codeBlock(sec.code2, c));
    parts.push(paras(sec.after2));
    parts.push(links(sec.links));
    found(
      loc,
      'develop',
      `develop/#${sec.id}`,
      sec.title,
      [...(sec.body ?? []), ...(sec.list ?? []), ...(sec.code ?? []).map(([x]) => x)].join(' '),
    );
    sections.push(`<section id="${sec.id}" class="dev-sec topic sticker" aria-labelledby="${sec.id}-h">
<h2 id="${sec.id}-h">${await ic(DEV_ICONS[sec.id] ?? 'book')}<span>${esc(sec.title)}</span><a class="anchor" href="#${sec.id}" aria-label="#">#</a></h2>
${parts.filter(Boolean).join('\n')}
</section>`);
  }
  found(loc, 'develop', 'develop/', d.title, d.lead);
  const toc = d.sections
    .map((sec) => `<li><a href="#${sec.id}">${esc(sec.title)}</a></li>`)
    .join('');

  await shell({
    loc,
    c,
    page: 'develop/',
    title: c.meta.developTitle,
    description: c.meta.developDescription,
    bodyClass: 'develop',
    main: (root) => `<main id="main" class="wrap guide-layout">
<aside class="toc">
<div class="toc-in sticker">
<nav aria-label="${esc(d.onThisPage)}"><h2>${esc(d.onThisPage)}</h2><ul>${toc}</ul></nav>
</div>
</aside>
<div class="guide-body">
<p class="crumb"><a href="${root}${loc.dir ? `${loc.dir}/` : ''}">← ${esc(c.guide.back)}</a></p>
<h1>${esc(d.title)}</h1>
<p class="lead">${md(d.lead)}</p>
${sections.join('\n')}
</div>
</main>`,
  });
}

const DEV_ICONS = {
  overview: 'layers',
  needs: 'tools',
  clone: 'github',
  run: 'play',
  tests: 'checkAll',
  build: 'archive',
  android: 'paw',
  layout: 'folderOpen',
  translate: 'language',
  contribute: 'heart',
  security: 'shieldLock',
  releases: 'rocket',
  site: 'web',
};

// ------------------------------------------------------------------ 404

async function notFound() {
  const loc = LOCALES[0];
  const c = content.en;
  const root = BASE;
  const others = LOCALES.slice(1)
    .map(
      (l) =>
        `<li lang="${l.tag}"><a href="${BASE}${l.dir}/">${esc(content[l.code].notFound.home)}</a> <span>(${esc(l.name)})</span></li>`,
    )
    .join('');
  const html = `${head({ loc, c, title: c.meta.notFoundTitle, description: c.notFound.body, page: '404.html', root })}
<body class="lost">
${await header({ loc, c, page: '', root, home: false })}
<main id="main" class="wrap lost-main">
<div class="cat big" data-mascot>${await art.mascot('sticker', 'mascot')}</div>
<h1>${esc(c.notFound.title)}</h1>
<p class="lead">${esc(c.notFound.body)}</p>
<p><a class="btn primary" href="${BASE}">${esc(c.notFound.home)}</a></p>
<ul class="lost-langs">${others}</ul>
</main>
${footer({ loc, c, page: '', root })}
</body>
</html>
`;
  write(
    join(DIST, '404.html'),
    html.replace(/<link rel="canonical"[^>]+>\n/, '').replace(/<link rel="alternate"[^>]+>\n/g, ''),
  );
}

// ------------------------------------------------------------------ assets

/** The look variables from the app's own stylesheet, for the look switcher. */
function lookVars() {
  const css = readFileSync(join(ROOT, 'src/ui/styles/looks.css'), 'utf8');
  const out = [];
  for (const look of HAND_LOOKS) {
    const start = css.indexOf(`[data-look='${look}'] {`);
    const end = css.indexOf('\n}', start);
    const body = css.slice(css.indexOf('{', start) + 1, end);
    out.push(`html[data-look='${look}'], [data-look='${look}'] {${body}\n}`);
  }
  return out.join('\n\n');
}

async function iconSets() {
  // Every icon on the site, drawn in every look, for the look switcher.
  const names = new Set([...iconCache.keys()].map((k) => k.split(':')[1]));
  for (const look of LOOKS) {
    const set = {};
    for (const n of names)
      set[n] = (await icon(n, look)).replace(/^<svg class="ic"/, '<svg class="ic"');
    write(join(DIST, 'assets', 'icons', `${look}.json`), JSON.stringify(set));
  }
}

function banners() {
  return Object.fromEntries(
    LOCALES.map((l) => [
      l.tag.toLowerCase(),
      { dir: l.dir, name: l.name, tag: l.tag, ...content[l.code].langBanner },
    ]),
  );
}

function demo() {
  const out = join(DIST, 'demo');
  if (!WITH_DEMO && existsSync(join(SITE, '.demo-cache'))) {
    cpSync(join(SITE, '.demo-cache'), out, { recursive: true });
    return;
  }
  execFileSync(
    'npx',
    [
      'vite',
      'build',
      '--base=./',
      '--mode',
      'demo',
      '--outDir',
      join(SITE, '.demo-cache'),
      '--emptyOutDir',
    ],
    {
      cwd: ROOT,
      stdio: 'inherit',
    },
  );
  cpSync(join(SITE, '.demo-cache'), out, { recursive: true });
}

/** The film with narration in this language, or the music-only cut. */
const filmFile = (loc) => (VOICED.includes(loc.code) ? `film-${loc.code}.mp4` : 'film.mp4');
let VOICED = [];

const clock = (s) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`;

let FILM = { ready: false, chapters: [] };
const STAMP = Date.now().toString(36);

// ------------------------------------------------------------------ main

rmSync(DIST, { recursive: true, force: true });
mkdirSync(DIST, { recursive: true });
if (hasMedia('film/film.json'))
  FILM = { ready: hasMedia('film/film.mp4'), ...read(join(mediaDir, 'film/film.json')) };
if (hasMedia('film/voice.json'))
  VOICED = Object.keys(read(join(mediaDir, 'film/voice.json')).languages).filter((code) =>
    hasMedia(`film/film-${code}.mp4`),
  );

LANG_ICON = await icon('language');
UPDATE_ICON = await icon('update');
UP_ICON = await icon('arrowUp');
for (const loc of LOCALES) {
  await home(loc);
  await guide(loc);
  await comparePage(loc);
  await developPage(loc);
  write(join(DIST, 'assets/search', `${loc.code}.json`), JSON.stringify(SEARCH[loc.code]));
}
await notFound();
await iconSets();

const css = readFileSync(join(SITE, 'static/site.css'), 'utf8');
write(
  join(DIST, 'assets/site.css'),
  `${css}\n\n/* Look variables, from src/ui/styles/looks.css */\n${lookVars()}\n`,
);
const js = readFileSync(join(SITE, 'static/site.js'), 'utf8');
write(
  join(DIST, 'assets/site.js'),
  js
    .replace('= __BANNERS__;', `= ${JSON.stringify(banners())};`)
    .replace('= __LOOKS__;', `= ${JSON.stringify(LOOKS)};`),
);
cpSync(join(ROOT, 'public/fonts'), join(DIST, 'assets/fonts'), { recursive: true });
for (const f of readdirSync(join(SITE, 'static'))) {
  if (!/\.(css|js)$/.test(f))
    cpSync(join(SITE, 'static', f), join(DIST, 'assets', f), { recursive: true });
}
if (existsSync(mediaDir)) cpSync(mediaDir, join(DIST, 'media'), { recursive: true });
if (FILM.ready) {
  // Captions for the film in every language, from its cue times and each
  // language's film.cues.
  const stamp = (t) => {
    const ms = Math.round(t * 1000);
    const p = (n, w = 2) => String(n).padStart(w, '0');
    return `${p(Math.floor(ms / 3600000))}:${p(Math.floor(ms / 60000) % 60)}:${p(Math.floor(ms / 1000) % 60)}.${p(ms % 1000, 3)}`;
  };
  // Long cues are split into two balanced lines, so no player has to wrap
  // them (Chinese and Japanese have no spaces to wrap at).
  const twoLines = (text, cjk, wide) => {
    if (text.length <= (wide ? 20 : 52)) return text;
    const mid = text.length / 2;
    // The break nearest the middle, among places where `after` says one may go.
    const near = (after, within) => {
      let best = -1;
      for (let i = 2; i < text.length - 2; i++) {
        if (after(i) && (best < 0 || Math.abs(i - mid) < Math.abs(best - mid))) best = i;
      }
      return best >= 0 && Math.abs(best - mid) <= within ? best : -1;
    };
    let at = cjk
      ? near((i) => '、。，；：'.includes(text[i - 1]), text.length / 6)
      : near((i) => text[i] === ' ', text.length / 4);
    // In Japanese and Chinese, after a particle is the next best place.
    if (at < 0 && cjk) {
      at = near(
        (i) => 'をはがにでともの的和或'.includes(text[i - 1]) && text[i] !== ' ',
        text.length / 4,
      );
    }
    if (at < 0) at = Math.round(mid);
    return `${text.slice(0, at).trimEnd()}\n${text.slice(at).trimStart()}`;
  };
  for (const l of LOCALES) {
    const cjk = l.code === 'ja' || l.code === 'zh_CN';
    const wide = cjk || l.code === 'ko';
    const cues = FILM.cues
      .map(
        (q) =>
          `${stamp(q.start)} --> ${stamp(q.end)} line:82% size:92%\n${twoLines(content[l.code].film.cues[q.id], cjk, wide)}`,
      )
      .join('\n\n');
    write(join(DIST, 'media/film', `captions-${l.code}.vtt`), `WEBVTT\n\n${cues}\n`);
  }
}
write(join(DIST, '.nojekyll'), '');
demo();
await art.done();
// Comparison text a translation doesn't cover yet, so it can be filled in.
for (const l of LOCALES.slice(1)) {
  const missing = comparisonStrings(COMPARISON).filter((x) => !content[l.code].comparePage.t[x]);
  if (missing.length) console.warn(`${l.code}: ${missing.length} comparison strings in English`);
}
process.stdout.write(`Built ${LOCALES.length * 4 + 1} pages into ${relative(ROOT, DIST)}\n`);
