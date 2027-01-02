/**
 * Beekeeper brand asset generator (run with `npm run icons`).
 *
 * Renders every brand asset from the sources in assets/brand/ with resvg and writes it under assets/
 * and docs/. Output is byte-for-byte deterministic and unchanged files are not rewritten, so running
 * the script twice leaves the working tree untouched.
 *
 *   assets/icon.svg, icon.png (1024), icon.ico (16-256)  app icon (electron-builder win.icon)
 *   assets/icons/icon-<size>.png                          16 - 512 px PNG set
 *   assets/tray/tray-<state>-<theme>[@2x].png             16 / 32 px tray frames
 *   assets/tray/tray-<state>-<theme>.ico                  16 / 20 / 24 / 32 px tray icons
 *   assets/installer/*.bmp                                NSIS sidebar + header artwork
 *   assets/logo.svg, docs/banner.png                      lockup + hero
 *   docs/assets/logo.png, brand-card.png, banner.svg      README art (banner.svg from the layout
 *                                                         in assets/brand/readme-banner.svg)
 *
 * beekeeper-mark.svg is drawn above 32 px; beekeeper-mark-small.svg at 16 - 32 px and in the tray,
 * with its three voice bars moved onto whole pixels. beekeeper-wordmark.svg is "Beekeeper" outlined
 * from Inter at weight 650 (resvg cannot set the weight of a variable font); other text is set in
 * Inter Regular.
 *
 * Tray icons are shipped as .ico as well because on Windows Electron's Tray only reads the 1x
 * bitmap of a PNG (the @2x file is ignored) but loads an .ico at the system small-icon size
 * (16 / 20 / 24 / 32 px at 100 / 125 / 150 / 200 % display scaling).
 */
import { existsSync, readFileSync } from 'node:fs';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { Resvg } from '@resvg/resvg-js';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
/** The Inter that the notch ships, so that text renders the same on every system. */
const INTER = path.join(ROOT, 'native/crates/beekeeper-notch/assets/Inter.ttf');

/* ------------------------------------------------------------------------------------------ */
/* Palette and brand sources                                                                   */
/* ------------------------------------------------------------------------------------------ */

const NIGHT = '#0B1426';
const DEEP_SKY = '#2A74D9';
const SKY = '#5BB8FF';
const HONEY = '#FFC94D';
const PALE_HONEY = '#FFE7A8';
const FROST = '#EAF2FF';

const readBrand = (file) =>
  readFileSync(path.join(ROOT, 'assets/brand', file), 'utf8').replace(/\r\n/g, '\n');

/** The first capture of `pattern` in a brand source: a source that no longer has it fails the run. */
function part(file, svg, pattern) {
  const found = pattern.exec(svg);
  if (!found) throw new Error(`assets/brand/${file}: ${pattern} not found`);
  return found[1];
}

const MARK = readBrand('beekeeper-mark.svg');

const SMALL = (() => {
  const file = 'beekeeper-mark-small.svg';
  const svg = readBrand(file);
  return {
    svg,
    gradient: part(file, svg, /(<linearGradient id="b"[\s\S]*?<\/linearGradient>)/),
    hexagon: part(file, svg, /<path d="([^"]+)"/),
    rim: part(file, svg, /stroke="(#[\dA-Fa-f]{6})"/),
    rimWidth: Number(part(file, svg, /stroke-width="(\d+)"/)),
    bar: part(file, svg, /<g fill="(#[\dA-Fa-f]{6})">/),
  };
})();

const WORDMARK = (() => {
  const file = 'beekeeper-wordmark.svg';
  const svg = readBrand(file);
  const [left, , width] = part(file, svg, /viewBox="([^"]+)"/)
    .split(' ')
    .map(Number);
  return { left, width, path: part(file, svg, / d="([^"]+)"/) };
})();

/** Short, deterministic number formatting for SVG attributes. */
function n(value) {
  const s = String(Math.round(value * 1000) / 1000);
  return s === '-0' ? '0' : s;
}

