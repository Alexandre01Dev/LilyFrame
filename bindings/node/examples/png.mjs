// A picture of a page as the bytes of a PNG file: all a runtime without a window can do with one.
import { crc32, deflateSync } from 'node:zlib';

export function png({ width, height, stride, pixels }) {
  // (Each row begins with the number of its filter: 0, none.)
  const rows = Buffer.alloc((width * 4 + 1) * height);
  for (let y = 0; y < height; y++) {
    const row = pixels.subarray(y * stride, y * stride + width * 4);
    // (A page's colours are multiplied by their opacity, and a PNG file's are not.)
    rows.set(row.map((byte, i) => (i % 4 === 3 ? byte : Math.min(255, Math.round((byte * 255) / (row[i | 3] || 255))))), y * (width * 4 + 1) + 1);
  }
  const header = Buffer.from([0, 0, 0, 0, 0, 0, 0, 0, 8, 6, 0, 0, 0]);
  header.writeUInt32BE(width);
  header.writeUInt32BE(height, 4);
  const signature = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  return Buffer.concat([signature, chunk('IHDR', header), chunk('IDAT', deflateSync(rows)), chunk('IEND', Buffer.alloc(0))]);
}

function chunk(type, data) {
  const bytes = Buffer.alloc(data.length + 12);
  bytes.writeUInt32BE(data.length);
  bytes.write(type, 4, 'latin1');
  bytes.set(data, 8);
  bytes.writeUInt32BE(crc32(bytes.subarray(4, -4)), data.length + 8);
  return bytes;
}
