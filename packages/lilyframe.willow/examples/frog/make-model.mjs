// node make-model.mjs: writes frog.glb, a frog on the leaf of a water lily, from the few round forms below. Nothing of
// it comes from a file of somebody else.
import fs from 'node:fs';
import zlib from 'node:zlib';

const add = (a, b) => a.map((x, i) => x + b[i]), sub = (a, b) => a.map((x, i) => x - b[i]), by = (a, k) => a.map(x => x * k);
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2], long = a => Math.sqrt(dot(a, a)), unit = a => by(a, 1 / (long(a) || 1));
const between = (a, b, t) => a.map((x, i) => x + (b[i] - x) * t), clamp = (x, a, b) => Math.min(Math.max(x, a), b);

// ---- the frog: how far a place is from its skin ----

/** An egg at `c` with radii `r`, turned by `pitch` around x, then `yaw` around y. */
const egg = (p, c, r, pitch = 0, yaw = 0) => {
  let [x, y, z] = sub(p, c);
  [x, z] = [x * Math.cos(yaw) - z * Math.sin(yaw), x * Math.sin(yaw) + z * Math.cos(yaw)];
  [y, z] = [y * Math.cos(pitch) + z * Math.sin(pitch), -y * Math.sin(pitch) + z * Math.cos(pitch)];
  const k = long([x / r[0], y / r[1], z / r[2]]);
  return k * (k - 1) / (long([x / r[0] ** 2, y / r[1] ** 2, z / r[2] ** 2]) || 1);
};
/** A stick from `a`, `ra` thick, to `b`, `rb` thick. */
const stick = (p, a, b, ra, rb) => {
  const along = sub(b, a), t = clamp(dot(sub(p, a), along) / dot(along, along), 0, 1);
  return long(sub(p, add(a, by(along, t)))) - (ra + (rb - ra) * t);
};
const melt = (a, b, k) => {
  const h = clamp(0.5 + (b - a) / (2 * k), 0, 1);
  return b + (a - b) * h - k * h * (1 - h);
};
const frog = place => {
  // Both halves are the same.
  const p = [Math.abs(place[0]), place[1], place[2]];
  let d = egg(p, [0, 0.31, -0.08], [0.31, 0.23, 0.42], 0.42);
  d = melt(d, egg(p, [0, 0.5, 0.27], [0.28, 0.165, 0.25], 0.1), 0.09);
  d = melt(d, egg(p, [0.165, 0.625, 0.28], [0.1, 0.1, 0.105]), 0.05);
  d = melt(d, egg(p, [0.33, 0.19, -0.2], [0.13, 0.16, 0.29], 0.15, -0.25), 0.05);
  d = melt(d, stick(p, [0.38, 0.11, -0.42], [0.43, 0.06, 0.02], 0.065, 0.045), 0.05);
  for (const toe of [[0.6, 0.035, 0.12], [0.5, 0.035, 0.22], [0.38, 0.035, 0.2]]) d = melt(d, stick(p, [0.43, 0.05, 0.02], toe, 0.032, 0.03), 0.03);
  d = melt(d, stick(p, [0.2, 0.36, 0.2], [0.31, 0.18, 0.27], 0.085, 0.055), 0.06);
  d = melt(d, stick(p, [0.31, 0.18, 0.27], [0.26, 0.05, 0.42], 0.055, 0.04), 0.03);
  for (const toe of [[0.36, 0.035, 0.52], [0.26, 0.035, 0.56], [0.16, 0.035, 0.51]]) d = melt(d, stick(p, [0.26, 0.05, 0.42], toe, 0.03, 0.028), 0.03);
  return d;
};

