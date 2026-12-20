// Draws the app's own hand-drawn icons and waving cat for the website, with
// the same code the app uses (src/ui/looks), so the site and the app match.
import { createServer } from 'vite';

let looksModule;
let pathsModule;
let server;

async function load() {
  if (looksModule) return looksModule;
  server = await createServer({
    configFile: false,
    logLevel: 'silent',
    server: { middlewareMode: true, hmr: false },
    appType: 'custom',
    optimizeDeps: { noDiscovery: true, include: [] },
  });
  looksModule = await server.ssrLoadModule('/src/ui/looks/looks.ts');
  pathsModule = await server.ssrLoadModule('/src/ui/icon-paths.generated.ts');
  return looksModule;
}

const attr = (layer) =>
  [
    `d="${layer.d}"`,
    `style="fill:${layer.fill ?? 'none'};${layer.stroke ? `stroke:${layer.stroke};` : ''}${
      layer.width ? `stroke-width:${layer.width};` : ''
    }${layer.opacity != null ? `opacity:${layer.opacity};` : ''}"`,
  ].join(' ');

/** An icon in one look, as an inline SVG string (24 box). */
export async function icon(name, look = 'sticker', cls = 'ic') {
  const m = await load();
  if (look === 'standard') {
    // Standard draws the Nerd Font outline itself, as the app does.
    return `<svg class="${cls} plain" viewBox="0 0 24 24" aria-hidden="true" focusable="false"><path d="${pathsModule.ICON_PATHS[name]}"/></svg>`;
  }
  const layers = m.iconSketch(name, look);
  return `<svg class="${cls}" viewBox="-2 -2 28 28" aria-hidden="true" focusable="false" stroke-linecap="round" stroke-linejoin="round">${layers
    .map((l) => `<path ${attr(l)}/>`)
    .join('')}</svg>`;
}

/** The waving cat in one look. */
export async function mascot(look = 'sticker', cls = 'mascot') {
  const m = await load();
  const [x, y, w, h] = m.MASCOT_BOX;
  const layers = m.mascotSketch(look);
  return `<svg class="${cls}" viewBox="${x} ${y} ${w} ${h}" aria-hidden="true" focusable="false" stroke-linecap="round" stroke-linejoin="round">${layers
    .map((l) => `<path ${attr(l)}/>`)
    .join('')}</svg>`;
}

export async function looks() {
  return (await load()).LOOK_INFO;
}

export async function done() {
  if (server) await server.close();
}
