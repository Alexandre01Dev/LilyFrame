#!/usr/bin/env node
'use strict';
// scalpel's icon, drawn: `node tools/scalpel-window/make-icon.cjs` writes icons/scalpel-<size>.png (16 to 512).
//
// The picture is what scalpel shows: a stack of memory measured by category (the JS heap's orange, the native heap's
// blue, the page tables' green, as the window colours them) with a blade cutting across it, on the rounded square a
// macOS icon sits on, inside the system's margin (the body is 80% of the canvas, as Apple's grid has it).
//
// Drawn from distances rather than from a picture: each pixel is 16 samples (4 by 4) of a few shapes, so every size
// is sharp at its own pixels and the files come out the same on every run. The PNGs are committed; this is here to
// make them again, not run by the window.

const fs = require('node:fs');
const path = require('node:path');
const zlib = require('node:zlib');

const SIZES = [16, 32, 64, 128, 256, 512];

const hex = (h) => [Number.parseInt(h.slice(1, 3), 16), Number.parseInt(h.slice(3, 5), 16), Number.parseInt(h.slice(5, 7), 16)];
const COLORS = {
  top: hex('#2c3342'),
  bottom: hex('#14171e'),
  rim: hex('#3a4356'),
  js: hex('#e8920c'),
  native: hex('#4673f0'),
  tables: hex('#62ad35'),
  cut: hex('#14171e'),
  steel: hex('#eef2f7'),
  spine: hex('#a9b4c4'),
  handle: hex('#c6cedb'),
  grip: hex('#8d98a9'),
};

/** Whether (x, y) — the canvas from 0 to 1, y down — is inside the rounded square (a superellipse, as the system's). */
function inBody(x, y) {
  const half = 0.4;
  const dx = Math.abs(x - 0.5) / half;
  const dy = Math.abs(y - 0.5) / half;
  return dx ** 5 + dy ** 5 <= 1;
}

/** Inside a rounded rectangle from (x0, y0) to (x1, y1) with radius r. */
function inRounded(x, y, x0, y0, x1, y1, r) {
  const cx = Math.max(x0 + r, Math.min(x, x1 - r));
  const cy = Math.max(y0 + r, Math.min(y, y1 - r));
  return x >= x0 && x <= x1 && y >= y0 && y <= y1 && (x - cx) ** 2 + (y - cy) ** 2 <= r * r;
}

// The blade's axis: from where the handle meets it, up and to the right.
const BASE = [0.44, 0.6];
const DIR = [Math.SQRT1_2, -Math.SQRT1_2];
const BLADE = 0.4; // its length along the axis
const HANDLE = 0.3;
const HALF = 0.036; // half the handle's (and the blade root's) width

/** The point in the blade's frame: s along the axis from BASE, t across it (negative on the spine's side). */
function local(x, y) {
  const dx = x - BASE[0];
  const dy = y - BASE[1];
  return [dx * DIR[0] + dy * DIR[1], dx * -DIR[1] + dy * DIR[0]];
}

/** The blade's belly at s: from the root's width, swelling a little, then curving back to the tip on the spine. */
function belly(s) {
  const k = s / BLADE;
  return -HALF + 2 * HALF * (1 - k ** 1.7) + 0.022 * Math.sin(Math.PI * Math.min(1, k * 1.15));
}

function inBlade(s, t, grow = 0) {
  if (s < -grow || s > BLADE + grow) return false;
  return t >= -HALF - grow && t <= belly(Math.max(0, Math.min(BLADE, s))) + grow;
}

function inHandle(s, t, grow = 0) {
  const r = HALF + grow;
  const sc = Math.max(-HANDLE, Math.min(s, 0));
  return (s - sc) ** 2 + t * t <= r * r && s <= 0.004 + grow;
}