/** A mark inside another drawing, `size` px square at (x, y). */
function placed(svg, x, y, size) {
  return svg.replace(
    /<svg [^>]*>/,
    `<svg x="${n(x)}" y="${n(y)}" width="${n(size)}" height="${n(size)}" viewBox="0 0 1024 1024">`,
  );
}

const wordmarkWidth = (size) => (WORDMARK.width * size) / 1000;

/** The wordmark, one solid colour, with its left edge at x and its baseline at y. */
function wordmark(x, y, size, paint) {
  const k = size / 1000;
  return `<path transform="translate(${n(x - WORDMARK.left * k)} ${n(y)}) scale(${n(k)})" ${paint} d="${WORDMARK.path}"/>`;
}

/* ------------------------------------------------------------------------------------------ */
/* Small mark (16 - 32 px) and tray states                                                     */
/* ------------------------------------------------------------------------------------------ */

const SMALL_MAX = 32;

/**
 * The small mark's bars on whole pixels at each size: their width, the left edge of the first one
 * (the third mirrors it) and the heights of the side and middle bars.
 */
const BARS = {
  16: { width: 2, left: 3, side: 4, middle: 8 },
  20: { width: 2, left: 4, side: 6, middle: 12 },
  24: { width: 4, left: 4, side: 6, middle: 14 },
  30: { width: 4, left: 6, side: 8, middle: 16 },
  32: { width: 4, left: 7, side: 8, middle: 18 },
};