/** The surface where `field` is 0, by cutting each cell in six tetrahedra; the points of neighbours are shared. */
const surface = (field, low, high, cell) => {
  const n = low.map((x, i) => Math.ceil((high[i] - x) / cell) + 1), at = (i, j, k) => (k * n[1] + j) * n[0] + i;
  const place = g => [low[0] + g % n[0] * cell, low[1] + Math.floor(g / n[0]) % n[1] * cell, low[2] + Math.floor(g / n[0] / n[1]) * cell];
  const value = new Float64Array(n[0] * n[1] * n[2]);
  for (let g = 0; g < value.length; g++) value[g] = field(place(g));
  const points = [], order = [], known = new Map();
  const cut = (a, b) => {
    const key = Math.min(a, b) * value.length + Math.max(a, b);
    if (!known.has(key)) {
      known.set(key, points.length);
      points.push(between(place(a), place(b), value[a] / (value[a] - value[b])));
    }
    return known.get(key);
  };
  const triangle = (a, b, c, outside) => {
    const [p, q, r] = [points[a], points[b], points[c]], u = sub(q, p), v = sub(r, p);
    const across = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    if (long(across) > 1e-9) order.push(...(dot(across, outside) > 0 ? [a, b, c] : [a, c, b]));
  };
  for (let k = 0; k + 1 < n[2]; k++) for (let j = 0; j + 1 < n[1]; j++) for (let i = 0; i + 1 < n[0]; i++) {
    const c = [at(i, j, k), at(i + 1, j, k), at(i + 1, j + 1, k), at(i, j + 1, k), at(i, j, k + 1), at(i + 1, j, k + 1), at(i + 1, j + 1, k + 1), at(i, j + 1, k + 1)];
    for (const four of [[0, 5, 1, 6], [0, 1, 2, 6], [0, 2, 3, 6], [0, 3, 7, 6], [0, 7, 4, 6], [0, 4, 5, 6]]) {
      const inside = four.map(x => c[x]).filter(g => value[g] < 0), out = four.map(x => c[x]).filter(g => value[g] >= 0);
      if (!inside.length || !out.length) continue;
      const middle = all => by(all.map(place).reduce(add), 1 / all.length), way = sub(middle(out), middle(inside));
      if (inside.length === 1) triangle(...out.map(g => cut(inside[0], g)), way);
      else if (out.length === 1) triangle(...inside.map(g => cut(g, out[0])), way);
      else {
        const [a, b, d, e] = [cut(inside[0], out[0]), cut(inside[0], out[1]), cut(inside[1], out[1]), cut(inside[1], out[0])];
        triangle(a, b, d, way);
        triangle(a, d, e, way);
      }
    }
  }
  const e = 0.002, normals = points.map(p => unit([0, 1, 2].map(i => {
    const to = [0, 0, 0];
    to[i] = e;
    return field(add(p, to)) - field(sub(p, to));
  })));
  return { points, normals, order };
};

const ball = (center, radius, rings) => {
  const points = [], normals = [], order = [];
  for (let j = 0; j <= rings; j++) for (let i = 0; i <= rings * 2; i++) {
    const down = j / rings * Math.PI, around = i / rings * Math.PI;
    const way = [Math.sin(down) * Math.cos(around), Math.cos(down), -Math.sin(down) * Math.sin(around)];
    normals.push(way);
    points.push(add(center, by(way, radius)));
  }
  for (let j = 0; j < rings; j++) for (let i = 0; i < rings * 2; i++) {
    const a = j * (rings * 2 + 1) + i, b = a + rings * 2 + 1;
    if (j > 0) order.push(a, b, a + 1);
    if (j + 1 < rings) order.push(a + 1, b, b + 1);
  }
  return { points, normals, order };
};
const joined = (...all) => all.reduce((a, b) => ({
  points: [...a.points, ...b.points], normals: [...a.normals, ...b.normals], order: [...a.order, ...b.order.map(i => i + a.points.length)],
}));

// ---- the leaf: a disc with a cut, its edge raised, a crease along each vein ----

const leaf = () => {
  const rings = 14, around = 96, gap = 0.16, points = [], order = [];
  const height = (r, a) => 0.012 + 0.05 * r ** 6 - 0.012 * r * Math.max(0, 1 - Math.abs((a * 11 / Math.PI) % 2 - 1) * 5) + 0.01 * r * Math.sin(a * 3);
  const spot = (j, i) => {
    const a = gap + i / around * (Math.PI * 2 - gap * 2), r = j / rings;
    return [Math.sin(a) * r * 1.15, height(r, a), Math.cos(a) * r * 1.15];
  };
  for (let j = 0; j <= rings; j++) for (let i = 0; i <= around; i++) points.push(spot(j, i));
  const normals = points.map(() => [0, 0, 0]);
  for (let j = 0; j < rings; j++) for (let i = 0; i < around; i++) {
    const a = j * (around + 1) + i, b = a + around + 1;
    for (const [p, q, r] of [[a, b, b + 1], [a, b + 1, a + 1]]) {
      const u = sub(points[q], points[p]), v = sub(points[r], points[p]);
      const way = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
      if (long(way) < 1e-12) continue;
      order.push(p, q, r);
      for (const each of [p, q, r]) normals[each] = add(normals[each], way);
    }
  }
  return { points, normals: normals.map(n => (long(n) ? unit(n) : [0, 1, 0])), order };
};

// ---- the skin: green above, pale at the throat, darker spots, a mouth. u goes from the front (0) to the back (1). ----

