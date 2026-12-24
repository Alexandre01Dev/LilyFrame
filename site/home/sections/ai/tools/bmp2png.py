# bmp2png.py <in.bmp> <out.png> [x y w h] [half]: a BMP into a PNG, cut, and divided by two when asked. No library.
import struct, sys, zlib
src, dst, *rest = sys.argv[1:]; half = 'half' in rest; rest = [int(v) for v in rest if v != 'half']
d = open(src, 'rb').read(); off = struct.unpack('<I', d[10:14])[0]; w, h = struct.unpack('<ii', d[18:26]); n = struct.unpack('<H', d[28:30])[0] // 8
stride = (w * n + 3) // 4 * 4; top = h < 0; h = abs(h); x0, y0, cw, ch = rest or (0, 0, w, h); rows = []
for y in range(y0, y0 + ch):
    r = d[off + (y if top else h - 1 - y) * stride:][:w * n]; px = bytearray(w * 3); px[0::3] = r[2::n]; px[1::3] = r[1::n]; px[2::3] = r[0::n]; rows.append(bytes(px[x0 * 3:(x0 + cw) * 3]))
if half:
    out = []
    for y in range(0, ch - 1, 2):
        a, b = rows[y], rows[y + 1]; line = bytearray(cw // 2 * 3)
        for x in range(cw // 2):
            for c in range(3): line[x * 3 + c] = (a[x * 6 + c] + a[x * 6 + 3 + c] + b[x * 6 + c] + b[x * 6 + 3 + c] + 2) // 4
        out.append(bytes(line))
    rows = out; cw //= 2; ch = len(rows)
part = lambda t, b: struct.pack('>I', len(b)) + t + b + struct.pack('>I', zlib.crc32(t + b) & 0xffffffff)
open(dst, 'wb').write(b'\x89PNG\r\n\x1a\n' + part(b'IHDR', struct.pack('>IIBBBBB', cw, ch, 8, 2, 0, 0, 0)) + part(b'IDAT', zlib.compress(b''.join(b'\0' + r for r in rows), 9)) + part(b'IEND', b'')); print(dst, cw, ch)
