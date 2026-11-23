// Makes the PNG decoder's test pictures with Node's zlib: node tests/data/make-png.mjs (from the crate's folder).
import { writeFileSync } from 'node:fs';
import { deflateSync, deflateRawSync, crc32 } from 'node:zlib';

const here = new URL('.', import.meta.url);
const pixel = (x, y) => {
  const n = (Math.imul(x, 2654435761) + Math.imul(y, 40503)) >>> 13;
  return [(x * 7) & 255, (y * 11) & 255, n & 255, ((x + y) * 5) & 255];
};

function png(width, height, channels, level) {
  const stride = width * channels;
  const raw = Buffer.alloc((stride + 1) * height);
  const rows = [];
  for (let y = 0; y < height; y++) {
    const row = [];
    for (let x = 0; x < width; x++) row.push(...pixel(x, y).slice(0, channels));
    rows.push(row);
  }
  for (let y = 0; y < height; y++) {
    const filter = y % 5;
    const row = rows[y], up = y > 0 ? rows[y - 1] : null;
    raw[y * (stride + 1)] = filter;
    for (let i = 0; i < stride; i++) {
      const a = i >= channels ? row[i - channels] : 0, b = up ? up[i] : 0, c = up && i >= channels ? up[i - channels] : 0;
      let predictor = 0;
      if (filter === 1) predictor = a;
      else if (filter === 2) predictor = b;
      else if (filter === 3) predictor = (a + b) >> 1;
      else if (filter === 4) {
        const p = a + b - c, pa = Math.abs(p - a), pb = Math.abs(p - b), pc = Math.abs(p - c);
        predictor = pa <= pb && pa <= pc ? a : pb <= pc ? b : c;
      }
      raw[y * (stride + 1) + 1 + i] = (row[i] - predictor) & 255;
    }
  }
  const chunk = (type, body) => {
    const head = Buffer.alloc(8);
    head.writeUInt32BE(body.length, 0);
    head.write(type, 4, 'latin1');
    const crc = Buffer.alloc(4);
    crc.writeUInt32BE(crc32(Buffer.concat([head.subarray(4), body])) >>> 0, 0);
    return Buffer.concat([head, body, crc]);
  };
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8;
  ihdr[9] = channels === 4 ? 6 : 2;
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', ihdr),
    chunk('IDAT', deflateSync(raw, { level })),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

writeFileSync(new URL('rgba-9.png', here), png(37, 23, 4, 9));
writeFileSync(new URL('rgb-0.png', here), png(37, 23, 3, 0));
const abc = 'abc'.repeat(1000) + 'xyz';
writeFileSync(new URL('abc-9.deflate', here), deflateRawSync(abc, { level: 9 }));
writeFileSync(new URL('abc-1.deflate', here), deflateRawSync(abc, { level: 1, strategy: 4 }));
console.log('written');
