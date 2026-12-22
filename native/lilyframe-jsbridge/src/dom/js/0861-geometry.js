  // ---- Geometry Interfaces: DOMMatrix, DOMQuad (DOMRect and DOMPoint: 02-element.js). ----
  // A matrix: { m: its 16 numbers by columns (m11 m12 m13 m14 m21 ...), flat: is2D }. Points are columns: a * b applies
  // b first.
  const matrices = new WeakMap();
  const matrixOf = (w) => {
    const s = matrices.get(w);
    if (!s) throw new TypeError('Illegal invocation');
    return s;
  };
  const IDENTITY16 = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
  const flat16 = (a, b, c, d, e, f) => [a, b, 0, 0, c, d, 0, 0, 0, 0, 1, 0, e, f, 0, 1];
  function product16(a, b) {
    const out = new Array(16);
    for (let c = 0; c < 16; c += 4) {
      for (let r = 0; r < 4; r++) out[c + r] = a[r] * b[c] + a[r + 4] * b[c + 1] + a[r + 8] * b[c + 2] + a[r + 12] * b[c + 3];
    }
    return out;
  }
  // Without a third dimension: the six numbers alone, so that no infinity times zero spoils the others.
  function matrixProduct(a, b) {
    if (!(a.flat && b.flat)) return { m: product16(a.m, b.m), flat: false };
    const m = a.m, n = b.m;
    return { flat: true, m: flat16(m[0] * n[0] + m[4] * n[1], m[1] * n[0] + m[5] * n[1], m[0] * n[4] + m[4] * n[5], m[1] * n[4] + m[5] * n[5],
      m[0] * n[12] + m[4] * n[13] + m[12], m[1] * n[12] + m[5] * n[13] + m[13]) };
  }
  // Sine and cosine of an angle in degrees, exact at the quarter turns (as Chromium's gfx::SinCosDegrees).
  function sinCosDegrees(deg) {
    const q = deg / 90;
    if (Number.isInteger(q)) return [[0, 1], [1, 0], [0, -1], [-1, 0]][((q % 4) + 4) % 4];
    const r = deg * Math.PI / 180;
    return [Math.sin(r), Math.cos(r)];
  }
  const translation16 = (x, y, z) => ({ m: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, x, y, z, 1], flat: z === 0 });
  const scaling16 = (x, y, z) => ({ m: [x, 0, 0, 0, 0, y, 0, 0, 0, 0, z, 0, 0, 0, 0, 1], flat: z === 1 });
  function turning16(x, y, z, deg) {
    const length = Math.hypot(x, y, z);
    if (length === 0) return { m: IDENTITY16.slice(), flat: true };
    x /= length; y /= length; z /= length;
    const [s, c] = sinCosDegrees(deg), t = 1 - c;
    if (x === 0 && y === 0) return { m: flat16(c, s * z, -s * z, c, 0, 0), flat: true };
    return { flat: false, m: [t * x * x + c, t * x * y + s * z, t * x * z - s * y, 0, t * x * y - s * z, t * y * y + c, t * y * z + s * x, 0,
      t * x * z + s * y, t * y * z - s * x, t * z * z + c, 0, 0, 0, 0, 1] };
  }
  const skewing16 = (x, y) => ({ m: flat16(1, Math.tan(y * Math.PI / 180), Math.tan(x * Math.PI / 180), 1, 0, 0), flat: true });
  function inverse16(s) {
    const m = s.m;
    if (s.flat) {
      const det = m[0] * m[5] - m[1] * m[4];
      if (det === 0 || !Number.isFinite(det)) return null;
      return flat16(m[5] / det, -m[1] / det, -m[4] / det, m[0] / det, (m[4] * m[13] - m[5] * m[12]) / det, (m[1] * m[12] - m[0] * m[13]) / det);
    }
    const [a, b, c, d, e, f, g, h, i, j, k, l, n, o, p, q] = m;
    const b0 = a * f - b * e, b1 = a * g - c * e, b2 = a * h - d * e, b3 = b * g - c * f, b4 = b * h - d * f, b5 = c * h - d * g;
    const b6 = i * o - j * n, b7 = i * p - k * n, b8 = i * q - l * n, b9 = j * p - k * o, ba = j * q - l * o, bb = k * q - l * p;
    const det = b0 * bb - b1 * ba + b2 * b9 + b3 * b8 - b4 * b7 + b5 * b6;
    if (det === 0 || !Number.isFinite(det)) return null;
    return [f * bb - g * ba + h * b9, c * ba - b * bb - d * b9, o * b5 - p * b4 + q * b3, k * b4 - j * b5 - l * b3,
      g * b8 - e * bb - h * b7, a * bb - c * b8 + d * b7, p * b2 - n * b5 - q * b1, i * b5 - k * b2 + l * b1,
      e * ba - f * b8 + h * b6, b * b8 - a * ba - d * b6, n * b4 - o * b2 + q * b0, j * b2 - i * b4 - l * b0,
      f * b7 - e * b9 - g * b6, a * b9 - b * b7 + c * b6, o * b1 - n * b3 - p * b0, i * b3 - j * b1 + k * b0].map((v) => v / det);
  }

  // A CSS transform list as a matrix; null when it is not one, 'relative' when it has a length that depends on a box or
  // a font (a matrix has none).
  const LENGTH_UNITS = { px: 1, in: 96, cm: 96 / 2.54, mm: 96 / 25.4, q: 96 / 101.6, pt: 96 / 72, pc: 16 };
  const RELATIVE_UNITS = /^(%|r?(em|ex|ch|ic|cap|lh)|[sld]?v(w|h|i|b|min|max)|cq(w|h|i|b|min|max))$/;
  const ANGLE_UNITS = { deg: 1, grad: 0.9, rad: 180 / Math.PI, turn: 360 };
  function transformListOf(text) {
    const css = text.replace(/\/\*[^]*?\*\//g, ' ').trim();
    if (css === '' || css.toLowerCase() === 'none') return { m: IDENTITY16.slice(), flat: true };
    let out = { m: IDENTITY16.slice(), flat: true }, rest = css;
    while (rest) {
      const f = /^([a-z][a-z0-9]*)\(([^()]*)\)\s*/i.exec(rest);
      if (!f) return null;
      rest = rest.slice(f[0].length);
      const args = [];
      for (const a of f[2].split(',')) {
        const v = /^\s*([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)([a-z%]*)\s*$/i.exec(a);
        if (!v) return null;
        args.push([+v[1], v[2].toLowerCase()]);
      }
      const one = transformFunction(f[1].toLowerCase(), args);
      if (!one) return args.some(([, u]) => RELATIVE_UNITS.test(u)) && /^(translate|perspective)/i.test(f[1]) ? 'relative' : null;
      out = matrixProduct(out, one);
    }
    return out;
  }
  function transformFunction(name, args) {
    const n = args.length;
    const plain = args.every(([, u]) => u === '');
    const px = ([v, u]) => (u === '' ? (v === 0 ? 0 : NaN) : v * (LENGTH_UNITS[u] ?? NaN));
    const turn = ([v, u]) => (u === '' ? (v === 0 ? 0 : NaN) : v * (ANGLE_UNITS[u] ?? NaN));
    const ratio = ([v, u]) => (u === '' ? v : u === '%' ? v / 100 : NaN);
    const made = (values, make) => (values.some((v) => v !== v) ? null : make(...values));
    const v = args.map(([x]) => x);
    switch (name) {
      case 'matrix': return n === 6 && plain ? { m: flat16(...v), flat: true } : null;
      case 'matrix3d': return n === 16 && plain ? { m: v, flat: false } : null;
      case 'translate': return n === 1 || n === 2 ? made(args.map(px), (x, y = 0) => translation16(x, y, 0)) : null;
      case 'translatex': return n === 1 ? made(args.map(px), (x) => translation16(x, 0, 0)) : null;
      case 'translatey': return n === 1 ? made(args.map(px), (y) => translation16(0, y, 0)) : null;
      case 'translatez': return n === 1 ? made(args.map(px), (z) => ({ m: translation16(0, 0, z).m, flat: false })) : null;
      case 'translate3d': return n === 3 ? made(args.map(px), (x, y, z) => ({ m: translation16(x, y, z).m, flat: false })) : null;
      case 'scale': return n === 1 || n === 2 ? made(args.map(ratio), (x, y = x) => scaling16(x, y, 1)) : null;
      case 'scalex': return n === 1 ? made(args.map(ratio), (x) => scaling16(x, 1, 1)) : null;
      case 'scaley': return n === 1 ? made(args.map(ratio), (y) => scaling16(1, y, 1)) : null;
      case 'scalez': return n === 1 ? made(args.map(ratio), (z) => ({ m: scaling16(1, 1, z).m, flat: false })) : null;
      case 'scale3d': return n === 3 ? made(args.map(ratio), (x, y, z) => ({ m: scaling16(x, y, z).m, flat: false })) : null;
      case 'rotate': return n === 1 ? made(args.map(turn), (a) => turning16(0, 0, 1, a)) : null;
      case 'rotatex': return n === 1 ? made(args.map(turn), (a) => ({ m: turning16(1, 0, 0, a).m, flat: false })) : null;
      case 'rotatey': return n === 1 ? made(args.map(turn), (a) => ({ m: turning16(0, 1, 0, a).m, flat: false })) : null;
      case 'rotatez': return n === 1 ? made(args.map(turn), (a) => ({ m: turning16(0, 0, 1, a).m, flat: false })) : null;
      case 'rotate3d': return n === 4 && args.slice(0, 3).every(([, u]) => u === '')
        ? made([v[0], v[1], v[2], turn(args[3])], (x, y, z, a) => ({ m: turning16(x, y, z, a).m, flat: false })) : null;
      case 'skew': return n === 1 || n === 2 ? made(args.map(turn), (x, y = 0) => skewing16(x, y)) : null;
      case 'skewx': return n === 1 ? made(args.map(turn), (x) => skewing16(x, 0)) : null;
      case 'skewy': return n === 1 ? made(args.map(turn), (y) => skewing16(0, y)) : null;
      case 'perspective': return n === 1 ? made(args.map(px), (d) => (d < 0 ? null
        : { m: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, -1 / Math.max(d, 1), 0, 0, 0, 1], flat: false })) : null;
      default: return null;
    }
  }
  const matrixFromText = (text, what) => {
    const s = transformListOf(text);
    if (s === 'relative') throw fail('SyntaxError', `${what}: Values must be resolvable at parse time`);
    if (!s) throw fail('SyntaxError', `${what}: Failed to parse '${text}'.`);
    return s;
  };
  const matrixFromNumbers = (list, what) => {
    if (list.length === 6) return { m: flat16(...list), flat: true };
    if (list.length === 16) return { m: list, flat: false };
    throw new TypeError(`${what}: The sequence must contain 6 elements for a 2D matrix or 16 elements for a 3D matrix.`);
  };

  // A DOMMatrixInit ("validate and fixup": the 2D names and the others must agree).
  const FLAT_NAMES = [['a', 'm11', 0, 1], ['b', 'm12', 1, 0], ['c', 'm21', 4, 0], ['d', 'm22', 5, 1], ['e', 'm41', 12, 0], ['f', 'm42', 13, 0]];
  const DEEP_NAMES = [['m13', 2, 0], ['m14', 3, 0], ['m23', 6, 0], ['m24', 7, 0], ['m31', 8, 0], ['m32', 9, 0], ['m33', 10, 1], ['m34', 11, 0],
    ['m43', 14, 0], ['m44', 15, 1]];
  function matrixFromInit(o, what) {
    if (o === undefined || o === null) return { m: IDENTITY16.slice(), flat: true };
    if (typeof o !== 'object' && typeof o !== 'function') throw new TypeError(`${what}: parameter 1 is not of type 'DOMMatrixInit'.`);
    const own = matrices.get(o);
    if (own) return { m: own.m.slice(), flat: own.flat };
    const m = IDENTITY16.slice(), sameZero = (x, y) => x === y || (x !== x && y !== y);
    for (const [short, long, at, usual] of FLAT_NAMES) {
      const s = o[short] === undefined ? undefined : +o[short], l = o[long] === undefined ? undefined : +o[long];
      if (s !== undefined && l !== undefined && !sameZero(s, l)) throw new TypeError(`${what}: Property mismatch on matrix initialization.`);
      m[at] = l ?? s ?? usual;
    }
    let deep = false;
    for (const [name, at, usual] of DEEP_NAMES) {
      if (o[name] !== undefined) m[at] = +o[name];
      if (m[at] !== usual) deep = true;
    }
    if (o.is2D && deep) throw new TypeError(`${what}: The is2D member is set to true but the input matrix is a 3d matrix.`);
    return { m, flat: o.is2D === undefined ? !deep : !!o.is2D };
  }

  const madeMatrix = (s, cls = DOMMatrix) => {
    const w = new cls();
    matrices.set(w, s);
    return w;
  };
  const numberOr = (v, usual) => (v === undefined ? usual : +v);
  // Each operation, as the matrix put after (`this * other`): the methods that make a new matrix and the ones that
  // change theirs (*Self) share them.
  const MATRIX_STEPS = {
    translate: (x, y, z) => [translation16(numberOr(x, 0), numberOr(y, 0), numberOr(z, 0))],
    scale(x, y, z, ox, oy, oz) {
      x = numberOr(x, 1); y = numberOr(y, x); z = numberOr(z, 1); ox = numberOr(ox, 0); oy = numberOr(oy, 0); oz = numberOr(oz, 0);
      const s = scaling16(x, y, z);
      return ox || oy || oz ? [translation16(ox, oy, oz), s, translation16(-ox, -oy, -oz)] : [s];
    },
    scale3d(s, ox, oy, oz) { s = numberOr(s, 1); return MATRIX_STEPS.scale(s, s, s, ox, oy, oz); },
    rotate(x, y, z) {
      x = numberOr(x, 0);
      if (y === undefined && z === undefined) return [turning16(0, 0, 1, x)];
      y = numberOr(y, 0); z = numberOr(z, 0);
      const steps = [turning16(0, 0, 1, z)];
      if (y) steps.push(turning16(0, 1, 0, y));
      if (x) steps.push(turning16(1, 0, 0, x));
      return steps;
    },
    rotateFromVector(x, y) { x = numberOr(x, 0); y = numberOr(y, 0); return [turning16(0, 0, 1, x === 0 && y === 0 ? 0 : Math.atan2(y, x) * 180 / Math.PI)]; },
    rotateAxisAngle: (x, y, z, a) => [turning16(numberOr(x, 0), numberOr(y, 0), numberOr(z, 0), numberOr(a, 0))],
    skewX: (a) => [skewing16(numberOr(a, 0), 0)],
    skewY: (a) => [skewing16(0, numberOr(a, 0))],
  };
  const stepped = (s, steps) => steps.reduce(matrixProduct, s);
  const invertedMatrix = (s) => {
    const m = inverse16(s);
    return m ? { m, flat: s.flat } : { m: new Array(16).fill(NaN), flat: false };
  };

  class DOMMatrixReadOnly {
    constructor(init) {
      const what = `Failed to construct '${new.target === DOMMatrixReadOnly ? 'DOMMatrixReadOnly' : 'DOMMatrix'}'`;
      let s;
      if (init === undefined) s = { m: IDENTITY16.slice(), flat: true };
      else if (init !== null && typeof init === 'object' && typeof init[Symbol.iterator] === 'function') s = matrixFromNumbers(Array.from(init, Number), what);
      else s = matrixFromText(String(init), what);
      matrices.set(this, s);
    }
    static fromMatrix(other) { return madeMatrix(matrixFromInit(other, `Failed to execute 'fromMatrix' on '${this.name}'`), DOMMatrixReadOnly); }
    static fromFloat32Array(list) { return madeMatrix(matrixFromTyped(list, Float32Array, 'fromFloat32Array', 'DOMMatrixReadOnly'), DOMMatrixReadOnly); }
    static fromFloat64Array(list) { return madeMatrix(matrixFromTyped(list, Float64Array, 'fromFloat64Array', 'DOMMatrixReadOnly'), DOMMatrixReadOnly); }
    get is2D() { return matrixOf(this).flat; }
    get isIdentity() { return matrixOf(this).m.every((v, i) => v === IDENTITY16[i]); }
    // (SVGMatrix's and WebKitCSSMatrix's name for it.)
    scaleNonUniform(x, y) { return madeMatrix(stepped(matrixOf(this), MATRIX_STEPS.scale(x, numberOr(y, 1)))); }
    multiply(other) { return madeMatrix(matrixProduct(matrixOf(this), matrixFromInit(other, "Failed to execute 'multiply' on 'DOMMatrixReadOnly'"))); }
    flipX() { return madeMatrix(matrixProduct(matrixOf(this), scaling16(-1, 1, 1))); }
    flipY() { return madeMatrix(matrixProduct(matrixOf(this), scaling16(1, -1, 1))); }
    inverse() { return madeMatrix(invertedMatrix(matrixOf(this))); }
    transformPoint(point = {}) { return pointThrough(matrixOf(this).m, point); }
    toFloat32Array() { return new Float32Array(matrixOf(this).m); }
    toFloat64Array() { return new Float64Array(matrixOf(this).m); }
    toString() {
      const { m, flat } = matrixOf(this);
      if (!m.every(Number.isFinite)) throw fail('InvalidStateError', "Failed to execute 'toString' on 'DOMMatrixReadOnly': DOMMatrix cannot be serialized with NaN or Infinity values.");
      return flat ? `matrix(${[m[0], m[1], m[4], m[5], m[12], m[13]].join(', ')})` : `matrix3d(${m.join(', ')})`;
    }
    toJSON() {
      const out = {};
      for (const [short] of FLAT_NAMES) out[short] = this[short];
      for (let i = 0; i < 16; i++) out[`m${(i >> 2) + 1}${(i & 3) + 1}`] = matrixOf(this).m[i];
      out.is2D = this.is2D;
      out.isIdentity = this.isIdentity;
      return out;
    }
  }
  class DOMMatrix extends DOMMatrixReadOnly {
    static fromMatrix(other) { return madeMatrix(matrixFromInit(other, "Failed to execute 'fromMatrix' on 'DOMMatrix'")); }
    static fromFloat32Array(list) { return madeMatrix(matrixFromTyped(list, Float32Array, 'fromFloat32Array', 'DOMMatrix')); }
    static fromFloat64Array(list) { return madeMatrix(matrixFromTyped(list, Float64Array, 'fromFloat64Array', 'DOMMatrix')); }
    multiplySelf(other) { const s = matrixOf(this); matrices.set(this, matrixProduct(s, matrixFromInit(other, "Failed to execute 'multiplySelf' on 'DOMMatrix'"))); return this; }
    preMultiplySelf(other) { const s = matrixOf(this); matrices.set(this, matrixProduct(matrixFromInit(other, "Failed to execute 'preMultiplySelf' on 'DOMMatrix'"), s)); return this; }
    invertSelf() { matrices.set(this, invertedMatrix(matrixOf(this))); return this; }
    setMatrixValue(text) { matrixOf(this); matrices.set(this, matrixFromText(String(text), "Failed to execute 'setMatrixValue' on 'DOMMatrix'")); return this; }
  }
  function matrixFromTyped(list, kind, method, where) {
    const what = `Failed to execute '${method}' on '${where}'`;
    if (!(list instanceof kind)) throw new TypeError(`${what}: parameter 1 is not of type '${kind.name}'.`);
    return matrixFromNumbers(Array.from(list), what);
  }
  for (const name of Object.keys(MATRIX_STEPS)) {
    const step = MATRIX_STEPS[name];
    const own = { [name](...args) { return madeMatrix(stepped(matrixOf(this), step(...args))); } }[name];
    const self = { [name + 'Self'](...args) { matrices.set(this, stepped(matrixOf(this), step(...args))); return this; } }[name + 'Self'];
    Object.defineProperty(DOMMatrixReadOnly.prototype, name, { value: own, writable: true, enumerable: true, configurable: true });
    Object.defineProperty(DOMMatrix.prototype, name + 'Self', { value: self, writable: true, enumerable: true, configurable: true });
  }
  {
    const entry = (name, at) => {
      const get = { get() { return matrixOf(this).m[at]; } }.get;
      const usual = IDENTITY16[at], deep = DEEP_NAMES.some(([, i]) => i === at);
      const set = { set(v) { const s = matrixOf(this); v = +v; s.m[at] = v; if (deep && v !== usual) s.flat = false; } }.set;
      Object.defineProperty(DOMMatrixReadOnly.prototype, name, { get, enumerable: true, configurable: true });
      Object.defineProperty(DOMMatrix.prototype, name, { get, set, enumerable: true, configurable: true });
    };
    for (const [short, long, at] of FLAT_NAMES) { entry(short, at); entry(long, at); }
    for (const [name, at] of DEEP_NAMES) entry(name, at);
  }
  function pointThrough(m, p) {
    const x = numberOr(p?.x, 0), y = numberOr(p?.y, 0), z = numberOr(p?.z, 0), w = numberOr(p?.w, 1);
    // (A number that is zero in the point takes nothing of its column: no infinity or NaN of a dimension left out.)
    const row = (r) => (x ? m[r] * x : 0) + (y ? m[r + 4] * y : 0) + (z ? m[r + 8] * z : 0) + (w ? m[r + 12] * w : 0);
    return x !== x || y !== y || z !== z || w !== w || !m.every(Number.isFinite)
      ? new DOMPoint(...[0, 1, 2, 3].map((r) => m[r] * x + m[r + 4] * y + m[r + 8] * z + m[r + 12] * w)) : new DOMPoint(row(0), row(1), row(2), row(3));
  }
  Object.defineProperty(DOMPointReadOnly.prototype, 'matrixTransform', {
    value: { matrixTransform(matrix) { return pointThrough(matrixFromInit(matrix, "Failed to execute 'matrixTransform' on 'DOMPointReadOnly'").m, this); } }.matrixTransform,
    writable: true, enumerable: true, configurable: true,
  });

  const quads = new WeakMap(); // quad -> its four DOMPoints
  class DOMQuad {
    constructor(p1, p2, p3, p4) { quads.set(this, [p1, p2, p3, p4].map((p) => DOMPoint.fromPoint(p ?? {}))); }
    static fromRect(o) {
      const x = numberOr(o?.x, 0), y = numberOr(o?.y, 0), w = numberOr(o?.width, 0), h = numberOr(o?.height, 0);
      return new DOMQuad({ x, y }, { x: x + w, y }, { x: x + w, y: y + h }, { x, y: y + h });
    }
    static fromQuad(o) { return new DOMQuad(o?.p1, o?.p2, o?.p3, o?.p4); }
    get p1() { return quads.get(this)[0]; }
    get p2() { return quads.get(this)[1]; }
    get p3() { return quads.get(this)[2]; }
    get p4() { return quads.get(this)[3]; }
    getBounds() {
      const xs = quads.get(this).map((p) => p.x), ys = quads.get(this).map((p) => p.y);
      const left = Math.min(...xs), top = Math.min(...ys);
      return new DOMRect(left, top, Math.max(...xs) - left, Math.max(...ys) - top);
    }
    toJSON() { const { p1, p2, p3, p4 } = this; return { p1, p2, p3, p4 }; }
  }