/** The colour at one sample, or null outside the body (transparent). */
function sample(x, y) {
  if (!inBody(x, y)) return null;
  const [s, t] = local(x, y);
  if (inHandle(s, t)) {
    // Three grooves across the grip.
    const groove = s < -0.06 && s > -0.26 && Math.abs(((s + 0.06) / 0.05) % 1) < 0.22;
    return groove ? COLORS.grip : COLORS.handle;
  }
  if (inBlade(s, t)) return t < -HALF + 0.016 ? COLORS.spine : COLORS.steel;
  // The cut: a dark margin around the blade and handle where they cross the bars.
  const near = inBlade(s, t, 0.02) || inHandle(s, t, 0.02);
  const bars = [
    [0.26, 0.37, 0.74, COLORS.js],
    [0.26, 0.5, 0.64, COLORS.native],
    [0.26, 0.63, 0.52, COLORS.tables],
  ];
  for (const [x0, y0, x1, color] of bars) {
    if (inRounded(x, y, x0, y0, x1, y0 + 0.085, 0.03)) return near ? COLORS.cut : color;
  }
  // The background, lighter at the top, with a faint rim inside the edge.
  const dx = Math.abs(x - 0.5) / 0.4;
  const dy = Math.abs(y - 0.5) / 0.4;
  const edge = dx ** 5 + dy ** 5;
  const k = (y - 0.1) / 0.8;
  const base = COLORS.top.map((c, i) => c + (COLORS.bottom[i] - c) * k);
  return edge > 0.9 ? base.map((c, i) => c + (COLORS.rim[i] - c) * 0.5) : base;
}

/** The image at size n: RGBA, straight alpha, rows top first. */
function draw(n) {
  const out = Buffer.alloc(n * n * 4);
  const grid = 4;
  for (let py = 0; py < n; py++) {
    for (let px = 0; px < n; px++) {
      let r = 0;
      let g = 0;
      let b = 0;
      let a = 0;
      for (let sy = 0; sy < grid; sy++) {
        for (let sx = 0; sx < grid; sx++) {
          const c = sample((px + (sx + 0.5) / grid) / n, (py + (sy + 0.5) / grid) / n);
          if (!c) continue;
          r += c[0];
          g += c[1];
          b += c[2];
          a++;
        }
      }
      const o = (py * n + px) * 4;
      if (a) {
        out[o] = Math.round(r / a);
        out[o + 1] = Math.round(g / a);
        out[o + 2] = Math.round(b / a);
        out[o + 3] = Math.round((255 * a) / (grid * grid));
      }
    }
  }
  return out;
}

const CRC = (() => {
  const table = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    table[n] = c >>> 0;
  }
  return (buf) => {
    let c = 0xffffffff;
    for (const byte of buf) c = table[(c ^ byte) & 0xff] ^ (c >>> 8);
    return (c ^ 0xffffffff) >>> 0;
  };
})();

function chunk(type, data) {
  const head = Buffer.alloc(8);
  head.writeUInt32BE(data.length, 0);
  head.write(type, 4, 'ascii');
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(CRC(Buffer.concat([head.subarray(4), data])), 0);
  return Buffer.concat([head, data, crc]);
}

/** A PNG of an n by n RGBA image (8 bits a channel, no filter: the pictures are small). */
function png(n, rgba) {
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(n, 0);
  ihdr.writeUInt32BE(n, 4);
  ihdr[8] = 8; // bits a channel
  ihdr[9] = 6; // RGBA
  const raw = Buffer.alloc(n * (n * 4 + 1));
  for (let y = 0; y < n; y++) rgba.copy(raw, y * (n * 4 + 1) + 1, y * n * 4, (y + 1) * n * 4);
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', ihdr),
    chunk('IDAT', zlib.deflateSync(raw, { level: 9 })),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

/** The icon's files, smallest first, as icons/scalpel-<size>.png beside this script. */
const ICONS = SIZES.map((size) => path.join(__dirname, 'icons', `scalpel-${size}.png`));

if (require.main === module) {
  fs.mkdirSync(path.join(__dirname, 'icons'), { recursive: true });
  SIZES.forEach((size, i) => {
    const file = png(size, draw(size));
    fs.writeFileSync(ICONS[i], file);
    process.stdout.write(`${path.relative(process.cwd(), ICONS[i])}: ${size}x${size}, ${file.length} bytes\n`);
  });
}

module.exports = { SIZES, ICONS, draw, png };