/** The small mark at `size` px; the tray states change its rim and bars, and add a badge. */
function smallMarkSvg(size, options = {}) {
  const grid = BARS[size];
  const {
    rim = SMALL.rim,
    rimWidth = SMALL.rimWidth,
    barFill = SMALL.bar,
    heights = [grid.side, grid.middle, grid.side],
    badge = '',
  } = options;
  const lefts = [grid.left, (size - grid.width) / 2, size - grid.left - grid.width];
  const bars = heights
    .map(
      (height, i) =>
        `<rect x="${lefts[i]}" y="${(size - height) / 2}" width="${grid.width}" height="${height}" rx="${grid.width / 2}" fill="${barFill}"/>`,
    )
    .join('\n  ');
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 ${size} ${size}">
  <defs>
    ${SMALL.gradient}
    <linearGradient id="hot" x1="0" y1="0" x2="0" y2="${size}" gradientUnits="userSpaceOnUse">
      <stop offset="0.15" stop-color="${PALE_HONEY}"/>
      <stop offset="0.85" stop-color="${HONEY}"/>
    </linearGradient>
  </defs>
  <path d="${SMALL.hexagon}" transform="scale(${size / 1024})" fill="url(#b)" stroke="${rim}" stroke-width="${rimWidth}" stroke-linejoin="round"/>
  ${bars}
  ${badge}
</svg>
`;
}

/** The tray mark's rim: its own light one on a dark taskbar, deep blue on a light one. */
const TRAY_RIMS = { light: '#12306C', dark: SMALL.rim };

/**
 * Bar heights in one frame of the 8-frame listening loop: a voice wave running left to right, in
 * even steps so that the bars stay centred on whole pixels.
 */
function listeningHeights(size, frame) {
  return [0, 1, 2].map((i) => {
    const level = 0.5 + 0.5 * Math.sin(2 * Math.PI * (frame / 8 - i / 3));
    const [low, high] = [size / 4, size * (i === 1 ? 0.75 : 0.55)];
    return 2 * Math.round((low + (high - low) * level) / 2);
  });
}

/**
 * Idle is the small mark. Armed (the wake word listens) adds a honey badge in the upper right,
 * clear of the red dot that the app paints in the lower right (src/main/trayDot.ts). While
 * listening the rim turns honey and the brightened bars move.
 */
function trayGlyphSvg(size, { theme, state, frame = 0 }) {
  if (state === 'listening') {
    return smallMarkSvg(size, {
      rim: HONEY,
      rimWidth: 64,
      heights: listeningHeights(size, frame),
      barFill: 'url(#hot)',
    });
  }
  const k = size / 16;
  const dot = (r, fill) =>
    `<circle cx="${n(12.75 * k)}" cy="${n(3.25 * k)}" r="${n(r * k)}" fill="${fill}"/>`;
  const badge = state === 'armed' ? `${dot(3.25, NIGHT)}${dot(2.25, HONEY)}` : '';
  return smallMarkSvg(size, { rim: TRAY_RIMS[theme], badge });
}

/* ------------------------------------------------------------------------------------------ */
/* Rendering + encoders                                                                        */
/* ------------------------------------------------------------------------------------------ */

function renderSvg(svg, width, { text = false } = {}) {
  const resvg = new Resvg(svg, {
    fitTo: { mode: 'width', value: width },
    font: text
      ? { loadSystemFonts: false, fontFiles: [INTER], defaultFontFamily: 'Inter' }
      : { loadSystemFonts: false },
  });
  const image = resvg.render();
  return { png: image.asPng(), pixels: image.pixels, width: image.width, height: image.height };
}

const PNG_SIGNATURE = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);

function readPngSize(buffer) {
  if (buffer.length < 24 || !buffer.subarray(0, 8).equals(PNG_SIGNATURE)) {
    throw new Error('not a PNG file');
  }
  return { width: buffer.readUInt32BE(16), height: buffer.readUInt32BE(20) };
}

/** ICO container (ICONDIR + ICONDIRENTRY[]) holding one PNG-compressed image per size. */
function encodeIco(images) {
  const sorted = [...images].sort((a, b) => a.size - b.size);
  const head = Buffer.alloc(6 + 16 * sorted.length);
  head.writeUInt16LE(1, 2); // image type: icon
  head.writeUInt16LE(sorted.length, 4);
  let offset = head.length;
  sorted.forEach(({ size, png }, i) => {
    const at = 6 + 16 * i;
    head.writeUInt8(size >= 256 ? 0 : size, at); // 0 stands for 256
    head.writeUInt8(size >= 256 ? 0 : size, at + 1);
    head.writeUInt16LE(1, at + 4); // colour planes
    head.writeUInt16LE(32, at + 6); // bits per pixel
    head.writeUInt32LE(png.length, at + 8);
    head.writeUInt32LE(offset, at + 12);
    offset += png.length;
  });
  return Buffer.concat([head, ...sorted.map((image) => image.png)]);
}

function readIco(buffer) {
  if (buffer.length < 6 || buffer.readUInt16LE(0) !== 0 || buffer.readUInt16LE(2) !== 1) {
    throw new Error('not an ICO file');
  }
  return Array.from({ length: buffer.readUInt16LE(4) }, (_, i) => {
    const at = 6 + 16 * i;
    const offset = buffer.readUInt32LE(at + 12);
    return {
      width: buffer[at] || 256,
      height: buffer[at + 1] || 256,
      bits: buffer.readUInt16LE(at + 6),
      png: buffer.subarray(offset, offset + buffer.readUInt32LE(at + 8)),
    };
  });
}

/** Uncompressed 24-bit BMP (bottom-up rows padded to 4 bytes), the format NSIS requires. */
function encodeBmp24({ pixels, width, height }) {
  const rowBytes = Math.ceil((width * 3) / 4) * 4;
  const out = Buffer.alloc(54 + rowBytes * height);
  out.write('BM', 0, 'latin1');
  out.writeUInt32LE(out.length, 2);
  out.writeUInt32LE(54, 10); // pixel data offset
  out.writeUInt32LE(40, 14); // BITMAPINFOHEADER size
  out.writeInt32LE(width, 18);
  out.writeInt32LE(height, 22);
  out.writeUInt16LE(1, 26);
  out.writeUInt16LE(24, 28);
  out.writeUInt32LE(rowBytes * height, 34);
  out.writeInt32LE(2835, 38); // 72 dpi
  out.writeInt32LE(2835, 42);
  for (let y = 0; y < height; y++) {
    let at = 54 + (height - 1 - y) * rowBytes;
    for (let x = 0; x < width; x++) {
      const p = (y * width + x) * 4;
      if (pixels[p + 3] !== 255) throw new Error('BMP artwork must be fully opaque');
      out[at++] = pixels[p + 2];
      out[at++] = pixels[p + 1];
      out[at++] = pixels[p];
    }
  }
  return out;
}

function readBmp(buffer) {
  if (buffer.length < 54 || buffer.toString('latin1', 0, 2) !== 'BM') {
    throw new Error('not a BMP file');
  }
  return {
    width: buffer.readInt32LE(18),
    height: buffer.readInt32LE(22),
    bits: buffer.readUInt16LE(28),
    compression: buffer.readUInt32LE(30),
    fileSize: buffer.readUInt32LE(2),
  };
}

/* ------------------------------------------------------------------------------------------ */
/* Brand art: installer artwork, logo, banner, README card                                     */
/* ------------------------------------------------------------------------------------------ */

const TAGLINE = 'Voice-first desktop assistant for Windows';

/** Night falling into Deep sky along the vector `to`, with soft lights on top. */
function backdrop(idp, width, height, { to, glows }) {
  const lights = glows.map(
    ({ x, y, r, color, opacity }, i) =>
      `<radialGradient id="${idp}-light${i}" cx="${n(x)}" cy="${n(y)}" r="${n(r)}" gradientUnits="userSpaceOnUse">
      <stop offset="0" stop-color="${color}" stop-opacity="${opacity}"/>
      <stop offset="1" stop-color="${color}" stop-opacity="0"/>
    </radialGradient>`,
  );
  const defs = `<linearGradient id="${idp}-sky" x1="0" y1="0" x2="${to[0]}" y2="${to[1]}" gradientUnits="userSpaceOnUse">
      <stop offset="0.3" stop-color="${NIGHT}"/>
      <stop offset="1.25" stop-color="${DEEP_SKY}"/>
    </linearGradient>
    ${lights.join('\n    ')}`;
  const body = ['sky', ...glows.map((_, i) => `light${i}`)]
    .map((id) => `<rect width="${width}" height="${height}" fill="url(#${idp}-${id})"/>`)
    .join('\n  ');
  return { defs, body };
}

/** NSIS draws this on the finish page and in the uninstaller: the mark and the name, no text to translate. */
function sidebarSvg() {
  const [width, height, mark, text] = [164, 314, 132, 26];
  const sky = backdrop('sb', width, height, {
    to: [0, height * 1.3],
    glows: [
      { x: width / 2, y: 128, r: 110, color: SKY, opacity: 0.22 },
      { x: width / 2, y: 190, r: 80, color: HONEY, opacity: 0.32 },
    ],
  });
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}">
  <defs>${sky.defs}</defs>
  ${sky.body}
  ${placed(MARK, (width - mark) / 2, 62, mark)}
  ${wordmark((width - wordmarkWidth(text)) / 2, 224, text, `fill="${FROST}"`)}
</svg>
`;
}

