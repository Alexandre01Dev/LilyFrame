  // ---- SVG's numbers: paths, lengths, boxes, transforms. The engine draws an <svg> as one picture and lays out nothing
  // inside it: what a script asks of a shape is computed here, from its attributes. ----

  // SVG path data as a canvas path's commands (0864-canvas.js: 0 moveTo, 1 lineTo, 2 closePath, 3 ellipse, 4 quadratic,
  // 5 cubic). An error ends the path there: what was read before it is kept (SVG 2, "Error handling in path data").
  function pathDataCommands(data) {
    const s = String(data), out = [];
    const number = /[\s,]*([+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?)/y, flag = /[\s,]*([01])/y, letter = /[\s,]*([a-zA-Z])/y;
    let at = 0;
    const take = (rx) => { rx.lastIndex = at; const m = rx.exec(s); if (!m) return null; at = rx.lastIndex; return m[1]; };
    const COUNT = { m: 2, l: 2, h: 1, v: 1, c: 6, s: 4, q: 4, t: 2, a: 7, z: 0 };
    let x = 0, y = 0, sx = 0, sy = 0, cx = 0, cy = 0, last = '', first = true;
    for (;;) {
      const name = take(letter);
      if (name === null) break;
      const kind = name.toLowerCase(), own = name === kind, n = COUNT[kind];
      if (n === undefined || (first && kind !== 'm')) break;
      first = false;
      if (kind === 'z') { out.push(2); x = sx; y = sy; last = 'z'; continue; }
      for (let turn = 0; ; turn++) {
        const back = at, v = [];
        while (v.length < n) {
          const t = take(kind === 'a' && (v.length === 3 || v.length === 4) ? flag : number);
          if (t === null) break;
          v.push(+t);
        }
        if (v.length < n) {
          if (turn === 0 || v.length) return out;
          at = back;
          break;
        }
        const ox = own ? x : 0, oy = own ? y : 0;
        switch (kind) {
          case 'm':
            x = ox + v[0]; y = oy + v[1];
            if (turn === 0) { out.push(0, x, y); sx = x; sy = y; } else out.push(1, x, y);
            break;
          case 'l': x = ox + v[0]; y = oy + v[1]; out.push(1, x, y); break;
          case 'h': x = ox + v[0]; out.push(1, x, y); break;
          case 'v': y = oy + v[0]; out.push(1, x, y); break;
          case 'c':
            out.push(5, ox + v[0], oy + v[1], cx = ox + v[2], cy = oy + v[3], x = ox + v[4], y = oy + v[5]);
            break;
          case 's': {
            const smooth = last === 'c' || last === 's', ax = smooth ? 2 * x - cx : x, ay = smooth ? 2 * y - cy : y;
            out.push(5, ax, ay, cx = ox + v[0], cy = oy + v[1], x = ox + v[2], y = oy + v[3]);
            break;
          }
          case 'q': out.push(4, cx = ox + v[0], cy = oy + v[1], x = ox + v[2], y = oy + v[3]); break;
          case 't': {
            const smooth = last === 'q' || last === 't';
            cx = smooth ? 2 * x - cx : x; cy = smooth ? 2 * y - cy : y;
            out.push(4, cx, cy, x = ox + v[0], y = oy + v[1]);
            break;
          }
          case 'a': {
            const ex = ox + v[5], ey = oy + v[6];
            pathArc(out, x, y, v[0], v[1], v[2], v[3], v[4], ex, ey);
            x = ex; y = ey;
            break;
          }
        }
        last = kind;
      }
    }
    return out;
  }
  // An elliptical arc given by its ends (SVG 2, "Conversion from endpoint to center parameterization").
  function pathArc(out, x0, y0, rx, ry, turn, large, sweep, x1, y1) {
    rx = Math.abs(rx); ry = Math.abs(ry);
    if (x0 === x1 && y0 === y1) return;
    if (!rx || !ry) { out.push(1, x1, y1); return; }
    const phi = turn * Math.PI / 180, c = Math.cos(phi), s = Math.sin(phi);
    const dx = (x0 - x1) / 2, dy = (y0 - y1) / 2, px = c * dx + s * dy, py = c * dy - s * dx;
    const grow = (px * px) / (rx * rx) + (py * py) / (ry * ry);
    if (grow > 1) { rx *= Math.sqrt(grow); ry *= Math.sqrt(grow); }
    const under = rx * rx * py * py + ry * ry * px * px;
    const k = (large === sweep ? -1 : 1) * Math.sqrt(Math.max(0, (rx * rx * ry * ry - under) / under));
    const qx = k * rx * py / ry, qy = -k * ry * px / rx;
    const a0 = Math.atan2((py - qy) / ry, (px - qx) / rx);
    let a1 = Math.atan2((-py - qy) / ry, (-px - qx) / rx);
    if (sweep && a1 < a0) a1 += 2 * Math.PI;
    if (!sweep && a1 > a0) a1 -= 2 * Math.PI;
    out.push(3, c * qx - s * qy + (x0 + x1) / 2, s * qx + c * qy + (y0 + y1) / 2, rx, ry, phi, a0, a1, sweep ? 0 : 1);
  }

  // A path's commands as lines: a list of subpaths, each a list of numbers x, y, x, y..., `closed` set on a closed one.
  const CURVE_PIECES = 96;
  function pathLines(cmds) {
    const all = [];
    let line = null, x = 0, y = 0, sx = 0, sy = 0;
    const begin = () => { if (!line) { line = [x, y]; all.push(line); sx = x; sy = y; } };
    const to = (a, b) => { begin(); line.push(a, b); x = a; y = b; };
    const curve = (at) => { begin(); for (let k = 1; k <= CURVE_PIECES; k++) { const p = at(k / CURVE_PIECES); line.push(p[0], p[1]); } x = line[line.length - 2]; y = line[line.length - 1]; };
    for (let i = 0; i < cmds.length;) {
      switch (cmds[i]) {
        case 0: x = cmds[i + 1]; y = cmds[i + 2]; line = null; begin(); i += 3; break;
        case 1: to(cmds[i + 1], cmds[i + 2]); i += 3; break;
        case 2: if (line) { line.push(sx, sy); line.closed = true; x = sx; y = sy; line = null; } i += 1; break;
        case 3: {
          const [cx, cy, rx, ry, turn, a0, a1] = cmds.slice(i + 1, i + 8), c = Math.cos(turn), s = Math.sin(turn);
          const at = (t) => { const a = a0 + (a1 - a0) * t, ex = rx * Math.cos(a), ey = ry * Math.sin(a); return [cx + ex * c - ey * s, cy + ex * s + ey * c]; };
          if (!line) { const p = at(0); x = p[0]; y = p[1]; }
          curve(at);
          i += 9;
          break;
        }
        case 4: {
          const [ax, ay, bx, by] = cmds.slice(i + 1, i + 5), x0 = x, y0 = y;
          curve((t) => { const u = 1 - t; return [u * u * x0 + 2 * u * t * ax + t * t * bx, u * u * y0 + 2 * u * t * ay + t * t * by]; });
          i += 5;
          break;
        }
        case 5: {
          const [ax, ay, bx, by, ex, ey] = cmds.slice(i + 1, i + 7), x0 = x, y0 = y;
          curve((t) => {
            const u = 1 - t, p = u * u * u, q = 3 * u * u * t, r = 3 * u * t * t, w = t * t * t;
            return [p * x0 + q * ax + r * bx + w * ex, p * y0 + q * ay + r * by + w * ey];
          });
          i += 7;
          break;
        }
        default: return all;
      }
    }
    return all;
  }

  // An SVG length in user units: an attribute's, or its default. A percentage is of the nearest viewport.
  function svgLength(id, name, axis, usual = 0) {
    const v = /^\s*([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)\s*([a-z%]*)\s*$/i.exec(getA(id, name) ?? '');
    if (!v) return usual;
    const n = +v[1], unit = v[2].toLowerCase();
    if (unit === '') return n;
    if (unit === '%') {
      const [w, h] = svgViewport(id);
      return n / 100 * (axis === 'x' ? w : axis === 'y' ? h : Math.sqrt((w * w + h * h) / 2));
    }
    if (unit === 'em' || unit === 'rem' || unit === 'ex') return n * svgFont(id).size * (unit === 'ex' ? 0.5 : 1);
    return n * (LENGTH_UNITS[unit] ?? 0);
  }
  const isSvg = (id, name) => N.kind(id) === 1 && N.ns(id) === 2 && (name === undefined || localNameOf(id) === name);
  const svgAround = (id) => { for (let p = N.parent(id); p && N.kind(p) === 1; p = N.parent(p)) if (isSvg(p, 'svg')) return p; return 0; };
  function viewBoxOf(id) {
    const v = (getA(id, 'viewBox') ?? '').trim().split(/[\s,]+/).map(Number);
    return v.length === 4 && v.every(Number.isFinite) && v[2] >= 0 && v[3] >= 0 ? v : null;
  }
  // The size of an <svg>: its content box where it is laid out, its attributes inside another one.
  function svgSize(id) {
    if (svgAround(id)) return [svgLength(id, 'width', 'x', svgViewport(id)[0]), svgLength(id, 'height', 'y', svgViewport(id)[1])];
    const l = layoutOf(id);
    if (!l || !(l.width || l.height)) return [svgLength(id, 'width', 'x', 300), svgLength(id, 'height', 'y', 150)];
    return [Math.max(0, l.width - l.border[0] - l.border[2] - l.padding[0] - l.padding[2]), Math.max(0, l.height - l.border[1] - l.border[3] - l.padding[1] - l.padding[3])];
  }
  function svgViewport(id) {
    const svg = svgAround(id);
    if (!svg) { const b = boxOf(id); return [b.width, b.height]; }
    const v = viewBoxOf(svg);
    return v ? [v[2], v[3]] : svgSize(svg);
  }
  // The viewBox laid in the size of its <svg>, by preserveAspectRatio.
  function viewBoxMatrix(id) {
    const v = viewBoxOf(id);
    if (!v || !v[2] || !v[3]) return [1, 0, 0, 1, 0, 0];
    const [w, h] = svgSize(id);
    let kx = w / v[2], ky = h / v[3], x = 0, y = 0;
    const p = /(?:^|\s)x(Min|Mid|Max)Y(Min|Mid|Max)(?:\s+(meet|slice))?/.exec(getA(id, 'preserveAspectRatio') ?? 'xMidYMid');
    if (!/^\s*none\b/.test(getA(id, 'preserveAspectRatio') ?? '')) {
      const k = p && p[3] === 'slice' ? Math.max(kx, ky) : Math.min(kx, ky), part = { Min: 0, Mid: 0.5, Max: 1 };
      x = (w - v[2] * k) * part[p ? p[1] : 'Mid']; y = (h - v[3] * k) * part[p ? p[2] : 'Mid'];
      kx = ky = k;
    }
    return [kx, 0, 0, ky, x - v[0] * kx, y - v[1] * ky];
  }

  // ---- Transforms: SVGTransform, its list, the attribute they are. ----

  const SVG_TRANSFORMS = { matrix: 1, translate: 2, scale: 3, rotate: 4, skewx: 5, skewy: 6 };
  // The attribute's transforms, as { type, angle, m (six numbers), text }; null when it is not a list of them.
  function svgTransformsOf(text) {
    const out = [];
    let rest = String(text).trim();
    while (rest) {
      const f = /^([a-zA-Z]+)\s*\(([^()]*)\)[\s,]*/.exec(rest);
      if (!f) return null;
      rest = rest.slice(f[0].length);
      const v = f[2].trim() === '' ? [] : f[2].trim().split(/\s*,\s*|\s+|(?<=\d)(?=[+-])(?<!e)/i).map(Number);
      const one = svgTransform(f[1].toLowerCase(), v);
      if (!one || !v.every(Number.isFinite)) return null;
      out.push(one);
    }
    return out;
  }
  function svgTransform(name, v) {
    const n = v.length, type = SVG_TRANSFORMS[name];
    const made = (m, angle = 0) => ({ type, angle, m, text: `${name === 'skewx' ? 'skewX' : name === 'skewy' ? 'skewY' : name}(${v.join(' ')})` });
    switch (name) {
      case 'matrix': return n === 6 ? made(v.slice()) : null;
      case 'translate': return n === 1 || n === 2 ? made([1, 0, 0, 1, v[0], v[1] ?? 0]) : null;
      case 'scale': return n === 1 || n === 2 ? made([v[0], 0, 0, v[1] ?? v[0], 0, 0]) : null;
      case 'rotate': {
        if (n !== 1 && n !== 3) return null;
        const [s, c] = sinCosDegrees(v[0]), x = v[1] ?? 0, y = v[2] ?? 0;
        return made([c, s, -s, c, x - c * x + s * y, y - s * x - c * y], v[0]);
      }
      case 'skewx': return n === 1 ? made([1, 0, Math.tan(v[0] * Math.PI / 180), 1, 0, 0], v[0]) : null;
      case 'skewy': return n === 1 ? made([1, Math.tan(v[0] * Math.PI / 180), 0, 1, 0, 0], v[0]) : null;
      default: return null;
    }
  }
  const productOf = (list) => list.reduce((m, t) => multiply(m, t.m), [1, 0, 0, 1, 0, 0]);
  // An element's own transform: its style's (the CSS property wins over the attribute), else its attribute's.
  function ownTransform(id) {
    const css = getA(id, 'style') === null ? '' : styleOf(id).getPropertyValue('transform');
    if (css) {
      const s = transformListOf(css);
      if (s && s !== 'relative') return [s.m[0], s.m[1], s.m[4], s.m[5], s.m[12], s.m[13]];
    }
    const a = getA(id, isSvg(id, 'linearGradient') || isSvg(id, 'radialGradient') ? 'gradientTransform' : isSvg(id, 'pattern') ? 'patternTransform' : 'transform');
    return a ? productOf(svgTransformsOf(a) ?? []) : [1, 0, 0, 1, 0, 0];
  }
  const domMatrixOf = (m) => madeMatrix({ m: flat16(...m), flat: true });

  const svgTransforms = new WeakMap(); // SVGTransform -> { t, changed }
  class SVGTransform {
    get type() { return svgTransforms.get(this).t.type; }
    get angle() { return svgTransforms.get(this).t.angle; }
    get matrix() { return domMatrixOf(svgTransforms.get(this).t.m); }
    setMatrix(matrix) { const { m } = matrixFromInit(matrix, "Failed to execute 'setMatrix' on 'SVGTransform'"); setTransform(this, 'matrix', [m[0], m[1], m[4], m[5], m[12], m[13]]); }
    setTranslate(x, y) { setTransform(this, 'translate', [+x, +y]); }
    setScale(x, y) { setTransform(this, 'scale', [+x, +y]); }
    setRotate(angle, x, y) { setTransform(this, 'rotate', [+angle, +x, +y]); }
    setSkewX(angle) { setTransform(this, 'skewx', [+angle]); }
    setSkewY(angle) { setTransform(this, 'skewy', [+angle]); }
  }
  ['UNKNOWN', 'MATRIX', 'TRANSLATE', 'SCALE', 'ROTATE', 'SKEWX', 'SKEWY'].forEach((name, value) => {
    for (const o of [SVGTransform, SVGTransform.prototype]) Object.defineProperty(o, `SVG_TRANSFORM_${name}`, { value, enumerable: true });
  });
  function setTransform(w, name, v) { const s = svgTransforms.get(w); s.t = svgTransform(name, v); s.changed?.(); }
  const newTransform = (t) => { const w = new SVGTransform(); svgTransforms.set(w, { t, changed: null }); return w; };

  // The list lives on its element's attribute: read again when the attribute changed, written when the list does.
  const transformLists = new WeakMap(); // list -> { id, attr, text, items }
  class SVGTransformList {
    get numberOfItems() { return listOf(this).items.length; }
    get length() { return listOf(this).items.length; }
    getItem(i) { return listOf(this).items[inList(this, i, 'getItem')]; }
    clear() { listOf(this).items = []; writeList(this); }
    initialize(item) { listOf(this).items = []; return this.appendItem(item); }
    appendItem(item) { return this.insertItemBefore(item, listOf(this).items.length); }
    insertItemBefore(item, i) { const s = listOf(this); item = ownItem(item); s.items.splice(Math.min(i >>> 0, s.items.length), 0, item); writeList(this); return item; }
    replaceItem(item, i) { i = inList(this, i, 'replaceItem'); item = ownItem(item); listOf(this).items[i] = item; writeList(this); return item; }
    removeItem(i) { const [item] = listOf(this).items.splice(inList(this, i, 'removeItem'), 1); svgTransforms.get(item).changed = null; writeList(this); return item; }
    createSVGTransformFromMatrix(matrix) { const t = newTransform(svgTransform('matrix', [1, 0, 0, 1, 0, 0])); t.setMatrix(matrix); return t; }
    consolidate() {
      const s = listOf(this);
      if (!s.items.length) return null;
      const one = newTransform(svgTransform('matrix', productOf(s.items.map((w) => svgTransforms.get(w).t))));
      // (The attribute keeps what it says, as in Chromium, until an item changes.)
      s.items = [one];
      svgTransforms.get(one).changed = () => writeList(this);
      return one;
    }
    [Symbol.iterator]() { return listOf(this).items.slice()[Symbol.iterator](); }
  }
  function listOf(w) {
    const s = transformLists.get(w), text = getA(s.id, s.attr);
    if (text !== s.text) {
      s.text = text;
      s.items = (svgTransformsOf(text ?? '') ?? []).map(newTransform);
      for (const i of s.items) svgTransforms.get(i).changed = () => writeList(w);
    }
    return s;
  }
  function writeList(w) {
    const s = transformLists.get(w);
    for (const i of s.items) svgTransforms.get(i).changed = () => writeList(w);
    s.text = s.items.map((i) => svgTransforms.get(i).t.text).join(' ');
    setA(s.id, s.attr, s.text);
  }
  function inList(w, i, method) {
    const n = listOf(w).items.length;
    if ((i >>>= 0) >= n) throw fail('IndexSizeError', `Failed to execute '${method}' on 'SVGTransformList': The index provided (${i}) is greater than the maximum bound (${n}).`);
    return i;
  }
  function ownItem(item) {
    const s = svgTransforms.get(item);
    if (!s) throw new TypeError("parameter 1 is not of type 'SVGTransform'.");
    return s.changed ? newTransform(s.t) : item;
  }

  // ---- The animated attributes scripts read (`x.baseVal.value`, `viewBox.baseVal`, `points`, `transform.baseVal`). ----

  const perAttribute = (id, attr, make) => {
    const w = wrap(id);
    let all = animated.get(w);
    if (!all) animated.set(w, (all = new Map()));
    let a = all.get('=' + attr);
    if (!a) { all.set('=' + attr, (a = make())); pins.set(a, w); }
    return a;
  };
  const fixedPair = (base) => Object.freeze({ get baseVal() { return base; }, get animVal() { return base; } });
  class SVGLength {}
  ['UNKNOWN', 'NUMBER', 'PERCENTAGE', 'EMS', 'EXS', 'PX', 'CM', 'MM', 'IN', 'PT', 'PC'].forEach((name, value) => {
    for (const o of [SVGLength, SVGLength.prototype]) Object.defineProperty(o, `SVG_LENGTHTYPE_${name}`, { value, enumerable: true });
  });
  const LENGTH_TYPES = ['', '', '%', 'em', 'ex', 'px', 'cm', 'mm', 'in', 'pt', 'pc'];
  function animatedLength(id, attr, axis, usual) {
    return perAttribute(id, attr, () => {
      const parts = () => /^\s*([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)\s*([a-z%]*)\s*$/i.exec(getA(id, attr) ?? usual) ?? [0, '0', ''];
      const length = Object.defineProperties(new SVGLength(), {
        value: { get: () => (getA(id, attr) === null && usual.endsWith('%') ? svgViewport(id)[axis === 'x' ? 0 : 1] * Number.parseFloat(usual) / 100 : svgLength(id, attr, axis, Number.parseFloat(usual))),
          set: (v) => setA(id, attr, String(+v)), enumerable: true, configurable: true },
        valueInSpecifiedUnits: { get: () => +parts()[1], set: (v) => setA(id, attr, String(+v) + parts()[2]), enumerable: true, configurable: true },
        valueAsString: { get: () => parts()[1] + parts()[2], set: (v) => setA(id, attr, String(v)), enumerable: true, configurable: true },
        unitType: { get: () => { const at = LENGTH_TYPES.indexOf(parts()[2].toLowerCase()); return at < 1 ? 1 : at; }, enumerable: true, configurable: true },
        newValueSpecifiedUnits: { value: (type, v) => setA(id, attr, String(+v) + (LENGTH_TYPES[type] ?? '')), writable: true, configurable: true },
        convertToSpecifiedUnits: { value: (type) => { const unit = LENGTH_TYPES[type] ?? '', now = svgLength(id, attr, axis); setA(id, attr, String(now / (LENGTH_UNITS[unit] ?? 1)) + (LENGTH_UNITS[unit] ? unit : '')); }, writable: true, configurable: true },
      });
      return fixedPair(length);
    });
  }
  // (viewBox and its numbers: written, they are the attribute's.)
  function animatedViewBox(id) {
    return perAttribute(id, 'viewBox', () => {
      const at = (i) => (viewBoxOf(id) ?? [0, 0, 0, 0])[i];
      const put = (i, v) => { const now = viewBoxOf(id) ?? [0, 0, 0, 0]; now[i] = +v; setA(id, 'viewBox', now.join(' ')); };
      const rect = Object.create(DOMRect.prototype);
      ['x', 'y', 'width', 'height'].forEach((name, i) => Object.defineProperty(rect, name, { get: () => at(i), set: (v) => put(i, v), enumerable: true, configurable: true }));
      return fixedPair(rect);
    });
  }
  const pointNumbers = (id) => {
    const v = (getA(id, 'points') ?? '').match(/[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?/gi) ?? [];
    return v.slice(0, v.length & ~1).map(Number);
  };
  class SVGPointList {
    get numberOfItems() { return pointNumbers(this[ID]).length / 2; }
    get length() { return pointNumbers(this[ID]).length / 2; }
    getItem(i) {
      const v = pointNumbers(this[ID]), id = this[ID];
      if ((i >>>= 0) * 2 >= v.length) throw fail('IndexSizeError', `Failed to execute 'getItem' on 'SVGPointList': The index provided (${i}) is greater than the maximum bound (${v.length / 2}).`);
      const p = new DOMPoint(v[i * 2], v[i * 2 + 1]);
      ['x', 'y'].forEach((name, k) => Object.defineProperty(p, name, {
        get: () => pointNumbers(id)[i * 2 + k] ?? 0, set: (n) => { const all = pointNumbers(id); all[i * 2 + k] = +n; putPoints(id, all); }, enumerable: true, configurable: true,
      }));
      return p;
    }
    clear() { putPoints(this[ID], []); }
    initialize(p) { putPoints(this[ID], [+p.x, +p.y]); return p; }
    appendItem(p) { putPoints(this[ID], [...pointNumbers(this[ID]), +p.x, +p.y]); return p; }
    insertItemBefore(p, i) { const v = pointNumbers(this[ID]); v.splice(Math.min(i >>> 0, v.length / 2) * 2, 0, +p.x, +p.y); putPoints(this[ID], v); return p; }
    replaceItem(p, i) { this.getItem(i); const v = pointNumbers(this[ID]); v.splice(i * 2, 2, +p.x, +p.y); putPoints(this[ID], v); return p; }
    removeItem(i) { this.getItem(i); const v = pointNumbers(this[ID]), [x, y] = v.splice(i * 2, 2); putPoints(this[ID], v); return new DOMPoint(x, y); }
    [Symbol.iterator]() { return Array.from({ length: this.length }, (_, i) => this.getItem(i))[Symbol.iterator](); }
  }
  function putPoints(id, v) { setA(id, 'points', Array.from({ length: v.length / 2 }, (_, i) => `${v[i * 2]},${v[i * 2 + 1]}`).join(' ')); }

  // ---- Shapes: their path, box and length. ----

  // An SVG text's font, as canvas's text takes it: what its nearest ancestors say.
  function svgFont(id) {
    const say = (name, usual) => {
      for (let p = id; p && N.kind(p) === 1; p = N.parent(p)) {
        const v = (getA(p, 'style') === null ? '' : styleOf(p).getPropertyValue(name)) || (N.ns(p) === 2 ? getA(p, name) : '') || (isSvg(p) && svgAround(p) ? '' : computedStyle(p).getPropertyValue(name));
        if (v && v !== 'inherit') return v;
      }
      return usual;
    };
    const size = /^([\d.]+)(px|pt)?$/.exec(say('font-size', '16px').trim());
    const css = `${say('font-style', 'normal')} ${say('font-weight', '400')} ${size ? +size[1] * (size[2] === 'pt' ? 96 / 72 : 1) : 16}px ${say('font-family', 'serif')}`;
    return parseFont(css, 16) || parseFont('16px serif', 16);
  }
  function shapeCommands(id) {
    const n = (name, axis, usual) => svgLength(id, name, axis, usual);
    const oval = (x, y, rx, ry) => (rx > 0 && ry > 0 ? [3, x, y, rx, ry, 0, 0, 2 * Math.PI, 0, 2] : []);
    switch (localNameOf(id)) {
      case 'path': return pathDataCommands(getA(id, 'd') ?? '');
      case 'circle': return oval(n('cx', 'x'), n('cy', 'y'), n('r'), n('r'));
      case 'ellipse': {
        const rx = n('rx', 'x', NaN), ry = n('ry', 'y', NaN);
        return oval(n('cx', 'x'), n('cy', 'y'), rx === rx ? rx : ry, ry === ry ? ry : rx);
      }
      case 'line': return [0, n('x1', 'x'), n('y1', 'y'), 1, n('x2', 'x'), n('y2', 'y')];
      case 'rect': {
        const x = n('x', 'x'), y = n('y', 'y'), w = n('width', 'x'), h = n('height', 'y');
        if (!(w > 0 && h > 0)) return [];
        let rx = n('rx', 'x', NaN), ry = n('ry', 'y', NaN);
        if (rx !== rx) rx = ry; if (ry !== ry) ry = rx;
        rx = Math.min(rx || 0, w / 2); ry = Math.min(ry || 0, h / 2);
        if (!(rx > 0 && ry > 0)) return [0, x, y, 1, x + w, y, 1, x + w, y + h, 1, x, y + h, 2];
        const q = Math.PI / 2;
        return [0, x + rx, y, 1, x + w - rx, y, 3, x + w - rx, y + ry, rx, ry, 0, -q, 0, 0, 1, x + w, y + h - ry, 3, x + w - rx, y + h - ry, rx, ry, 0, 0, q, 0,
          1, x + rx, y + h, 3, x + rx, y + h - ry, rx, ry, 0, q, 2 * q, 0, 1, x, y + ry, 3, x + rx, y + ry, rx, ry, 0, 2 * q, 3 * q, 0, 2];
      }
      case 'polyline': case 'polygon': {
        const v = pointNumbers(id), out = [];
        for (let i = 0; i < v.length; i += 2) out.push(i ? 1 : 0, v[i], v[i + 1]);
        if (v.length && localNameOf(id) === 'polygon') out.push(2);
        return out;
      }
      default: return [];
    }
  }
  // (The last shape asked about: a script that walks along a path asks for a point at a time.)
  let lastShape = { key: '', lines: [], length: 0 };
  function shapeLines(id) {
    const cmds = localNameOf(id) === 'path' ? null : shapeCommands(id), key = cmds ? cmds.join() : 'd' + (getA(id, 'd') ?? '');
    if (lastShape.key !== key) {
      const lines = pathLines(cmds ?? shapeCommands(id));
      let length = 0;
      for (const l of lines) for (let i = 2; i < l.length; i += 2) length += Math.hypot(l[i] - l[i - 2], l[i + 1] - l[i - 1]);
      lastShape = { key, lines, length };
    }
    return lastShape;
  }
  const NO_BOX = null;
  const boxAround = (points) => {
    let l = Infinity, t = Infinity, r = -Infinity, b = -Infinity;
    for (let i = 0; i < points.length; i += 2) { l = Math.min(l, points[i]); r = Math.max(r, points[i]); t = Math.min(t, points[i + 1]); b = Math.max(b, points[i + 1]); }
    return l <= r ? [l, t, r, b] : NO_BOX;
  };
  const joined = (a, b) => (!a ? b : !b ? a : [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.max(a[2], b[2]), Math.max(a[3], b[3])]);
  const through = (m, b) => (b ? boxAround([[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]].flatMap(([x, y]) => [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]])) : NO_BOX);
  const GROUPS = new Set(['svg', 'g', 'a', 'switch', 'symbol', 'use']);
  const NOT_DRAWN = new Set(['defs', 'clipPath', 'mask', 'marker', 'pattern', 'linearGradient', 'radialGradient', 'symbol', 'title', 'desc', 'metadata', 'style', 'script', 'filter']);
  // An element's box in its own user space ([left, top, right, bottom]): what it fills, without strokes.
  function svgBox(id, depth = 0) {
    if (depth > 64) return NO_BOX;
    const name = localNameOf(id), n = (a, axis) => svgLength(id, a, axis);
    if (name === 'use') {
      const target = getA(id, 'href') ?? N.getAttrNS(id, 'http://www.w3.org/1999/xlink', 'href') ?? '';
      const to = target.startsWith('#') ? wrap(id).ownerDocument.getElementById(target.slice(1)) : null;
      if (!to || !isSvg(to[ID])) return NO_BOX;
      const m = isSvg(to[ID], 'symbol') || isSvg(to[ID], 'svg') ? [1, 0, 0, 1, 0, 0] : ownTransform(to[ID]);
      return through([1, 0, 0, 1, n('x', 'x'), n('y', 'y')], through(m, svgBox(to[ID], depth + 1)));
    }
    if (GROUPS.has(name)) {
      let all = NO_BOX;
      for (const c of wrap(id).children) {
        if (!isSvg(c[ID]) || NOT_DRAWN.has(localNameOf(c[ID])) || getA(c[ID], 'display') === 'none') continue;
        const inner = isSvg(c[ID], 'svg') ? multiply([1, 0, 0, 1, svgLength(c[ID], 'x', 'x'), svgLength(c[ID], 'y', 'y')], viewBoxMatrix(c[ID])) : ownTransform(c[ID]);
        all = joined(all, through(inner, svgBox(c[ID], depth + 1)));
      }
      return all;
    }
    if (name === 'image' || name === 'foreignObject') { const x = n('x', 'x'), y = n('y', 'y'); return [x, y, x + n('width', 'x'), y + n('height', 'y')]; }
    if (name === 'text' || name === 'tspan' || name === 'textPath') return svgTextBox(id);
    let all = NO_BOX;
    for (const l of pathLines(shapeCommands(id))) all = joined(all, boxAround(l));
    return all;
  }
  // A text's box: each piece where its x and y (or dx, dy, or the piece before) put it, by its font's ascent and descent.
  function svgTextBox(id) {
    let all = NO_BOX, x = 0, y = 0;
    const walk = (at) => {
      const first = (name) => { const v = Number.parseFloat(getA(at, name) ?? ''); return v === v ? v : null; };
      x = (first('x') ?? x) + (first('dx') ?? 0); y = (first('y') ?? y) + (first('dy') ?? 0);
      const font = svgFont(at), anchor = (getA(at, 'style') === null ? '' : styleOf(at).getPropertyValue('text-anchor')) || getA(at, 'text-anchor') || getA(N.parent(at) || at, 'text-anchor');
      for (const c of wrap(at).childNodes) {
        if (c.nodeType === 1) { if (isSvg(c[ID])) walk(c[ID]); continue; }
        if (c.nodeType !== 3) continue;
        const text = c.data.replace(/[\t\n\f\r ]+/g, ' ').replace(/^ | $/g, '');
        if (!text) continue;
        const r = textMeasures(font, text, false), left = x - (anchor === 'middle' ? r[0] / 2 : anchor === 'end' ? r[0] : 0);
        all = joined(all, [left, y - r[5], left + r[0], y + r[6]]);
        x = left + r[0];
      }
    };
    // (A piece of a text starts where the text around it has it when it does not say.)
    if (!isSvg(id, 'text') && getA(id, 'x') === null) { const p = N.parent(id); if (p && isSvg(p)) { x = Number.parseFloat(getA(p, 'x') ?? '') || 0; y = Number.parseFloat(getA(p, 'y') ?? '') || 0; } }
    walk(id);
    return all;
  }
  // From an element's user space to the nearest <svg>'s size (`screen`: to the window).
  function svgMatrix(id, screen) {
    let m = [1, 0, 0, 1, 0, 0];
    for (let at = id; at && isSvg(at); at = N.parent(at)) {
      if (!isSvg(at, 'svg')) { m = multiply(ownTransform(at), m); continue; }
      m = multiply(viewBoxMatrix(at), m);
      const outer = !svgAround(at);
      if (!screen && (at !== id || outer)) return m;
      if (!outer) { m = multiply([1, 0, 0, 1, svgLength(at, 'x', 'x'), svgLength(at, 'y', 'y')], m); continue; }
      if (!screen) return m;
      const l = layoutOf(at), b = boxOf(at);
      const kx = l && l.width ? b.width / l.width : 1, ky = l && l.height ? b.height / l.height : 1;
      return multiply([kx, 0, 0, ky, b.x + (l ? (l.border[0] + l.padding[0]) * kx : 0), b.y + (l ? (l.border[1] + l.padding[1]) * ky : 0)], m);
    }
    return screen ? null : m;
  }
  // Where a shape is in the window (its fill's box, as Chromium's): the engine lays out the <svg> alone.
  function svgScreenBox(id) {
    if (!isConnected(id)) return null;
    const box = svgBox(id), m = box && svgMatrix(id, true);
    if (!m) return null;
    const [l, t, r, b] = through(m, box);
    return new DOMRect(l, t, r - l, b - t);
  }

  const svgMembers = (cls, members) => {
    for (const [name, d] of Object.entries(Object.getOwnPropertyDescriptors(members))) Object.defineProperty(cls.prototype, name, { ...d, enumerable: true, configurable: true });
  };
  svgMembers(SVGGraphicsElement, {
    get transform() {
      const id = this[ID];
      return perAttribute(id, 'transform', () => {
        const list = new SVGTransformList();
        transformLists.set(list, { id, attr: 'transform', text: null, items: [] });
        return fixedPair(list);
      });
    },
    getBBox() { const b = svgBox(this[ID]); return b ? new DOMRect(b[0], b[1], b[2] - b[0], b[3] - b[1]) : new DOMRect(0, 0, 0, 0); },
    getCTM() { return isConnected(this[ID]) ? domMatrixOf(svgMatrix(this[ID], false)) : null; },
    getScreenCTM() { const m = isConnected(this[ID]) ? svgMatrix(this[ID], true) : null; return m && domMatrixOf(m); },
    getBoundingClientRect() {
      if (isSvg(this[ID], 'svg') && !svgAround(this[ID])) return boxOf(this[ID]);
      return svgScreenBox(this[ID]) ?? new DOMRect(0, 0, 0, 0);
    },
    getClientRects() {
      if (isSvg(this[ID], 'svg') && !svgAround(this[ID])) return Element.prototype.getClientRects.call(this);
      const r = svgScreenBox(this[ID]);
      return r ? [r] : [];
    },
  });
  svgMembers(SVGGeometryElement, {
    getTotalLength() { return shapeLines(this[ID]).length; },
    getPointAtLength(distance) {
      const { lines, length } = shapeLines(this[ID]);
      let left = Math.min(Math.max(+distance || 0, 0), length), x = lines[0]?.[0] ?? 0, y = lines[0]?.[1] ?? 0;
      for (const l of lines) {
        for (let i = 2; i < l.length; i += 2) {
          const dx = l[i] - l[i - 2], dy = l[i + 1] - l[i - 1], d = Math.hypot(dx, dy);
          if (d >= left && d > 0) return new DOMPoint(l[i - 2] + dx * left / d, l[i - 1] + dy * left / d);
          left -= d; x = l[i]; y = l[i + 1];
        }
      }
      return new DOMPoint(x, y);
    },
    isPointInFill(point) {
      const px = numberOr(point?.x, 0), py = numberOr(point?.y, 0);
      let turns = 0, crossings = 0;
      for (const l of shapeLines(this[ID]).lines) {
        for (let i = 0, j = l.length - 2; i < l.length; j = i, i += 2) {
          const x0 = l[j], y0 = l[j + 1], x1 = l[i], y1 = l[i + 1];
          if ((y0 <= py) !== (y1 <= py) && px < x0 + (py - y0) / (y1 - y0) * (x1 - x0)) { crossings++; turns += y1 > y0 ? 1 : -1; }
        }
      }
      const rule = (getA(this[ID], 'style') === null ? '' : styleOf(this[ID]).getPropertyValue('fill-rule')) || getA(this[ID], 'fill-rule');
      return rule === 'evenodd' ? crossings % 2 === 1 : turns !== 0;
    },
    isPointInStroke(point) {
      const px = numberOr(point?.x, 0), py = numberOr(point?.y, 0), half = (Number.parseFloat(getA(this[ID], 'stroke-width') ?? '') || 1) / 2;
      return shapeLines(this[ID]).lines.some((l) => {
        for (let i = 2; i < l.length; i += 2) {
          const dx = l[i] - l[i - 2], dy = l[i + 1] - l[i - 1], d = dx * dx + dy * dy;
          const t = d ? Math.min(1, Math.max(0, ((px - l[i - 2]) * dx + (py - l[i - 1]) * dy) / d)) : 0;
          if (Math.hypot(px - l[i - 2] - t * dx, py - l[i - 1] - t * dy) <= half) return true;
        }
        return false;
      });
    },
  });
  svgMembers(SVGSVGElement, {
    createSVGPoint() { return new DOMPoint(); }, createSVGRect() { return new DOMRect(); }, createSVGMatrix() { return new DOMMatrix(); },
    createSVGTransform() { return newTransform(svgTransform('matrix', [1, 0, 0, 1, 0, 0])); },
    createSVGTransformFromMatrix(matrix) { return SVGTransformList.prototype.createSVGTransformFromMatrix(matrix); },
    get viewBox() { return animatedViewBox(this[ID]); },
  });
  svgMembers(G.SVGSymbolElement, { get viewBox() { return animatedViewBox(this[ID]); } });
  for (const [tags, names] of [['SVG Rect Image ForeignObject Use', 'x:x y:y width:x height:y'], ['Rect Ellipse', 'rx:x ry:y'], ['Circle Ellipse', 'cx:x cy:y'],
    ['Circle', 'r:'], ['Line', 'x1:x y1:y x2:x y2:y']]) {
    for (const tag of tags.split(' ')) {
      for (const [name, axis] of names.split(' ').map((n) => n.split(':'))) {
        const usual = tag === 'SVG' && (name === 'width' || name === 'height') ? '100%' : '0';
        Object.defineProperty(G[`SVG${tag}Element`].prototype, name, { get() { return animatedLength(this[ID], name, axis, usual); }, enumerable: true, configurable: true });
      }
    }
  }
  for (const cls of [G.SVGPolylineElement, G.SVGPolygonElement]) {
    svgMembers(cls, {
      get points() { const id = this[ID]; return perAttribute(id, 'points', () => Object.defineProperty(new SVGPointList(), ID, { value: id })); },
      get animatedPoints() { return this.points; },
    });
  }
  svgMembers(G.SVGTextContentElement, svgTextMembers());
  svgMembers(G.SVGTextElement, svgTextMembers());
  svgMembers(G.SVGTSpanElement, svgTextMembers());
  function svgTextMembers() {
    return {
      getComputedTextLength() { return textMeasures(svgFont(this[ID]), this.textContent.replace(/[\t\n\f\r ]+/g, ' ').trim(), false)[0]; },
      getSubStringLength(from, count) { return textMeasures(svgFont(this[ID]), this.textContent.substr(from, count), false)[0]; },
      getNumberOfChars() { return this.textContent.replace(/[\t\n\f\r ]+/g, ' ').trim().length; },
    };
  }