const picture = (width, height) => {
  const rows = [];
  const mix = (a, b, t) => a.map((x, i) => x + (b[i] - x) * clamp(t, 0, 1));
  const spots = Array.from({ length: 26 }, (_, i) => [(i * 0.618034) % 1 * 0.75 + 0.25, 0.08 + (i * 0.381966 * 1.7) % 0.55, 0.018 + (i * 7 % 5) * 0.006]);
  for (let y = 0; y < height; y++) {
    const row = [0];
    for (let x = 0; x < width; x++) {
      const u = (x + 0.5) / width, v = (y + 0.5) / height;
      let color = mix([98, 158, 52], [66, 124, 44], u);
      for (const [a, b, r] of spots) color = mix(color, [44, 88, 38], (1.4 - Math.hypot(u - a, (v - b) * 0.5) / r) * 2);
      const throat = clamp((0.36 - u) * 9, 0, 1) * clamp((v - 0.475) * 14, 0, 1);
      color = mix(color, [226, 224, 164], throat);
      const mouth = 0.44 + u * u * 0.5;
      if (u < 0.3) color = mix(color, [52, 70, 30], 1.6 - Math.abs(v - mouth) * 130);
      row.push(...color.map(Math.round));
    }
    rows.push(Buffer.from(row));
  }
  const part = (name, data) => {
    const body = Buffer.concat([Buffer.from(name), data]), out = Buffer.alloc(body.length + 8);
    out.writeUInt32BE(data.length, 0);
    body.copy(out, 4);
    out.writeUInt32BE(zlib.crc32(body), body.length + 4);
    return out;
  };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(width, 0);
  head.writeUInt32BE(height, 4);
  head.set([8, 2, 0, 0, 0], 8);
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), part('IHDR', head), part('IDAT', zlib.deflateSync(Buffer.concat(rows), { level: 9 })), part('IEND', Buffer.alloc(0))]);
};

// ---- the file ----

const views = [], accessors = [], parts = [];
let size = 0;
const view = data => {
  views.push({ buffer: 0, byteOffset: size, byteLength: data.length });
  const padded = Buffer.concat([data, Buffer.alloc((4 - data.length % 4) % 4)]);
  parts.push(padded);
  size += padded.length;
  return views.length - 1;
};
const numbers = (rows, type) => {
  const data = Buffer.from(new Float32Array(rows.flat()).buffer), entry = { bufferView: view(data), componentType: 5126, count: rows.length, type };
  if (type === 'VEC3') for (const [name, of] of [['min', Math.min], ['max', Math.max]]) entry[name] = [0, 1, 2].map(i => Math.fround(rows.reduce((a, r) => of(a, r[i]), rows[0][i])));
  accessors.push(entry);
  return accessors.length - 1;
};
const mesh = (name, form, material, uv) => {
  const attributes = { POSITION: numbers(form.points, 'VEC3'), NORMAL: numbers(form.normals, 'VEC3') };
  if (uv) attributes.TEXCOORD_0 = numbers(form.points.map(uv), 'VEC2');
  accessors.push({ bufferView: view(Buffer.from(new Uint16Array(form.order).buffer)), componentType: 5123, count: form.order.length, type: 'SCALAR' });
  return { name, primitives: [{ attributes, indices: accessors.length - 1, material }] };
};
const skin = surface(frog, [-0.72, -0.06, -0.62], [0.72, 0.82, 0.66], 0.046);
const eyes = side => ball([side * 0.185, 0.645, 0.315], 0.082, 12);
const pupils = side => ball([side * 0.203, 0.652, 0.348], 0.06, 10);
const paint = (color, roughness, metallic = 0) => ({ baseColorFactor: [...color, 1], roughnessFactor: roughness, metallicFactor: metallic });
const meshes = [
  mesh('skin', skin, 0, p => [Math.abs(Math.atan2(p[0], p[2] + 0.1)) / Math.PI, clamp(1 - p[1] / 0.8, 0, 1)]),
  mesh('eyes', joined(eyes(1), eyes(-1)), 1), mesh('pupils', joined(pupils(1), pupils(-1)), 2), mesh('leaf', leaf(), 3),
];
const image = view(picture(256, 128));
const json = {
  asset: { version: '2.0', generator: 'make-model.mjs' }, scene: 0, scenes: [{ nodes: [0, 4] }],
  nodes: [{ name: 'frog', translation: [0, 0.01, -0.05], children: [1, 2, 3] }, { mesh: 0 }, { mesh: 1 }, { mesh: 2 }, { name: 'leaf', mesh: 3 }],
  meshes, accessors, bufferViews: views, buffers: [{ byteLength: size }], images: [{ bufferView: image, mimeType: 'image/png' }], textures: [{ source: 0 }],
  materials: [
    { name: 'skin', pbrMetallicRoughness: { ...paint([1, 1, 1], 0.38), baseColorTexture: { index: 0 } } },
    { name: 'gold', pbrMetallicRoughness: paint([0.75, 0.45, 0.06], 0.18, 0.3) },
    { name: 'black', pbrMetallicRoughness: paint([0.005, 0.005, 0.005], 0.08) },
    { name: 'leaf', pbrMetallicRoughness: paint([0.07, 0.24, 0.05], 0.55), doubleSided: true },
  ],
};
const text = Buffer.from(JSON.stringify(json)), padded = Buffer.concat([text, Buffer.alloc((4 - text.length % 4) % 4, 32)]);
const word = (...values) => Buffer.from(new Uint32Array(values).buffer);
const file = Buffer.concat([word(0x46546c67, 2, 28 + padded.length + size, padded.length, 0x4e4f534a), padded, word(size, 0x004e4942), ...parts]);
fs.writeFileSync(new URL('frog.glb', import.meta.url), file);
console.log(`frog.glb: ${file.length} bytes, ${accessors.filter(a => a.type === 'SCALAR').reduce((n, a) => n + a.count / 3, 0)} triangles`);