/**
 * The assisted installer puts this at the right end of a white header strip (MUI_HEADERIMAGE_RIGHT),
 * so it fades from white into Frost: anything darker behind the mark would show as a box.
 */
function headerSvg() {
  const [width, height, mark] = [150, 57, 51];
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}">
  <defs><linearGradient id="hd-fade" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#FFFFFF"/><stop offset="1" stop-color="${FROST}"/></linearGradient></defs>
  <rect width="${width}" height="${height}" fill="url(#hd-fade)"/>
  ${placed(MARK, width - mark - 6, (height - mark) / 2, mark)}
</svg>
`;
}

/** Horizontal lockup; the wordmark turns Frost in dark colour schemes where CSS media apply. */
function logoSvg() {
  return `<svg xmlns="http://www.w3.org/2000/svg" width="1040" height="320" viewBox="0 0 1040 320">
  <title>Beekeeper</title>
  <style>
    .wordmark { fill: ${NIGHT}; }
    @media (prefers-color-scheme: dark) { .wordmark { fill: ${FROST}; } }
  </style>
  ${placed(MARK, 12, 20, 280)}
  ${wordmark(316, 214, 150, 'class="wordmark"')}
</svg>
`;
}

function bannerSvg() {
  const [width, height, mark, textX] = [1280, 400, 320, 492];
  const sky = backdrop('bn', width, height, {
    to: [width, height],
    glows: [
      { x: 284, y: 340, r: 320, color: HONEY, opacity: 0.2 },
      { x: 1100, y: 0, r: 640, color: SKY, opacity: 0.2 },
    ],
  });
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}">
  <title>Beekeeper — ${TAGLINE}</title>
  <defs>${sky.defs}</defs>
  ${sky.body}
  ${placed(MARK, 124, (height - mark) / 2, mark)}
  ${wordmark(textX, 222, 132, `fill="${FROST}"`)}
  <text x="${textX + 4}" y="290" font-family="Inter" font-size="34" fill="${FROST}" fill-opacity="0.8">${TAGLINE}</text>
  <rect x=".5" y=".5" width="${width - 1}" height="${height - 1}" fill="none" stroke="${FROST}" stroke-opacity="0.14"/>
</svg>
`;
}

