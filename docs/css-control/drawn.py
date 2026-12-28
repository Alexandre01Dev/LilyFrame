"""What drawn.html draws, in ours and in Edge (edge-drawn.png; edge-drawn-1.png for drawn.html#1): the cells that are not alike.

    python drawn.py <folder of photo-<y>.png> <names json> <result json> [Edge's picture]

A cell is alike when no more than MOST of its pixels are farther than FAR from Edge's, in the channel that differs most:
the edges of a curve are not smoothed alike, a line or a color that is not there is hundreds of pixels."""
import glob, json, os, re, struct, sys, zlib
HERE = os.path.dirname(os.path.abspath(__file__)); FAR, MOST, WIDE, TALL, ROW = 64, 40, 160, 120, 6
def read(path):
    data = open(path, 'rb').read(); at = 8; packed = b''
    while at < len(data):
        size, kind = struct.unpack('>I4s', data[at:at + 8]); body = data[at + 8:at + 8 + size]; at += 12 + size
        if kind == b'IHDR': width, height, bits, color = struct.unpack('>IIBB', body[:10])
        elif kind == b'IDAT': packed += body
    raw = zlib.decompress(packed); step = {2: 3, 6: 4}[color]; line = width * step; before = bytearray(line); rows = []
    for y in range(height):
        how, now = raw[y * (line + 1)], bytearray(raw[y * (line + 1) + 1:(y + 1) * (line + 1)])
        if how == 1:
            for i in range(step, line): now[i] = now[i] + now[i - step] & 255
        elif how == 2:
            for i in range(line): now[i] = now[i] + before[i] & 255
        elif how == 3:
            for i in range(line): now[i] = now[i] + ((now[i - step] if i >= step else 0) + before[i] >> 1) & 255
        elif how == 4:
            for i in range(line):
                a, b, c = (now[i - step] if i >= step else 0), before[i], (before[i - step] if i >= step else 0)
                p = a + b - c; d = abs(p - a), abs(p - b), abs(p - c); now[i] = now[i] + (a if d[0] <= d[1] and d[0] <= d[2] else b if d[1] <= d[2] else c) & 255
        rows.append((now, step)); before = now
    return width, height, rows
def compare(folder, names, picture='edge-drawn.png'):
    _, tall, edge = read(os.path.join(HERE, picture)); shots = {}
    for path in glob.glob(os.path.join(folder, 'photo-*.png')): shots[int(re.search(r'photo-(\d+)', path)[1])] = read(path)
    # (What the window has over the page is as high in each: where the first row is most like Edge's.)
    def over(shot):
        _, high, rows = shot
        def far(by): return sum(abs(edge[y][0][x * edge[y][1]] - rows[y + by][0][x * rows[y + by][1]]) for y in range(8, TALL, 4) for x in range(0, WIDE * ROW, 5))
        return min(range(0, min(200, high - TALL)), key=far)
    top = over(shots[min(shots)]); shots = {at: (w, h - top, rows[top:]) for at, (w, h, rows) in shots.items()}
    wrong = []; good = 0
    for n, name in enumerate(names):
        x, y = n % ROW * WIDE, n // ROW * TALL
        shot = next(((at, s) for at, s in sorted(shots.items()) if at <= y and y + TALL <= at + s[1] and x + WIDE <= s[0]), None)
        if not shot or y + TALL > tall: wrong.append([*name.split('|', 1), 'not photographed', '']); continue
        far = 0
        for dy in range(TALL):
            (a, i), (b, j) = edge[y + dy], shot[1][2][y + dy - shot[0]]
            for dx in range(x, x + WIDE):
                if max(abs(a[dx * i + k] - b[dx * j + k]) for k in range(3)) > FAR: far += 1
        if far > MOST: wrong.append([*name.split('|', 1), f'{far} pixels otherwise', ''])
        else: good += 1
    return {'bilan': {'bon': good, 'trou': len(wrong)}, 'faux': wrong}
if __name__ == '__main__':
    r = compare(sys.argv[1], json.load(open(sys.argv[2], encoding='utf-8')), *sys.argv[4:5]); json.dump(r, open(sys.argv[3], 'w', encoding='utf-8')); print('drawn:', r['bilan'])
