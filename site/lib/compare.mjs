// The comparison table on the home page: a short pick from
// docs/COMPARISON.md, checked against each project's own pages on the date
// below. Keep the two in step. y = yes, p = partly, n = not mentioned in the
// project's documentation; anything else is shown as written.
export const CHECKED = '2026-12-11';

export const TOOLS = [
  { name: 'Pawchive Downloader', self: true },
  { name: 'whyamihere773', url: 'https://github.com/whyamihere773/Pawchive-Downloader' },
  { name: 'KToolBox', url: 'https://ktoolbox.readthedocs.io/' },
  { name: 'Yuvi9587', url: 'https://github.com/Yuvi9587/Kemono-Downloader' },
  { name: 'gallery-dl', url: 'https://codeberg.org/mikf/gallery-dl' },
  { name: 'kumono', url: 'https://github.com/APT37/kumono' },
];

// Row ids are keys of compare.rows in the content files.
export const ROWS = [
  ['kind', ['app', 'desktop', 'cli', 'desktop', 'cli', 'cli']],
  ['download', ['5.9 MB', '388 MB', '43 MB*', '15 + 120 MB', '22 MB', '8 MB*']],
  ['release', ['2.3.0', '1.5.3', '1.1.0', '10.01', '1.32.22', '0.77.1']],
  ['kemonoCoomer', ['y', 'off', 'n', 'y', 'y', 'y']],
  ['resume', ['y', 'y', 'p', 'y', 'y', 'y']],
  ['sha', ['y', 'n', 'n', 'n', 'n', 'y']],
  ['outside', ['y', 'y', 'n', 'y', 'p', 'n']],
  ['creatorSearch', ['y', 'n', 'y', 'n', 'n', 'n']],
  ['watch', ['y', 'y', 'y', 'n', 'n', 'n']],
  ['zip', ['y', 'n', 'n', 'n', 'p', 'n']],
  ['polite', ['y', 'y', 'y', 'n', 'y', 'p']],
  ['retries', ['y', 'y', 'n', 'n', 'n', 'n']],
  ['gallery', ['y', 'y', 'n', 'n', 'n', 'n']],
  ['organize', ['y', 'n', 'n', 'n', 'n', 'n']],
  ['backup', ['y', 'p', 'n', 'n', 'n', 'n']],
  ['extension', ['y', 'n', 'n', 'n', 'n', 'n']],
  ['languages', ['9', '14', 'n', 'n', '1', '1']],
];