/** The card in the middle of the README. */
function brandCardSvg() {
  const [width, height, mark, text] = [1140, 348, 112, 60];
  const sky = backdrop('bc', width, height, {
    // Past the bottom edge, so that the small lines stay on a dark blue.
    to: [0, height * 1.5],
    glows: [
      { x: width / 2, y: 70, r: 300, color: SKY, opacity: 0.18 },
      { x: width / 2, y: 430, r: 420, color: HONEY, opacity: 0.14 },
    ],
  });
  const line = (y, size, opacity, words) =>
    `<text x="${width / 2}" y="${y}" font-family="Inter" font-size="${size}" fill="${FROST}" fill-opacity="${opacity}" text-anchor="middle">${words}</text>`;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}">
  <title>Beekeeper</title>
  <defs>${sky.defs}<clipPath id="bc-card"><rect width="${width}" height="${height}" rx="32"/></clipPath></defs>
  <g clip-path="url(#bc-card)">${sky.body}</g>
  <rect x=".5" y=".5" width="${width - 1}" height="${height - 1}" rx="31.5" fill="none" stroke="${FROST}" stroke-opacity="0.14"/>
  ${placed(MARK, (width - mark) / 2, 16, mark)}
  ${wordmark((width - wordmarkWidth(text)) / 2, 180, text, `fill="${FROST}"`)}
  ${line(230, 28, 1, "Don't just use your computer. Talk to it.")}
  ${line(272, 22, 0.75, 'See. Understand. Act. Remember. Learn.')}
  ${line(312, 18, 0.75, 'A Windows-first, model-agnostic, self-learning AI desktop operator.')}
</svg>
`;
}

/* ------------------------------------------------------------------------------------------ */
/* Pipeline                                                                                    */
/* ------------------------------------------------------------------------------------------ */

const ICON_SIZES = [16, 20, 24, 30, 32, 36, 40, 48, 64, 128, 256, 512];
const ICO_SIZES = [16, 20, 24, 30, 32, 36, 40, 48, 64, 128, 256];
/** Windows loads tray icons at the system small-icon size: 16 / 20 / 24 / 32 px at 100 - 200 %. */
const TRAY_ICO_SIZES = [16, 20, 24, 32];
const TRAY_THEME_NAMES = ['light', 'dark'];
const TRAY_STATES = [
  { id: 'idle', state: 'idle', frame: 0 },
  { id: 'armed', state: 'armed', frame: 0 },
  ...Array.from({ length: 8 }, (_, frame) => ({
    id: `listening-${frame}`,
    state: 'listening',
    frame,
  })),
];

const written = [];

/** OneDrive briefly locks freshly written files, so transient EBUSY / EPERM errors are retried. */
async function writeWithRetry(target, content) {
  for (let attempt = 1; ; attempt++) {
    try {
      await writeFile(target, content);
      return;
    } catch (error) {
      const transient = ['EBUSY', 'EPERM', 'EACCES'].includes(error.code);
      if (!transient || attempt === 5) throw error;
      await new Promise((resolve) => setTimeout(resolve, 200 * attempt));
    }
  }
}

async function writeAsset(rel, data, group, expect) {
  const content = typeof data === 'string' ? Buffer.from(data, 'utf8') : data;
  const target = path.join(ROOT, rel);
  await mkdir(path.dirname(target), { recursive: true });
  let status = 'new';
  if (existsSync(target)) {
    status = (await readFile(target)).equals(content) ? 'unchanged' : 'updated';
  }
  if (status !== 'unchanged') await writeWithRetry(target, content);
  written.push({ rel, group, bytes: content.length, status, expect });
}

/**
 * Fails when anything painted reaches the outermost pixel ring (a clipped glow or shape). The full
 * mark's soft drop shadow fades out at the bottom edge, just under the allowed alpha.
 */
function assertNotClipped(label, { pixels, width, height }, maxAlpha = 8) {
  const check = (x, y) => {
    const alpha = pixels[(y * width + x) * 4 + 3];
    if (alpha > maxAlpha)
      throw new Error(`${label}: artwork touches the canvas edge (alpha ${alpha})`);
  };
  for (let i = 0; i < width; i++) {
    check(i, 0);
    check(i, height - 1);
  }
  for (let j = 0; j < height; j++) {
    check(0, j);
    check(width - 1, j);
  }
}

async function buildAppIcons() {
  const group = 'App icon';
  await writeAsset('assets/icon.svg', MARK, group, { svg: true });
  const renders = new Map();
  for (const size of ICON_SIZES) {
    const render = renderSvg(size <= SMALL_MAX ? smallMarkSvg(size) : MARK, size);
    if (size >= 128) assertNotClipped(`icon-${size}.png`, render);
    renders.set(size, render.png);
    await writeAsset(`assets/icons/icon-${size}.png`, render.png, group, { png: [size, size] });
  }
  const master = renderSvg(MARK, 1024);
  assertNotClipped('icon.png', master);
  await writeAsset('assets/icon.png', master.png, group, { png: [1024, 1024] });
  const ico = encodeIco(ICO_SIZES.map((size) => ({ size, png: renders.get(size) })));
  await writeAsset('assets/icon.ico', ico, group, { ico: ICO_SIZES });
}

async function buildTrayIcons() {
  const group = 'Tray';
  for (const theme of TRAY_THEME_NAMES) {
    for (const { id, state, frame } of TRAY_STATES) {
      const label = `tray-${id}-${theme}`;
      const renders = new Map(
        TRAY_ICO_SIZES.map((px) => [
          px,
          renderSvg(trayGlyphSvg(px, { theme, state, frame }), px).png,
        ]),
      );
      await writeAsset(`assets/tray/${label}.png`, renders.get(16), group, { png: [16, 16] });
      await writeAsset(`assets/tray/${label}@2x.png`, renders.get(32), group, { png: [32, 32] });
      const ico = encodeIco(TRAY_ICO_SIZES.map((size) => ({ size, png: renders.get(size) })));
      await writeAsset(`assets/tray/${label}.ico`, ico, group, { ico: TRAY_ICO_SIZES });
    }
  }
}

async function buildInstallerArt() {
  const group = 'Installer';
  const sidebar = renderSvg(sidebarSvg(), 164);
  await writeAsset('assets/installer/installer-sidebar.bmp', encodeBmp24(sidebar), group, {
    bmp: [164, 314],
  });
  const header = renderSvg(headerSvg(), 150);
  await writeAsset('assets/installer/installer-header.bmp', encodeBmp24(header), group, {
    bmp: [150, 57],
  });
}

async function buildBrandArt() {
  const group = 'Brand';
  await writeAsset('assets/logo.svg', logoSvg(), group, { svg: true });
  const banner = renderSvg(bannerSvg(), 1280, { text: true });
  await writeAsset('docs/banner.png', banner.png, group, { png: [1280, 400] });
  await writeAsset('docs/assets/logo.png', renderSvg(MARK, 256).png, group, { png: [256, 256] });
  const card = renderSvg(brandCardSvg(), 1140, { text: true });
  await writeAsset('docs/assets/brand-card.png', card.png, group, { png: [1140, 348] });
  const hero = readBrand('readme-banner.svg')
    .replace('<!-- small mark -->', placed(SMALL.svg, 92, 292, 22))
    .replace('<!-- mark -->', placed(MARK, 870, 56, 260))
    .replace('<!-- wordmark -->', wordmark(80, 170, 130, `fill="${FROST}"`));
  await writeAsset('docs/assets/banner.svg', hero, group, { svg: true });
}

/** Re-reads every written file and checks container structure and dimensions. */
async function verifyOutputs() {
  for (const entry of written) {
    const data = await readFile(path.join(ROOT, entry.rel));
    const { expect } = entry;
    const fail = (message) => {
      throw new Error(`${entry.rel}: ${message}`);
    };
    if (
      expect.svg &&
      !data
        .toString('utf8')
        .replace(/^<!--.*?-->\s*/, '')
        .startsWith('<svg')
    ) {
      fail('not an SVG');
    }
    if (expect.png) {
      const size = readPngSize(data);
      if (size.width !== expect.png[0] || size.height !== expect.png[1]) {
        fail(`expected ${expect.png.join('x')}, found ${size.width}x${size.height}`);
      }
    }
    if (expect.bmp) {
      const bmp = readBmp(data);
      const ok =
        bmp.width === expect.bmp[0] &&
        bmp.height === expect.bmp[1] &&
        bmp.bits === 24 &&
        bmp.compression === 0 &&
        bmp.fileSize === data.length;
      if (!ok) fail('not a valid 24-bit uncompressed BMP of the expected size');
    }
    if (expect.ico) {
      const images = readIco(data);
      const sizes = images.map((image) => image.width);
      if (sizes.join() !== expect.ico.join()) fail(`unexpected ICO sizes ${sizes.join(',')}`);
      for (const image of images) {
        const size = readPngSize(image.png);
        if (size.width !== image.width || size.height !== image.height || image.bits !== 32) {
          fail(`ICO entry ${image.width} does not match its PNG payload`);
        }
      }
    }
  }
}

function formatBytes(bytes) {
  return bytes < 1024 ? `${bytes} B` : `${(bytes / 1024).toFixed(1)} KB`;
}

function printSummary(seconds) {
  const groups = [...new Set(written.map((entry) => entry.group))];
  for (const group of groups) {
    const entries = written.filter((entry) => entry.group === group);
    console.log(`\n${group} (${entries.length} files)`);
    for (const entry of entries) {
      console.log(
        `  ${entry.status.padEnd(9)} ${entry.rel.padEnd(46)} ${formatBytes(entry.bytes).padStart(9)}`,
      );
    }
  }
  const count = (status) => written.filter((entry) => entry.status === status).length;
  const total = written.reduce((sum, entry) => sum + entry.bytes, 0);
  console.log(
    `\n${written.length} files, ${formatBytes(total)} - ${count('new')} new, ${count('updated')} updated, ${count('unchanged')} unchanged (${seconds.toFixed(1)}s)`,
  );
}

async function main() {
  const started = performance.now();
  await buildAppIcons();
  await buildTrayIcons();
  await buildInstallerArt();
  await buildBrandArt();
  await verifyOutputs();
  printSummary((performance.now() - started) / 1000);
}

main().catch((error) => {
  console.error(`\nIcon generation failed: ${error instanceof Error ? error.message : error}`);
  process.exitCode = 1;
});
