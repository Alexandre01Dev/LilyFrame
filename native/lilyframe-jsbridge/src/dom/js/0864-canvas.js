  // ---- Canvas (the HTML Standard's canvas element, its 2D context, OffscreenCanvas, ImageData, ImageBitmap). A
  // context's bitmap is the bridge's own pixel buffer, straight RGBA as getImageData gives it (no second graphics
  // engine: the host draws the page; this only keeps what a script may read back). Rectangles, image data and other
  // canvases or bitmaps are drawn into it through the current transform (nearest pixel, no antialiasing); paths and text
  // keep their state and answer as a browser's would, without pixels. Images (img elements, Blobs) are decoded natively
  // as Chromium draws them (imagePixelsOf, blobImageSource). A bitmap drawn into is given to the host at the
  // end of the call to show in its canvas's box (09-host.js); toDataURL, toBlob and convertToBlob encode it natively
  // (src/image: PNG, JPEG). A bitmap an image of another origin was drawn into is tainted: reading it back throws a
  // SecurityError, as in a browser. The pixels and the taint live behind WeakMaps whose methods are taken as the DOM
  // starts, and no built-in a page may replace is handed a bitmap's pixels (pixels, below). ----
  // Declared by an earlier file of this one scope (lib.rs concatenates the files), assigned here:
  /* global attributeSteps:writable */
  const CANVAS_MAX_SIDE = 32767;
  const CANVAS_MAX_AREA = 2 ** 28;
  const SVG_NS_ID = 2;
  // (Pixels written four bytes at a time where the machine is little-endian: every one the bridge is built for.)
  const LITTLE_ENDIAN = new Uint8Array(new Uint32Array([1]).buffer)[0] === 1; // (pixels: none yet, the DOM starts)
  // The canvas's slots (an ImageData's, a context's, a bitmap's pixels and taint), each kept in a WeakMap reached through
  // its methods as they were when the DOM started (the check of lily/wasm-canvas, N2: a page that replaced
  // WeakMap.prototype.get was handed a tainted bitmap's slots, its pixels and its flag).
  const slotApply = Reflect.apply, slotGet = WeakMap.prototype.get, slotSet = WeakMap.prototype.set;
  // ---- Pixels. A bitmap's are an array of the page's realm, and may be another site's picture, one its user is signed in
  // for: a page that replaced a built-in the array is handed to has it, and one that has a clean canvas's has what is drawn
  // there later. So, of everything that carries pixels (its name ends in `px`, or in `px32` for words):
  // - it is made, copied, filled and seen as words by the functions here alone, from built-ins taken as the DOM starts; its
  //   length is its bitmap's (4 * w * h), never asked of it; for the rest it is read and written by index, which no page
  //   comes between, or given to a native function. (No `slice` nor `subarray`, taken or not: they ask the page's
  //   prototypes for a constructor. Nor a typed array made from another: Bellard's QuickJS asks as much of its buffer.)
  // - an object that holds it has no prototype, and says all it may be asked for: an accessor a page puts on
  //   Object.prototype under a name an object lacks is handed the object. It is in no array nor Map a page's methods see.
  // - no code of the page's runs between the moment a bitmap is known to be clean and the one its pixels are taken: what
  //   converts the page's arguments, or calls a built-in, comes before; and drawing, which goes on for long, has it that
  //   nothing else is drawn meanwhile (`drawing`).
  // src/tests/pixel_sources.rs reads the files of the bridge for the first two; lilyframe-host's tests/foreign_answers.rs
  // tries them, on a page whose built-ins all look at what they are given. ----
  const PX = Object.freeze({
    __proto__: null, U8C: Uint8ClampedArray, U32: Uint32Array, protoOf: Object.getPrototypeOf,
    buffer: Object.getOwnPropertyDescriptor(Object.getPrototypeOf(Uint8Array.prototype), 'buffer').get,
    offset: Object.getOwnPropertyDescriptor(Object.getPrototypeOf(Uint8Array.prototype), 'byteOffset').get,
    byteLength: Object.getOwnPropertyDescriptor(Object.getPrototypeOf(Uint8Array.prototype), 'byteLength').get,
    set: Object.getPrototypeOf(Uint8Array.prototype).set, fill: Object.getPrototypeOf(Uint8Array.prototype).fill,
  });
  // Pixels for `n` bytes, transparent black (throws what the engine does when it has no room).
  const newPixels = (n) => new PX.U8C(n);
  // The same pixels in an array of this realm's own (`n` bytes).
  function copyPixels(px, n) {
    const out = new PX.U8C(n);
    slotApply(PX.set, out, [px]);
    return out;
  }
  // The pixels as words, four bytes each, from the array's start (one that has its buffer to itself).
  const pixelWords = (px) => new PX.U32(slotApply(PX.buffer, px, []));
  const fillWords = (px32, word, from, to) => { slotApply(PX.fill, px32, [word, from, to]); };
  // `h` rows of `n` bytes copied: from `from` in `px`, `stride` further each row; to `to` in `out`, `outStride` further.
  function copyRows(px, from, stride, out, to, outStride, n, h) {
    const buffer = slotApply(PX.buffer, px, []);
    from += slotApply(PX.offset, px, []);
    if (n === stride && n === outStride && h > 1) { n *= h; h = 1; }
    for (let y = 0; y < h; y++, from += stride, to += outStride) slotApply(PX.set, out, [new PX.U8C(buffer, from, n), to]);
  }
  // Whether something is being drawn (one for all the realms of the page: an iframe's functions draw on its canvases).
  const drawing = shared.drawing || (shared.drawing = { __proto__: null, now: false });
  // What an image gives a canvas (imageSource): its pixels, or null; whether they may be read back; whether they change
  // after (`live`), or are the asker's own to keep (`own`); an SVG image's drawing (`svg`: svgSource), which has none until it
  // is known where it goes.
  const sourceOf = (px, w, h, clean, opaque, live, own, svg) => ({ __proto__: null, px, w, h, clean, opaque, live, own, svg });
  // An iframe of the page's origin has a realm of its own, a DOM and canvas slots with it, and objects pass between the
  // two: a page draws its bitmap in an iframe's canvas, or calls its own canvas with the functions of an iframe it put in
  // for them (krunker.io's loader: 28 bitmaps refused as no image, and its canvases never shown). So what a realm's slots
  // do not know is asked of the other realms', and a canvas's context is made, and shown, by the realm of its document.
  // (Realms of one origin only: another origin's page never has one in this world, 086-frames.js's loadFrame.)
  // (No table for all of them: a WeakMap's value keeps its key under QuickJS (086-frames.js, retire), and one that
  // outlives an iframe would keep its realm. Their list is weak, by the world's first realm's WeakRef, linked by hand and
  // walked by that realm's own functions: none a page may replace is handed a slot.)
  const canvasRealms = shared.canvasRealms || (shared.canvasRealms = !shared.weakRef ? null : (() => {
    const { make, deref } = shared.weakRef;
    let first = null;
    // The first of the realms but `home` that answers (its `ask` of `what`), the ones that are gone let go of.
    const find = (home, ask, what) => {
      for (let r = first, before = null; r; r = r.next) {
        const other = slotApply(deref, r.ref, []);
        if (other === undefined) {
          if (before) before.next = r.next; else first = r.next;
          continue;
        }
        before = r;
        const v = other === home ? undefined : other.answers[ask](what);
        if (v !== undefined) return v;
      }
      return undefined;
    };
    return Object.freeze({ __proto__: null, find, several: () => first !== null && first.next !== null,
      add: (home) => { find(home, 0, 0); first = { __proto__: null, ref: make(home), next: first }; } });
  })());
  // This realm's: what the others ask of it by number (first whether a document is its own, then each of its slots), the
  // contexts drawn into, and what it does for a canvas or an image of its document.
  const canvasDocument = N.main();
  const canvasHome = { __proto__: null, answers: [(doc) => (doc === canvasDocument ? canvasHome : undefined)], drawn: null,
    contextFor: null, offscreenFor: null, imageSource: null, bitmapOf: null, resetContext: null, methods: { __proto__: null } };
  if (canvasRealms) canvasRealms.add(canvasHome);
  // The realm of a DOM element, by its document (this one when that document has none).
  const homeOf = (id) => (canvasRealms && canvasRealms.several() && canvasRealms.find(canvasHome, 0, N.owner(id))) || canvasHome;
  const canvasSlots = () => {
    const m = new WeakMap(), ask = canvasHome.answers.length;
    const own = (k) => slotApply(slotGet, m, [k]);
    canvasHome.answers[ask] = own;
    canvasHome.answers[ask + 1] = (k) => (own(k) === undefined ? undefined : canvasHome);
    // (Not through `own`: every canvas call asks this, and one function more was some 5 % of a `translate` in QuickJS.)
    const get = (k) => {
      const v = slotApply(slotGet, m, [k]);
      return v === undefined && canvasRealms && canvasRealms.several() ? canvasRealms.find(canvasHome, ask, k) : v;
    };
    // (The realm that made it, when it is another one.)
    const madeBy = (k) => (own(k) === undefined && canvasRealms && canvasRealms.several() ? canvasRealms.find(canvasHome, ask + 1, k) : undefined);
    return Object.freeze({ __proto__: null, own, get, madeBy, has: (k) => get(k) !== undefined, set: (k, v) => { slotApply(slotSet, m, [k, v]); } });
  };
  // An object is changed by its own realm's functions: an iframe's fillRect on the page's context would leave arrays of
  // the iframe's in the page's slots (its bitmap, its transform, its path), and they would keep the whole realm once the
  // iframe is removed. The class's methods and setters are kept for the other realms to call, before a page can reach
  // them. (Only an iframe's look for the object's realm first: the first realm is kept by its world anyway, and a page
  // without an iframe pays nothing.)
  const changedAtHome = (name, C, slots) => {
    const kept = canvasHome.methods[name] = { __proto__: null };
    for (const key of Object.getOwnPropertyNames(C.prototype)) {
      const d = Object.getOwnPropertyDescriptor(C.prototype, key), part = d.set ? 'set' : 'value', f = d[part];
      if (key === 'constructor' || typeof f !== 'function') continue;
      kept[key] = f;
      if (!realmParent || !d.configurable) continue;
      const g = { method(...args) {
        const home = slots.madeBy(this);
        return slotApply(home === undefined ? f : home.methods[name][key], this, args);
      } }.method;
      Object.defineProperty(g, 'name', { value: f.name, configurable: true });
      Object.defineProperty(g, 'length', { value: f.length, configurable: true });
      d[part] = g;
      Object.defineProperty(C.prototype, key, d);
    }
  };

  // ImageData: its slots out of the page's reach (the data, width and height attributes are read-only).
  const imageDataSlots = canvasSlots();
  const imageDataOf = (v, what) => {
    const s = imageDataSlots.get(v);
    if (!s) throw new TypeError(`${what}: parameter is not of type 'ImageData'.`);
    return s;
  };
  // Pixels for w x h, or a RangeError when the bound or the world's memory refuses them.
  function pixelArray(w, h, what) {
    if (w * h > CANVAS_MAX_AREA) throw new RangeError(`${what}: Out of memory at ImageData creation.`);
    try {
      return newPixels(w * h * 4);
    } catch {
      throw new RangeError(`${what}: Out of memory at ImageData creation.`);
    }
  }
  const isUint8Clamped = (a) => ArrayBuffer.isView(a) && Object.prototype.toString.call(a) === '[object Uint8ClampedArray]';
  class ImageData {
    constructor(a, b, c, settings) {
      const what = "Failed to construct 'ImageData'";
      if (arguments.length < 2) throw new TypeError(`${what}: 2 arguments required, but only ${arguments.length} present.`);
      void settings;
      let data, w, h;
      if (typeof a === 'object' && a !== null) {
        if (!isUint8Clamped(a)) throw new TypeError(`${what}: parameter 1 is not of type 'Uint8ClampedArray'.`);
        w = b >>> 0;
        if (a.length === 0 || a.length % 4) throw fail('InvalidStateError', `${what}: The input data length is not a multiple of 4.`);
        if (w === 0) throw fail('IndexSizeError', `${what}: The source width is zero or not a number.`);
        if ((a.length / 4) % w) throw fail('IndexSizeError', `${what}: The input data length is not a multiple of (4 * width).`);
        h = a.length / 4 / w;
        if (c !== undefined && c >>> 0 !== h) throw fail('IndexSizeError', `${what}: The input data length is not equal to (4 * width * height).`);
        data = a;
      } else {
        w = a >>> 0;
        h = b >>> 0;
        if (!w) throw fail('IndexSizeError', `${what}: The source width is zero or not a number.`);
        if (!h) throw fail('IndexSizeError', `${what}: The source height is zero or not a number.`);
        data = pixelArray(w, h, what);
      }
      imageDataSlots.set(this, { data, width: w, height: h });
    }
    get data() { return imageDataOf(this, 'data').data; }
    get width() { return imageDataOf(this, 'width').width; }
    get height() { return imageDataOf(this, 'height').height; }
    get colorSpace() { imageDataOf(this, 'colorSpace'); return 'srgb'; }
    get pixelFormat() { imageDataOf(this, 'pixelFormat'); return 'rgba-unorm8'; }
  }
  function newImageData(w, h, what, data) {
    const img = Object.create(ImageData.prototype);
    imageDataSlots.set(img, { data: data || pixelArray(w, h, what), width: w, height: h });
    return img;
  }

  // A gradient's kind ('linear', 'radial', 'conic'), its numbers as made (x0, y0, x1, y1; x0, y0, r0, x1, y1, r1) and
  // its stops ([offset, rgba] in the order added: sorted, stably, when it paints). Filled natively (canvas2d.rs); a
  // conic one paints nothing yet.
  const gradientSlots = canvasSlots();
  class CanvasGradient {
    constructor() { throw new TypeError('Illegal constructor'); }
    addColorStop(offset, color) {
      const g = gradientSlots.get(this);
      if (!g) throw new TypeError('Illegal invocation');
      const what = "Failed to execute 'addColorStop' on 'CanvasGradient'";
      if (arguments.length < 2) throw new TypeError(`${what}: 2 arguments required, but only ${arguments.length} present.`);
      const o = +offset;
      if (!Number.isFinite(o)) throw new TypeError(`${what}: The provided double value is non-finite.`);
      if (o < 0 || o > 1) throw fail('IndexSizeError', `${what}: The provided value (${o}) is outside the range (0.0, 1.0).`);
      const c = parsedColor(String(color));
      if (!c) throw fail('SyntaxError', `${what}: The value provided ('${color}') could not be parsed as a color.`);
      g.stops.push([o, c]);
    }
  }
  changedAtHome('CanvasGradient', CanvasGradient, gradientSlots);
  function newGradient(kind, params) {
    const g = Object.create(CanvasGradient.prototype);
    gradientSlots.set(g, { kind, params, stops: [] });
    return g;
  }
  // globalCompositeOperation's values: the number canvas2d.rs takes for those it draws as they are (Op::of), 0
  // (source-over) for the others, which are kept and read back all the same.
  const OPS = { __proto__: null, 'source-over': 0, lighter: 1, copy: 2, 'destination-out': 3, multiply: 4, screen: 5,
    'source-in': 0, 'source-out': 0, 'source-atop': 0, 'destination-over': 0, 'destination-in': 0, 'destination-atop': 0, xor: 0,
    overlay: 0, darken: 0, lighten: 0, 'color-dodge': 0, 'color-burn': 0, 'hard-light': 0, 'soft-light': 0, difference: 0,
    exclusion: 0, hue: 0, saturation: 0, color: 0, luminosity: 0 };

  // ---- Paths: the commands a path is made of, recorded as numbers in user space (canvas2d.rs flatten: 0 moveTo, 1
  // lineTo, 2 closePath, 3 ellipse, 4 quadratic, 5 bezier, 6 arcTo, 7 the transform the points after it go through, 8 the
  // base a Path2D is filled through, 9 no current subpath). A context's path records its transform when it changes
  // (each transform method makes a new array); a Path2D's is its own space. Flattened and filled natively. ----
  const IDENTITY = [1, 0, 0, 1, 0, 0];
  const newPath = (m) => ({ cmds: [], m: m || null });
  const multiply = (t, m) => [t[0] * m[0] + t[2] * m[1], t[1] * m[0] + t[3] * m[1], t[0] * m[2] + t[2] * m[3], t[1] * m[2] + t[3] * m[3],
    t[0] * m[4] + t[2] * m[5] + t[4], t[1] * m[4] + t[3] * m[5] + t[5]];
  const fin = Number.isFinite;
  const finiteAll = (...v) => v.every((x) => Number.isFinite(x));
  // The path's commands from here go through `m`.
  function pathAt(p, m) {
    if (p.m !== m) {
      p.cmds.push(7, m[0], m[1], m[2], m[3], m[4], m[5]);
      p.m = m;
    }
    return p.cmds;
  }
  // A rectangle with rounded corners: radii as roundRect takes them (a number, or a list of one to four numbers or
  // {x, y} points: top-left, top-right, bottom-right, bottom-left, as CSS's border-radius), each corner an elliptic arc.
  function pathRoundRect(c, x, y, w, h, radii, what) {
    const list = radii === undefined ? [0] : typeof radii === 'object' && radii !== null && Symbol.iterator in radii ? Array.from(radii) : [radii];
    if (list.length < 1 || list.length > 4) throw new RangeError(`${what}: ${list.length} radii provided. Between one and four radii are necessary.`);
    const pt = (v) => (typeof v === 'object' && v !== null ? [+v.x || 0, +v.y || 0] : [+v, +v]);
    const rs = list.map(pt);
    if (rs.some(([a, b]) => a < 0 || b < 0)) throw new RangeError(`${what}: Radius value ${rs.find(([a, b]) => a < 0 || b < 0)[0]} is negative.`);
    const [tl, tr, br, bl] = rs.length === 1 ? [rs[0], rs[0], rs[0], rs[0]] : rs.length === 2 ? [rs[0], rs[1], rs[0], rs[1]]
      : rs.length === 3 ? [rs[0], rs[1], rs[2], rs[1]] : rs;
    // (Radii too big for the sides scaled down together, as CSS does.)
    const aw = Math.abs(w), ah = Math.abs(h);
    const k = Math.min(1, aw / (tl[0] + tr[0] || 1), aw / (bl[0] + br[0] || 1), ah / (tl[1] + bl[1] || 1), ah / (tr[1] + br[1] || 1));
    const r = [tl, tr, br, bl].map(([a, b]) => [a * k, b * k]);
    const sx = w < 0 ? -1 : 1, sy = h < 0 ? -1 : 1;
    const H = Math.PI / 2;
    c.push(0, x + sx * r[0][0], y);
    c.push(3, x + w - sx * r[1][0], y + sy * r[1][1], r[1][0], r[1][1], 0, -H, 0, 0);
    c.push(3, x + w - sx * r[2][0], y + h - sy * r[2][1], r[2][0], r[2][1], 0, 0, H, 0);
    c.push(3, x + sx * r[3][0], y + h - sy * r[3][1], r[3][0], r[3][1], 0, H, 2 * H, 0);
    c.push(3, x + sx * r[0][0], y + sy * r[0][1], r[0][0], r[0][1], 0, 2 * H, 3 * H, 0);
    c.push(2);
  }
  // The methods a context and a Path2D share (CanvasPath), on `pathFor(this)` through `transformFor(this)`.
  function canvasPathMethods(pathFor, transformFor, what) {
    const at = (self) => pathAt(pathFor(self), transformFor(self));
    return {
      closePath() { pathFor(this).cmds.push(2); },
      moveTo(x, y) { x = +x; y = +y; if (fin(x) && fin(y)) at(this).push(0, x, y); },
      lineTo(x, y) { x = +x; y = +y; if (fin(x) && fin(y)) at(this).push(1, x, y); },
      quadraticCurveTo(cx, cy, x, y) {
        cx = +cx; cy = +cy; x = +x; y = +y;
        if (fin(cx) && fin(cy) && fin(x) && fin(y)) at(this).push(4, cx, cy, x, y);
      },
      bezierCurveTo(a, b, c, d, x, y) {
        a = +a; b = +b; c = +c; d = +d; x = +x; y = +y;
        if (fin(a) && fin(b) && fin(c) && fin(d) && fin(x) && fin(y)) at(this).push(5, a, b, c, d, x, y);
      },
      arc(x, y, r, a0, a1, ccw) {
        x = +x; y = +y; r = +r; a0 = +a0; a1 = +a1;
        if (!(fin(x) && fin(y) && fin(r) && fin(a0) && fin(a1))) return;
        if (r < 0) throw fail('IndexSizeError', `Failed to execute 'arc' on '${what}': The radius provided (${r}) is negative.`);
        at(this).push(3, x, y, r, r, 0, a0, a1, ccw ? 1 : 0);
      },
      ellipse(x, y, rx, ry, rot, a0, a1, ccw) {
        x = +x; y = +y; rx = +rx; ry = +ry; rot = +rot; a0 = +a0; a1 = +a1;
        if (!(fin(x) && fin(y) && fin(rx) && fin(ry) && fin(rot) && fin(a0) && fin(a1))) return;
        if (rx < 0 || ry < 0) throw fail('IndexSizeError', `Failed to execute 'ellipse' on '${what}': The ${rx < 0 ? 'major' : 'minor'}-axis radius provided (${rx < 0 ? rx : ry}) is negative.`);
        at(this).push(3, x, y, rx, ry, rot, a0, a1, ccw ? 1 : 0);
      },
      arcTo(x1, y1, x2, y2, r) {
        x1 = +x1; y1 = +y1; x2 = +x2; y2 = +y2; r = +r;
        if (!(fin(x1) && fin(y1) && fin(x2) && fin(y2) && fin(r))) return;
        if (r < 0) throw fail('IndexSizeError', `Failed to execute 'arcTo' on '${what}': The radius provided (${r}) is negative.`);
        at(this).push(6, x1, y1, x2, y2, r);
      },
      rect(x, y, w, h) {
        x = +x; y = +y; w = +w; h = +h;
        if (fin(x) && fin(y) && fin(w) && fin(h)) at(this).push(0, x, y, 1, x + w, y, 1, x + w, y + h, 1, x, y + h, 2);
      },
      roundRect(x, y, w, h, radii) {
        x = +x; y = +y; w = +w; h = +h;
        if (fin(x) && fin(y) && fin(w) && fin(h)) pathRoundRect(at(this), x, y, w, h, radii, `Failed to execute 'roundRect' on '${what}'`);
      },
    };
  }
  // A pattern keeps whether its image may be read back: drawing with one that may not taints the bitmap. And its image:
  // { px, w, h, x, y } (px null when the bridge has no pixels of it: nothing is filled; x, y whether it repeats across,
  // down), a fillStyle that fillRect tiles from the user space's origin (the pattern's own setTransform is ignored).
  const patternClean = canvasSlots();
  const patternImages = canvasSlots();
  class CanvasPattern { setTransform() {} }
  class TextMetrics {}
  // A Path2D's subpaths, in its own space (filled through the context's transform). Made from another Path2D: a copy of
  // its subpaths; from SVG path data: its commands (0862-svg-geometry.js).
  const path2DSlots = canvasSlots();
  const path2DOf = (p) => {
    const path = path2DSlots.get(p);
    if (!path) throw new TypeError('Illegal invocation');
    return path;
  };
  class Path2D {
    constructor(from) {
      const other = from !== undefined && from !== null && typeof from === 'object' ? path2DSlots.get(from) : undefined;
      const path = newPath(IDENTITY);
      if (other) {
        path.cmds = other.cmds.slice();
        path.m = other.m;
      } else if (from !== undefined) path.cmds = pathDataCommands(from);
      path2DSlots.set(this, path);
    }
    addPath(other, transform) {
      const path = path2DOf(this);
      const add = path2DSlots.get(other);
      if (!add) throw new TypeError("Failed to execute 'addPath' on 'Path2D': parameter 1 is not of type 'Path2D'.");
      const t = transform && typeof transform === 'object'
        ? [transform.a ?? transform.m11 ?? 1, transform.b ?? transform.m12 ?? 0, transform.c ?? transform.m21 ?? 0, transform.d ?? transform.m22 ?? 1, transform.e ?? transform.m41 ?? 0, transform.f ?? transform.m42 ?? 0]
        : IDENTITY;
      // (The other's commands through t: its own transforms after t; then this path's own again.)
      const c = path.cmds, from = add.cmds;
      c.push(9, 7, ...t);
      for (let i = 0; i < from.length;) {
        const code = from[i];
        const n = code === 0 || code === 1 ? 2 : code === 2 || code === 9 ? 0 : code === 3 ? 8 : code === 4 ? 4 : code === 6 ? 5 : 6;
        if (code === 7) c.push(7, ...multiply(t, from.slice(i + 1, i + 7)));
        else for (let k = 0; k <= n; k++) c.push(from[i + k]);
        i += 1 + n;
      }
      const m = path.m || IDENTITY;
      c.push(9, 7, m[0], m[1], m[2], m[3], m[4], m[5]);
    }
  }
  {
    const methods = canvasPathMethods(path2DOf, () => IDENTITY, 'Path2D');
    for (const k of Object.keys(methods)) {
      Object.defineProperty(Path2D.prototype, k, { value: methods[k], writable: true, enumerable: true, configurable: true });
    }
    changedAtHome('Path2D', Path2D, path2DSlots);
  }
  // The canvas's colours, read by the page's own colour reader (canvas2d.rs: `color`): each text once. Its bytes with
  // its alpha, and `css` as a browser gives it back: #rrggbb, or rgba() when it is not opaque; the functions of CSS Color
  // 4 as they were written.
  const canvasColors = new Map();
  function parsedColor(text) {
    let c = canvasColors.get(text);
    if (c !== undefined) return c;
    const v = N.cssColor(text);
    if (v === -2) return parsedColor('#000000');
    c = null;
    if (v >= 0) {
      const a = v % 256, b = Math.floor(v / 256) % 256, g = Math.floor(v / 65536) % 256, r = Math.floor(v / 16777216);
      c = [r, g, b, a];
      const two = Math.round(a / 2.55) / 100, alpha = Math.round(two * 255) === a ? two : Math.round(a / 0.255) / 1000;
      if (/^\s*(?:lab|lch|oklab|oklch|color|color-mix)\(/i.test(text)) c.css = text.trim();
      else c.css = a === 255 ? `#${((r << 16) | (g << 8) | b).toString(16).padStart(6, '0')}` : `rgba(${r}, ${g}, ${b}, ${alpha})`;
    }
    if (canvasColors.size >= 512) canvasColors.clear();
    if (text.length <= 256) canvasColors.set(text, c);
    return c;
  }
  const canvasColor = (text) => (typeof text === 'string' && parsedColor(text)) || [0, 0, 0, 255];

  // ---- Bitmaps. A context's slots: its canvas (an element's wrapper, or an OffscreenCanvas's record), its drawing
  // state, its bitmap (px, w, h: made again, cleared, when the canvas's size changed; null when the canvas has no pixels:
  // a side of 0, past the bound, or memory refused) and whether it may be read back (clean). ----
  const contexts = canvasSlots();
  const elementContexts = canvasSlots(); // canvas element wrapper -> its 2D context
  const placeholders = canvasSlots(); // canvas element wrapper -> the record of the OffscreenCanvas it shows
  // The contexts drawn into since the host was last given their pixels.
  const dirtyCanvases = new Set();
  canvasHome.drawn = dirtyCanvases;
  const ctxSlots = (ctx) => {
    const s = contexts.get(ctx);
    // (a WebGL context's slots, `gl`, are its canvas's only: none of the 2D context's methods takes one)
    if (!s || s.gl) throw new TypeError('Illegal invocation');
    return s;
  };
  function canvasSize(element) {
    const id = element[ID];
    const w = parseNonNegative(getA(id, 'width') ?? '');
    const h = parseNonNegative(getA(id, 'height') ?? '');
    return [w === null ? 300 : w, h === null ? 150 : h];
  }
  const canvasSizeOf = (s) => (s.offscreen ? [s.offscreen.width, s.offscreen.height] : canvasSize(s.element));
  const defaultState = () => ({ fillStyle: '#000000', strokeStyle: '#000000', globalAlpha: 1, globalCompositeOperation: 'source-over', lineWidth: 1,
    lineCap: 'butt', lineJoin: 'miter', miterLimit: 10, lineDashOffset: 0, dash: [], font: '10px sans-serif', textAlign: 'start',
    textBaseline: 'alphabetic', direction: 'inherit', imageSmoothingEnabled: true, imageSmoothingQuality: 'low', shadowBlur: 0,
    shadowColor: 'rgba(0, 0, 0, 0)', shadowOffsetX: 0, shadowOffsetY: 0, filter: 'none', letterSpacing: '0px', fontKerning: 'auto',
    m: [1, 0, 0, 1, 0, 0], clip: null });
  // (Read or reset by another realm's function: made by its own, as changedAtHome says.)
  function bitmapOf(s) {
    // A WebGL context's: its drawing buffer now (src/webgl.js), at the canvas's size.
    if (s.gl) return s.gl.snapshot();
    if (s.home !== canvasHome) return s.home.bitmapOf(s);
    const [w, h] = canvasSizeOf(s);
    if (s.w === w && s.h === h && s.made) return s.px;
    s.px = null;
    s.w = w;
    s.h = h;
    s.made = true;
    if (!w || !h || w > CANVAS_MAX_SIDE || h > CANVAS_MAX_SIDE || w * h > CANVAS_MAX_AREA) return null;
    try {
      s.px = newPixels(w * h * 4);
    } catch {
      return (s.px = null);
    }
    // An opaque context starts opaque black.
    if (!s.alpha) {
      if (LITTLE_ENDIAN) fillWords(pixelWords(s.px), 0xFF000000, 0, w * h);
      else for (let i = 3; i < w * h * 4; i += 4) s.px[i] = 255;
    }
    return s.px;
  }
  // The bitmap reset (its size set again): cleared, the drawing state back to its defaults; a tainted one stays so.
  // (On purpose: Chromium calls a canvas clean again once it is reset. Here a page's own code may run while a picture is
  // drawn, between the taint and the copy, and would reset the canvas there: foreign_answers.rs, 'a canvas reset...'.)
  function resetContext(s) {
    if (s.gl) { s.gl.resize(); return; }
    if (s.home !== canvasHome) { s.home.resetContext(s); return; }
    s.made = false;
    s.px = null;
    s.state = defaultState();
    s.stack = [];
    s.path = null;
    s.clips = null;
  }
  canvasHome.bitmapOf = bitmapOf;
  canvasHome.resetContext = resetContext;
  function makeContext(proto, element, offscreen, options) {
    const ctx = Object.create(proto);
    const alpha = !(options && typeof options === 'object' && 'alpha' in options) || !!options.alpha;
    contexts.set(ctx, newSlots(element, offscreen, alpha, defaultState(), false));
    return ctx;
  }
  const newSlots = (element, offscreen, alpha, state, made) => ({ __proto__: null, home: canvasHome, element, offscreen, alpha, state, stack: [],
    path: null, clips: null, gl: null, px: null, w: 0, h: 0, made, clean: true });
  // The element a context's pixels show in (its canvas, or the placeholder of its OffscreenCanvas), or null.
  function shownBy(s) {
    if (s.element) return placeholders.has(s.element) ? null : s.element;
    return s.offscreen && s.offscreen.placeholder ? s.offscreen.placeholder : null;
  }
  // What the host is given at the end of a call: each bitmap drawn into, and the element it shows in. The bitmap of an
  // OffscreenCanvas whose placeholder element is another realm's (it was transferred here: 0865-workers.js) is sent to
  // that realm instead, as a frame (postFrame): its size, its pixels (copied natively) and whether it may be read back,
  // from this realm's own slots. (A worker's realm takes them after each turn of its event loop.) A frame ports.rs refuses
  // (past the 64 MiB a world's messages may wait in, a pixel byte of 128 or more counting two) is lost, and the console
  // says so (the check of lily/wasm-canvas, N4): the canvas element keeps showing the frame before. (Each given to `show`,
  // null for nobody: a list of them would go through the page's Array.prototype.)
  const takeCanvases = (show) => {
    // WebGL's contexts drawn into give their pixels to their slots first (cleared after a frame, as a browser's are once
    // composited, unless preserveDrawingBuffer): a frame ran since the last time when 07-window.js's lastFrame moved.
    if (webglApi) {
      const ended = lastFrame !== webglFrame;
      webglFrame = lastFrame;
      webglApi.flush(ended);
    }
    for (const ctx of dirtyCanvases) {
      const s = contexts.get(ctx);
      if (!s || !s.px) continue;
      if (s.offscreen && s.offscreen.placeholderPort) {
        try { postFrame(s.offscreen.placeholderPort, s.w, s.h, s.clean === true, s.px); } catch (e) {
          const why = hostStringOf(e && e.message);
          hostCall('console', '[' + hostStringify('warn') + ',' + hostStringify(`An OffscreenCanvas's frame of ${s.w} x ${s.h} pixels was not shown in its canvas element: ${why}`) + ']');
        }
        continue;
      }
      const element = shownBy(s);
      if (element && show !== null) show(element, s.px, s.w, s.h);
    }
    dirtyCanvases.clear();
  };
  // A canvas put in the page: what it has is given to the host with what the call draws.
  function canvasPutIn(element) {
    const record = placeholders.get(element);
    const ctx = record ? record.context : elementContexts.get(element);
    if (!ctx) return;
    const s = contexts.get(ctx);
    if (s && s.gl) s.gl.seen();
    changed(ctx);
  }
  // A frame of an OffscreenCanvas drawn in another realm, for the canvas element of this realm it shows in (`record`,
  // the placeholder's: 0865-workers.js checked its size and pixels): the placeholder's bitmap from now on, which the host
  // is given and toDataURL, toBlob and drawImage read. Tainted once a frame is.
  function showFrame(record, w, h, clean, px) {
    if (!record.context) record.context = makeContext(OffscreenCanvasRenderingContext2D.prototype, null, record, null);
    const s = contexts.get(record.context);
    record.width = w;
    record.height = h;
    s.px = px;
    s.w = w;
    s.h = h;
    s.made = true;
    if (!clean) s.clean = false;
    changed(record.context);
  }
  // (By another realm's function: its own realm shows it.)
  function changed(ctx) {
    if (dirtyCanvases.has(ctx)) return;
    const other = canvasRealms && canvasRealms.several() && !contexts.own(ctx) ? contexts.get(ctx) : undefined;
    (other ? other.home.drawn : dirtyCanvases).add(ctx);
  }

  // ---- WebGL (src/webgl.js, compiled natively the first time a page asks for a context or reaches one of its
  // interfaces: __dom.webglSetup; null when the bridge was built without it, or by a QuickJS that cannot read views).
  // Its contexts' slots are a canvas's as a 2D context's are ({ element, gl, px, w, h, clean, alpha }), `gl` the
  // context's own (snapshot, resize, version): the pixels the host shows and toDataURL, drawImage and texImage2D read. ----
  let webglApi;
  let webglFrame = 0;
  const WEBGL_GLOBALS = ['WebGLRenderingContext', 'WebGL2RenderingContext', 'WebGLObject', 'WebGLBuffer', 'WebGLTexture',
    'WebGLRenderbuffer', 'WebGLFramebuffer', 'WebGLProgram', 'WebGLShader', 'WebGLVertexArrayObject', 'WebGLSampler', 'WebGLQuery',
    'WebGLTransformFeedback', 'WebGLSync', 'WebGLUniformLocation', 'WebGLActiveInfo', 'WebGLShaderPrecisionFormat', 'WebGLContextEvent'];
  const webglLazy = new Map();
  function webgl() {
    if (webglApi !== undefined) return webglApi;
    webglApi = null;
    const setup = typeof N.webglSetup === 'function' && typeof N.webgl === 'function' ? N.webglSetup() : null;
    if (typeof setup === 'function') {
      try {
        webglApi = setup({
          native: N.webgl, fail, changed, imageSource, svgAtItsSize, sizeOf: canvasSizeOf, inPage: (e) => isConnected(idOf(e)), queueTask, fireEvent, Event, eventInterface,
          imageDataOf: (v) => { const d = imageDataSlots.get(v); return d ? { __proto__: null, px: d.data, w: d.width, h: d.height } : null; },
          isBitmap: (o) => bitmapSlots.has(o),
        });
      } catch (e) {
        webglApi = null;
        hostCall('console', '[' + hostStringify('warn') + ',' + hostStringify(`WebGL is not available: ${hostStringOf(e && e.message)}`) + ']');
      }
    }
    // Its interfaces from now on (data properties, as Web IDL's), or none when there is no WebGL here.
    for (const name of WEBGL_GLOBALS) {
      const d = Object.getOwnPropertyDescriptor(G, name);
      if (!d || d.get !== webglLazy.get(name)) continue;
      if (webglApi) Object.defineProperty(G, name, { value: webglApi.globals[name], writable: true, configurable: true, enumerable: false });
      else delete G[name];
    }
    return webglApi;
  }
  for (const name of WEBGL_GLOBALS) {
    const get = () => { webgl(); return G[name]; };
    webglLazy.set(name, get);
    Object.defineProperty(G, name, {
      get, set(value) { Object.defineProperty(G, name, { value, writable: true, configurable: true, enumerable: false }); },
      configurable: true, enumerable: false,
    });
  }
  // A canvas element's WebGL context of `version`: its own if it has one of it, null if it has another, else made (null
  // when none can be: a webglcontextcreationerror at the canvas then, and the canvas may still take another kind).
  function webglContext(element, version, options) {
    const existing = elementContexts.get(element);
    if (existing) {
      const s = contexts.get(existing);
      return s && s.gl && s.gl.version === version ? existing : null;
    }
    const api = webgl();
    if (!api) return null;
    const s = newSlots(element, null, true, null, true);
    const gl = api.create(s, element, version, options);
    if (!gl) return null;
    contexts.set(gl, s);
    elementContexts.set(element, gl);
    return gl;
  }

  // An OffscreenCanvas's WebGL context of `version` (`r` its record), as a canvas element's is: its events go to the
  // OffscreenCanvas; its frames to its placeholder element when it has one (takeCanvases).
  function offscreenWebgl(o, r, version, options) {
    if (r.context) {
      const s = contexts.get(r.context);
      return s && s.gl && s.gl.version === version ? r.context : null;
    }
    const api = webgl();
    if (!api) return null;
    const s = newSlots(null, r, true, null, true);
    const gl = api.create(s, o, version, options);
    if (!gl) return null;
    contexts.set(gl, s);
    r.context = gl;
    return gl;
  }

  // (A picture is not drawn while another is: only a page that replaced a built-in the drawing calls gets here.)
  const busyDrawing = (what) => fail('InvalidStateError', `${what}: Another image is being drawn.`);
  // Straight-alpha source-over of one pixel.
  function blend(px, i, r, g, b, a) {
    if (a <= 0) return;
    if (a >= 1) { px[i] = r; px[i + 1] = g; px[i + 2] = b; px[i + 3] = 255; return; }
    const da = px[i + 3] / 255;
    const oa = a + da * (1 - a);
    const k = da * (1 - a);
    px[i] = (r * a + px[i] * k) / oa;
    px[i + 1] = (g * a + px[i + 1] * k) / oa;
    px[i + 2] = (b * a + px[i + 2] * k) / oa;
    px[i + 3] = oa * 255;
  }
  // The device pixels whose centres fall in the user-space rectangle (x, y, w, h) through the transform m, each given
  // to visit(i, ux, uy) with its place in the rectangle's own space.
  function eachPixel(s, x, y, w, h, visit) {
    const [a, b, c, d, e, f] = s.state.m;
    const det = a * d - b * c;
    if (!det || !Number.isFinite(det)) return;
    const corners = [[x, y], [x + w, y], [x, y + h], [x + w, y + h]].map(([u, v]) => [a * u + c * v + e, b * u + d * v + f]);
    const x0 = Math.max(0, Math.floor(Math.min(...corners.map((p) => p[0])))), x1 = Math.min(s.w, Math.ceil(Math.max(...corners.map((p) => p[0]))));
    const y0 = Math.max(0, Math.floor(Math.min(...corners.map((p) => p[1])))), y1 = Math.min(s.h, Math.ceil(Math.max(...corners.map((p) => p[1]))));
    if (!(x1 > x0 && y1 > y0)) return;
    const ia = d / det, ib = -b / det, ic = -c / det, id = a / det;
    for (let Y = y0; Y < y1; Y++) {
      for (let X = x0; X < x1; X++) {
        const px = X + 0.5 - e, py = Y + 0.5 - f;
        const ux = ia * px + ic * py, uy = ib * px + id * py;
        if (ux < x || ux >= x + w || uy < y || uy >= y + h) continue;
        visit((Y * s.w + X) * 4, ux - x, uy - y);
      }
    }
  }
  // The device pixels whose centres fall in the user-space rectangle when the transform neither rotates nor skews:
  // [x0, x1, y0, y1], clipped to the bitmap; null for any other transform (eachPixel then).
  function axisRect(s, x, y, w, h) {
    const [a, b, c, d, e, f] = s.state.m;
    if (b !== 0 || c !== 0) return null;
    let X0 = a * x + e, X1 = a * (x + w) + e, Y0 = d * y + f, Y1 = d * (y + h) + f;
    if (X0 > X1) [X0, X1] = [X1, X0];
    if (Y0 > Y1) [Y0, Y1] = [Y1, Y0];
    return [Math.max(0, Math.ceil(X0 - 0.5)), Math.min(s.w, Math.ceil(X1 - 0.5)), Math.max(0, Math.ceil(Y0 - 0.5)), Math.min(s.h, Math.ceil(Y1 - 0.5))];
  }
  const normRect = (x, y, w, h) => [w < 0 ? x + w : x, h < 0 ? y + h : y, Math.abs(w), Math.abs(h)];
  function fillRectangle(s, x, y, w, h, rgba) {
    const px = bitmapOf(s);
    if (!px) return;
    [x, y, w, h] = normRect(x, y, w, h);
    // (Within a clip: natively, which knows it. A clear takes out what is there, or puts an opaque canvas's black back.)
    if (s.state.clip) {
      const paint = rgba ? [0, s.state.globalAlpha, 0, 0, rgba[0], rgba[1], rgba[2], rgba[3] / 255] : [s.alpha ? OPS['destination-out'] : 0, 1, 0, 0, 0, 0, 0, 1];
      const m = s.state.m, path = [7, m[0], m[1], m[2], m[3], m[4], m[5], 0, x, y, 1, x + w, y, 1, x + w, y + h, 1, x, y + h, 2];
      N.canvasFill(px, s.w, new Float64Array(path), new Float64Array(paint), s.state.clip);
      return;
    }
    const alpha = rgba ? (rgba[3] / 255) * s.state.globalAlpha : 0;
    const r = axisRect(s, x, y, w, h);
    if (r) {
      const [x0, x1, y0, y1] = r;
      if (x1 <= x0 || y1 <= y0) return;
      if (LITTLE_ENDIAN && (!rgba || alpha >= 1)) {
        const word = !rgba ? (s.alpha ? 0 : 0xFF000000) : (0xFF000000 | (rgba[2] << 16) | (rgba[1] << 8) | rgba[0]) >>> 0;
        const px32 = pixelWords(px);
        if (x0 === 0 && x1 === s.w) { fillWords(px32, word, y0 * s.w, y1 * s.w); return; }
        for (let y = y0; y < y1; y++) fillWords(px32, word, y * s.w + x0, y * s.w + x1);
        return;
      }
      for (let y = y0; y < y1; y++) {
        for (let i = (y * s.w + x0) * 4, end = (y * s.w + x1) * 4; i < end; i += 4) {
          if (!rgba) { px[i] = px[i + 1] = px[i + 2] = 0; px[i + 3] = s.alpha ? 0 : 255; } else blend(px, i, rgba[0], rgba[1], rgba[2], alpha);
        }
      }
      return;
    }
    eachPixel(s, x, y, w, h, (i) => {
      if (!rgba) { px[i] = px[i + 1] = px[i + 2] = 0; px[i + 3] = s.alpha ? 0 : 255; return; }
      blend(px, i, rgba[0], rgba[1], rgba[2], alpha);
    });
  }

  // The rectangle filled with a pattern: each device pixel the image's pixel under it in user space, the image tiled
  // from the origin across and down as it repeats (nearest pixel). (Whose the image is, is said again here: the page's
  // Array.prototype.pop may restore a state it made, with a pattern no `fillStyle` was given.)
  function fillPattern(s, x, y, w, h, p) {
    if (drawing.now) throw busyDrawing("Failed to execute 'fillRect' on 'CanvasRenderingContext2D'");
    if (!p.clean) s.clean = false;
    const px = bitmapOf(s);
    if (!px || !p.px) return;
    [x, y, w, h] = normRect(x, y, w, h);
    const spx = p.px, galpha = s.state.globalAlpha, clip = s.state.clip;
    eachPixel(s, x, y, w, h, (i, u, v) => {
      let sx = Math.floor(x + u), sy = Math.floor(y + v);
      if (p.x) sx = ((sx % p.w) + p.w) % p.w; else if (sx < 0 || sx >= p.w) return;
      if (p.y) sy = ((sy % p.h) + p.h) % p.h; else if (sy < 0 || sy >= p.h) return;
      const k = (sy * p.w + sx) * 4;
      blend(px, i, spx[k], spx[k + 1], spx[k + 2], (spx[k + 3] / 255) * galpha * (clip ? clip[i / 4] / 255 : 1));
    });
  }

  // What canvas2d.rs fills with: the operator, globalAlpha, the rule (set by the caller), then the paint (a colour, or a
  // gradient with the transform it is used through and its stops sorted); null for a paint it does not fill (a pattern,
  // a conic gradient).
  function paintSpec(s, style) {
    const head = [OPS[s.state.globalCompositeOperation] ?? 0, s.state.globalAlpha, 0];
    if (typeof style === 'string') {
      const c = canvasColor(style);
      return head.concat([0, c[0], c[1], c[2], c[3] / 255]);
    }
    const g = style !== null && typeof style === 'object' ? gradientSlots.get(style) : undefined;
    if (!g || g.kind === 'conic') return null;
    const stops = g.stops.slice().sort((a, b) => a[0] - b[0]);
    const out = head.concat([g.kind === 'linear' ? 1 : 2], s.state.m, g.params, [stops.length]);
    for (const [o, c] of stops) out.push(o, c[0], c[1], c[2], c[3] / 255);
    return out;
  }
  const nativeCanvas = () => typeof N.canvasFill === 'function' && typeof N.canvasImage === 'function';
  // A path's commands (canvas2d.rs flatten) filled natively with a paint, by `rule` ('nonzero', 'evenodd').
  function fillPath(s, cmds, rule, style) {
    const px = bitmapOf(s);
    if (!px || !nativeCanvas()) return;
    const spec = paintSpec(s, style);
    if (!spec) return;
    spec[2] = rule === 'evenodd' ? 1 : 0;
    N.canvasFill(px, s.w, new Float64Array(cmds), new Float64Array(spec), s.state.clip);
  }
  // The clip (HTML §4.12.5.1.10): `state.clip`, how much of each pixel drawing may change, a byte a pixel (null: all of
  // each), filled natively from the path within the clip there was. Never changed once made: save() keeps it as it is.
  // The last two are kept for the same path again: an animation clips to the same shape each frame.
  function clipTo(s, cmds, rule) {
    if (!bitmapOf(s) || !nativeCanvas()) return;
    const st = s.state, clips = s.clips || (s.clips = []);
    const same = (c) => c.within === st.clip && c.rule === rule && c.cmds.length === cmds.length && c.cmds.every((v, i) => v === cmds[i]);
    let found = clips.find(same);
    if (!found) {
      let mask;
      try { mask = newPixels(s.w * s.h); } catch { return; } // (pixels: none of the canvas's, only what a path covers)
      N.canvasFill(mask, s.w, new Float64Array(cmds), new Float64Array([COVER, 1, rule === 'evenodd' ? 1 : 0, 0, 0, 0, 0, 1]), st.clip);
      found = { __proto__: null, within: st.clip, rule, cmds: cmds.slice(), mask };
      if (clips.length > 1) clips.shift();
      clips.push(found);
    }
    st.clip = found.mask;
  }
  // Whether the point (in the bitmap's pixels, through no transform) is in the path the commands make, through `m` first:
  // the path drawn on one pixel, a 64th of the bitmap's wide, about the point.
  function pointIn(x, y, m, cmds, rule, stroke) {
    if (!cmds.length || !fin(x) || !fin(y) || !nativeCanvas()) return false;
    const near = multiply([64, 0, 0, 64, 0.5 - 64 * x, 0.5 - 64 * y], m);
    let path = [8, near[0], near[1], near[2], near[3], near[4], near[5]].concat(cmds);
    if (stroke) path = strokeOf(stroke, multiply([64, 0, 0, 64, 0.5 - 64 * x, 0.5 - 64 * y], stroke.m)).concat(path);
    const hit = newPixels(1); // (pixels: none of the canvas's, only what a path covers)
    N.canvasFill(hit, 1, new Float64Array(path), new Float64Array([COVER, 1, rule === 'evenodd' ? 1 : 0, 0, 0, 0, 0, 1]), null);
    return hit[0] > 127;
  }
  // A path's commands stroked with the stroke style: canvas2d.rs makes the outline of the line (its width, caps, joins,
  // miter limit and dashes, in the user space of the transform now: the STROKE header) and fills it nonzero.
  const COVER = 6; // (canvas2d.rs: Op::Cover)
  // The Path2D given to a method (null: none, the context's own path) and the rule after it.
  function pathAndRule(a, b, method) {
    const what = `Failed to execute '${method}' on 'CanvasRenderingContext2D'`;
    const given = a !== null && typeof a === 'object' ? path2DSlots.get(a) : undefined;
    if (a !== undefined && typeof a === 'object' && !given) throw new TypeError(`${what}: parameter 1 is not of type 'Path2D'.`);
    const rule = String(given || a === undefined ? (b ?? 'nonzero') : a);
    if (rule !== 'nonzero' && rule !== 'evenodd') throw new TypeError(`${what}: The provided value '${rule}' is not a valid enum value of type CanvasFillRule.`);
    return [given || null, rule];
  }
  const LINE_CAPS = { butt: 0, round: 1, square: 2 }, LINE_JOINS = { miter: 0, round: 1, bevel: 2 };
  const strokeOf = (st, m) => [10, st.lineWidth, LINE_CAPS[st.lineCap] ?? 0, LINE_JOINS[st.lineJoin] ?? 0, st.miterLimit, m[0], m[1], m[2], m[3], m[4], m[5],
    st.lineDashOffset, st.dash.length].concat(st.dash);
  function strokePath(s, cmds) {
    const st = s.state;
    if (!cmds.length || !(st.lineWidth > 0)) return;
    fillPath(s, strokeOf(st, st.m).concat(cmds), 'nonzero', st.strokeStyle);
  }

  // ---- Text: the context's `font` (CSS's font shorthand, read as a browser reads it for a canvas: its size made
  // pixels, the line height dropped), each run's glyphs set and outlined by the system's text engine (__dom.canvasText,
  // src/canvas_text.rs: Core Text on macOS), then filled or stroked as a path, at the text's alignment and baseline as
  // Chromium puts them. Where the system gives none: measured by an estimate, not drawn. ----
  const FONT_KEYWORD_SIZES = { 'xx-small': 9, 'x-small': 10, small: 13, medium: 16, large: 18, 'x-large': 24, 'xx-large': 32, 'xxx-large': 48 };
  const FONT_UNITS = { px: 1, pt: 4 / 3, pc: 16, in: 96, cm: 96 / 2.54, mm: 96 / 25.4, q: 96 / 101.6 };
  const FONT_STRETCHES = new Set(['ultra-condensed', 'extra-condensed', 'condensed', 'semi-condensed', 'semi-expanded', 'expanded',
    'extra-expanded', 'ultra-expanded']);
  const FONT_SIZE = /^(?:[+]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?(?:px|pt|pc|in|cm|mm|q|em|rem|ex|ch|%)|xx-small|x-small|small|medium|large|x-large|xx-large|xxx-large|larger|smaller)$/i;
  const FONT_FAMILY = /\s*(?:"([^"]*)"|'([^']*)'|(-?[_a-zA-Z\u00a0-\uffff][-\w\u00a0-\uffff]*(?:\s+-?[_a-zA-Z\u00a0-\uffff][-\w\u00a0-\uffff]*)*))\s*(,|$)/y;
  // A font for the canvas: { css (as the attribute gives it back), size, weight, italic, families }, or null when CSS
  // would not take it (the attribute then unchanged). `em`: the size relative ones are of.
  function parseFont(v, em) {
    const text = String(v).trim();
    if (text.length > 1024) return null;
    const words = [];
    let i = 0;
    // (the words before the size, the size, an optional /line-height, then the families)
    const re = /\S+/y;
    let size = null, rest = null;
    while (i < text.length) {
      while (i < text.length && /\s/.test(text[i])) i++;
      re.lastIndex = i;
      const w = re.exec(text);
      if (!w) return null;
      const slash = w[0].indexOf('/');
      const head = slash >= 0 ? w[0].slice(0, slash) : w[0];
      if (FONT_SIZE.test(head)) {
        size = head.toLowerCase();
        i += w[0].length;
        if (slash < 0) {
          const after = /^\s*\/\s*\S+/.exec(text.slice(i));
          if (after) i += after[0].length;
        } else if (slash === w[0].length - 1) {
          const after = /^\s*\S+/.exec(text.slice(i));
          if (!after) return null;
          i += after[0].length;
        }
        rest = text.slice(i);
        break;
      }
      words.push(w[0].toLowerCase());
      i += w[0].length;
      if (words.length > 4) return null;
    }
    if (size === null || !rest || !rest.trim()) return null;
    let style = '', variant = '', weight = 0, stretch = '';
    for (const k of words) {
      if (k === 'normal') continue;
      if ((k === 'italic' || k === 'oblique') && !style) style = k;
      else if (k === 'small-caps' && !variant) variant = k;
      else if (!weight && (k === 'bold' || k === 'bolder')) weight = 700;
      else if (!weight && k === 'lighter') weight = 100;
      else if (!weight && /^\d+(?:\.\d+)?$/.test(k) && +k >= 1 && +k <= 1000) weight = +k;
      else if (!stretch && FONT_STRETCHES.has(k)) stretch = k;
      else return null;
    }
    weight = weight || 400;
    let points;
    if (size in FONT_KEYWORD_SIZES) points = FONT_KEYWORD_SIZES[size];
    else if (size === 'larger') points = em * 1.2;
    else if (size === 'smaller') points = em / 1.2;
    else {
      const unit = /[a-z%]+$/.exec(size)[0], n = parseFloat(size);
      points = unit === 'em' || unit === 'rem' ? n * em : unit === '%' ? (n * em) / 100 : unit === 'ex' || unit === 'ch' ? (n * em) / 2 : n * FONT_UNITS[unit];
    }
    if (!Number.isFinite(points) || points < 0) return null;
    const families = [];
    FONT_FAMILY.lastIndex = 0;
    rest = rest.trim();
    while (FONT_FAMILY.lastIndex < rest.length) {
      const f = FONT_FAMILY.exec(rest);
      if (!f) return null;
      const name = f[1] ?? f[2] ?? f[3].replace(/\s+/g, ' ');
      const quoted = f[3] === undefined;
      if (!quoted && /^(inherit|initial|unset|revert|default)$/i.test(name)) return null;
      if (f[4] === ',' && FONT_FAMILY.lastIndex >= rest.length) return null;
      if (!/[,\0]/.test(name) && name) families.push(name);
      if (f[4] === '') break;
    }
    if (!families.length) return null;
    // (as Chromium gives it back: italic, bold or the weight, small-caps, the size in pixels, the families)
    const n = (x) => String(+x.toPrecision(6));
    // (oblique is drawn and given back as italic, as Chromium does)
    const css = (style ? 'italic ' : '') + (weight === 700 ? 'bold ' : weight !== 400 ? n(Math.round(weight)) + ' ' : '') +
      (variant ? 'small-caps ' : '') + n(points) + 'px ' + families.map((f) => (/\s/.test(f) ? '"' + f + '"' : f)).join(', ');
    return { css, size: points, weight, italic: !!style, families };
  }
  // (what em and % are of: a canvas element in the document, the medium size it inherits; else, as Chromium, the
  // default font's 10px)
  const fontEm = (s) => (s.element && s.element.isConnected ? 16 : 10);
  function fontOf(s) {
    const st = s.state;
    if (!st.fontInfo || st.fontInfo.css !== st.font) st.fontInfo = parseFont(st.font, fontEm(s)) || parseFont('10px sans-serif', 10);
    return st.fontInfo;
  }
  // __dom.canvasText's answer for the text in the font (the metrics, then the outline when `outline`), or null.
  const TEXT_OUT_MAX = 1 << 20;
  let textOut = null;
  const textMetricsCache = new Map(); // font + NUL + text -> the metrics
  function canvasText(f, text, outline) {
    if (typeof N.canvasText !== 'function' || f.size === 0) return null;
    const spec = f.families.join(',') + '\0' + f.weight + '\0' + (f.italic ? 1 : 0) + '\0' + f.size + '\0' + text;
    if (!outline) {
      const known = textMetricsCache.get(spec);
      if (known) return known;
    }
    if (!textOut) textOut = new Float64Array(4096);
    let n = N.canvasText(spec, outline ? 1 : 0, textOut);
    if (n < 0 && -n <= TEXT_OUT_MAX) {
      try { textOut = new Float64Array(-n); } catch { textOut = null; return null; }
      n = N.canvasText(spec, outline ? 1 : 0, textOut);
    }
    if (!(n > 0)) return null;
    const r = Array.from(textOut.subarray(0, n));
    if (textOut.length > 65536) textOut = null; // (a big one not kept)
    if (!outline) {
      if (textMetricsCache.size >= 1024) textMetricsCache.clear();
      textMetricsCache.set(spec, r);
    }
    return r;
  }
  // The text's metrics: [width, ink left, ink right, ink ascent, ink descent, font ascent, font descent, em ascent, em
  // descent] (canvas_text.rs), estimated where the system gives none.
  function textMeasures(f, text, outline) {
    const r = canvasText(f, text, outline);
    if (r) return r;
    const size = f.size, width = text.length * size * 0.55;
    return [width, 0, width, size * 0.7, 0, size * 0.9, size * 0.25, size * 0.8, size * 0.2];
  }
  // Where the alphabetic baseline is below the y given, for each textBaseline (Chromium's TextMetrics::GetFontBaseline).
  function textBaselineOf(b, r) {
    const fa = r[5], fd = r[6], ta = r[7], td = r[8];
    switch (b) {
      case 'top': return ta;
      case 'hanging': return fa * 0.8;
      case 'middle': return (ta - td) / 2;
      case 'ideographic': return -fd;
      case 'bottom': return -td;
      default: return 0;
    }
  }
  // The share of the width the text starts left of its x, for textAlign and direction.
  function textAlignOf(st) {
    const rtl = st.direction === 'rtl', a = st.textAlign;
    return a === 'center' ? 0.5 : a === 'right' || (a === 'start' && rtl) || (a === 'end' && !rtl) ? 1 : 0;
  }
  const canvasTextOf = (text) => String(text).replace(/[\t\n\f\r]/g, ' ');
  // fillText and strokeText: the text's outline through the transform, from its x and y as aligned.
  function drawText(ctx, text, x, y, maxWidth, stroke, args) {
    const s = ctxSlots(ctx);
    if (args < 3) throw new TypeError(`Failed to execute '${stroke ? 'strokeText' : 'fillText'}' on 'CanvasRenderingContext2D': 3 arguments required, but only ${args} present.`);
    text = canvasTextOf(text);
    x = +x; y = +y;
    if (!fin(x) || !fin(y) || !text) return;
    const hasMax = maxWidth !== undefined;
    if (hasMax) {
      maxWidth = +maxWidth;
      if (!fin(maxWidth) || maxWidth <= 0) return;
    }
    const f = fontOf(s);
    const r = canvasText(f, text, true);
    if (!r || r.length <= 9) return;
    const width = r[0];
    const st = s.state;
    const k = hasMax && maxWidth < width ? maxWidth / width : 1;
    const local = [k, 0, 0, 1, x - textAlignOf(st) * width * k, y + textBaselineOf(st.textBaseline, r)];
    const m = multiply(st.m, local);
    const cmds = [7, m[0], m[1], m[2], m[3], m[4], m[5]].concat(r.slice(9));
    if (stroke) strokePath(s, cmds);
    else fillPath(s, cmds, 'nonzero', st.fillStyle);
    changed(ctx);
  }

  // Whether an image at this address may be read back once drawn (03-html.js's readableByPage: data: URLs and the page's
  // own origin); another origin taints, with or without CORS (the host does not say whether an image's CORS check passed,
  // so none is taken as passed).
  function urlOriginClean(raw, id) {
    if (raw === null || raw === undefined || String(raw).trim() === '') return true;
    const url = addressIn(N.owner(id), String(raw));
    return url === null || readableByPage(url);
  }
  const srcsetURLs = (v) => (v === null ? [] : String(v).split(',').map((c) => c.trim().split(/\s+/)[0]).filter(Boolean));
  // An image's pixels for a canvas (03-html.js keeps its record: imageResources), as Chromium draws them (turned by its
  // EXIF orientation, alpha rounded as Skia's premultiplied pixels give it back: src/image, decode.rs): decoded natively
  // the first time a canvas draws it, into an array of the world's own (counted against its memory, which a native
  // buffer would not be), then kept by the image's URL in `decodedImages`, never by an img's id (another img of that URL
  // draws them too; a freed node's id is given to another), the last drawn last, while they fit a budget: a quarter of
  // the room the world has left (__dom.imageRoom) counting what the cache holds, at most 32 MiB (32 MiB too where the
  // world tells no room: no limit, QuickJS). The image drawn is kept even alone past it. Memory refused: the cache is let
  // go and the array asked for once more; refused again, the image draws nothing, and the console says so once. The
  // entries are reached through Map methods taken as the DOM starts (a page replacing Map.prototype.get is not handed an
  // image's pixels, which may be another origin's).
  const cacheGet = Map.prototype.get, cacheSet = Map.prototype.set, cacheDelete = Map.prototype.delete, cacheClear = Map.prototype.clear;
  // (An SVG image's are those of a drawing of it, by its record's number, its size and what is drawn: svgPixels.)
  const decodedImages = new Map(); // absolute URL -> { key (it), rec, px, w, h, foreign (imageBytesOf's), older, newer }
  const DECODED_IMAGES_MAX = 32 * 1024 * 1024;
  let decodedBytes = 0, decodedOldest = null, decodedNewest = null, decodedWarned = false;
  function unlinkDecoded(e) {
    if (e.older) e.older.newer = e.newer; else decodedOldest = e.newer;
    if (e.newer) e.newer.older = e.older; else decodedNewest = e.older;
    e.older = e.newer = null;
  }
  function linkDecoded(e) {
    e.older = decodedNewest;
    e.newer = null;
    if (decodedNewest) decodedNewest.newer = e; else decodedOldest = e;
    decodedNewest = e;
  }
  function dropDecoded(e) {
    unlinkDecoded(e);
    slotApply(cacheDelete, decodedImages, [e.key]);
    decodedBytes -= e.w * e.h * 4;
  }
  function clearDecoded() {
    slotApply(cacheClear, decodedImages, []);
    decodedOldest = decodedNewest = null;
    decodedBytes = 0;
  }
  function decodedBudget() {
    const room = typeof N.imageRoom === 'function' ? N.imageRoom() : -1;
    return room < 0 ? DECODED_IMAGES_MAX : Math.min(DECODED_IMAGES_MAX, (decodedBytes + room) / 4);
  }
  // What the cache has of a record's by its key, the last drawn from now on; null for none.
  function knownDecoded(key, rec) {
    const known = slotApply(cacheGet, decodedImages, [key]);
    if (!known) return null;
    if (known.rec !== rec) { dropDecoded(known); return null; }
    unlinkDecoded(known);
    linkDecoded(known);
    return known;
  }
  function keepDecoded(e) {
    const size = e.w * e.h * 4, budget = decodedBudget();
    while (decodedOldest && decodedBytes + size > budget) dropDecoded(decodedOldest);
    slotApply(cacheSet, decodedImages, [e.key, e]);
    linkDecoded(e);
    decodedBytes += size;
    return e;
  }
  // Room for an image's pixels, or null.
  function imageArray(w, h) {
    let px = null;
    try { px = pixelArray(w, h, 'decode'); } catch { clearDecoded(); }
    if (!px) try { px = pixelArray(w, h, 'decode'); } catch { px = null; }
    if (!px) {
      if (!decodedWarned) {
        decodedWarned = true;
        hostCall('console', '[' + hostStringify('warn') + ',' + hostStringify(`An image of ${w} x ${h} pixels was not drawn into a canvas: the page's memory refused its pixels.`) + ']');
      }
    }
    return px;
  }
  // The pixels of a record of a raster image ({ px, w, h, foreign }), or null (no bytes to be had, not decoded, no memory).
  function imagePixelsOf(rec) {
    if (!rec || rec.kind !== 'raster' || rec.undecodable || !rec.w || !rec.h) return null;
    const known = knownDecoded(rec.url, rec);
    if (known) return known;
    const { bytes, foreign } = imageBytesOf(rec);
    if (bytes === null || bytes === undefined) return null;
    const w = rec.w, h = rec.h, px = imageArray(w, h);
    if (!px) return null;
    if (!N.imageDecode(bytes, px)) {
      rec.undecodable = true;
      return null;
    }
    return keepDecoded({ __proto__: null, key: rec.url, rec, px, w, h, foreign, older: null, newer: null });
  }

  // ---- An SVG image drawn. Blink draws one as the shapes it is, at the pixels it covers, whatever its size and
  // `imageSmoothingEnabled` (svg_image.cc, DrawForContainer): one made larger stays sharp, and one that does not say its size
  // takes the canvas's. So it has no pixels of its own: some are made for each size and place it is drawn at (__dom.svgDraw,
  // the engine the hosts draw their pages' SVG with), kept as the decoded images are, and put where they belong as an image's.
  // Edge 159's, all of it (tests_canvas_svg.rs). ----
  // An SVG image's source, by its record: its sides (-1: none), its record's number, and the drawings of the realm that has
  // the record. (Read as numbers here, once: the page may have changed the record on its way through a Map of its own.)
  function svgSource(rec) {
    if (rec.undecodable) return null;
    if (!rec.sides) {
      const { bytes } = imageBytesOf(rec);
      if (bytes === null || bytes === undefined) return null;
      if (!(rec.sides = svgSidesOf(bytes))) { rec.undecodable = true; return null; }
    }
    const sides = rec.sides;
    return { __proto__: null, rec, n: +rec.n, width: +sides[0], height: +sides[1], ratio: +sides[2], known: svgKnown, pixels: svgPixels };
  }
  // (By what svgPixels is asked: the drawing's name among the decoded images, and the one they have of it.)
  const svgKey = (n, iw, ih, w, h, x0, y0, x1, y1) => `svg ${n} ${iw} ${ih} ${w} ${h} ${x0} ${y0} ${x1} ${y1}`;
  const svgKnown = (svg, iw, ih, w, h, x0, y0, x1, y1) => knownDecoded(svgKey(svg.n, iw, ih, w, h, x0, y0, x1, y1), svg.rec);
  // The pixels, `w` by `h`, of what is between x0, y0 and x1, y1 in an SVG image `iw` by `ih` CSS pixels large (nothing past its
  // edges), as imagePixelsOf's; or null. `kept`: for the next time too.
  function svgPixels(svg, iw, ih, w, h, x0, y0, x1, y1, kept) {
    const known = kept ? svgKnown(svg, iw, ih, w, h, x0, y0, x1, y1) : null;
    if (known) return known;
    const { rec } = svg, { bytes, foreign } = imageBytesOf(rec);
    if (bytes === null || bytes === undefined) return null;
    const px = imageArray(w, h);
    if (!px || !N.svgDraw(bytes, new Float64Array([w, iw, ih, x0, y0, x1, y1]), px)) return null;
    const e = { __proto__: null, key: svgKey(svg.n, iw, ih, w, h, x0, y0, x1, y1), rec, px, w, h, foreign, older: null, newer: null };
    return kept ? keepDecoded(e) : e;
  }
  // An SVG image's source at its own size, whole pixels, `w` by `h` being its default one (a pattern's, a texture's); null for
  // one of no size.
  function svgAtItsSize(src, w, h) {
    const { svg } = src, size = svgSizeIn(svg.width, svg.height, svg.ratio, w, h), iw = size[0], ih = size[1];
    w = Math.round(iw); h = Math.round(ih);
    if (!(w > 0 && h > 0)) return null;
    const e = svg.pixels(svg, iw, ih, w, h, 0, 0, iw, ih, true);
    return sourceOf(e ? e.px : null, w, h, src.clean && !(e && e.foreign), false, false, false);
  }
  const SVG_WHOLE = 2 ** 22; // the pixels an SVG image may take to be drawn whole, for what else of it is drawn next
  const SVG_PART = 2 ** 24, SVG_SIDE = 8192; // the most of a part of one, and of a side of either
  const SVG_WAYS = 32; // how many sizes and places one is drawn anew at before it is taken to move
  // An SVG image `iw` by `ih` large (what of it is at sx, sy, sw, sh) drawn at dx, dy, dw, dh through the transform `m`, on a
  // canvas `cw` by `ch`: { e, svgPixels's; smooth, whether they are to be interpolated; at, the eight numbers that put them
  // there }, or null for nothing.
  function svgPlaced(svg, m, cw, ch, iw, ih, sx, sy, sw, sh, dx, dy, dw, dh) {
    const [a, b, c, d, me, mf] = m, det = a * d - b * c, ux = dw / sw, uy = dh / sh;
    const left = Math.max(sx, 0), right = Math.min(sx + sw, iw), top = Math.max(sy, 0), bottom = Math.min(sy + sh, ih);
    if (!(right > left && bottom > top) || !det || !Number.isFinite(1 / det)) return null;
    // Where the image's own corner is, and the whole units of the user space around what is drawn of it: what is next to it in
    // the image shows up to them (but for the last digits of the numbers).
    const ox = dx - sx * ux, oy = dy - sy * uy;
    const nx = Math.min(1e-4, (right - left) * ux * 1e-3), ny = Math.min(1e-4, (bottom - top) * uy * 1e-3);
    let x0 = Math.floor(ox + left * ux + nx), x1 = Math.ceil(ox + right * ux - nx), y0 = Math.floor(oy + top * uy + ny), y1 = Math.ceil(oy + bottom * uy - ny);
    // Along the canvas's rows and columns, its pixels are the canvas's own: each is made where it goes, and copied.
    const none = (v, of) => Math.abs(v) <= 1e-7 * Math.abs(of), upright = none(b, a) && none(c, d), turned = none(a, b) && none(d, c);
    if (upright || turned) {
      // (A pixel whose middle is on the edge is in on the right and at the bottom, not on the left nor at the top.)
      const ex = 1e-5 / (upright ? a : b), ey = 1e-5 / (upright ? d : c);
      x0 += ex; x1 += ex; y0 += ey; y1 += ey;
    }
    const part = (v) => { const f = v - Math.floor(v); return f < 0.002 || f > 0.998 ? 0 : Math.round(f * 256) / 256; };
    const kx = Math.hypot(a, b) * ux, ky = Math.hypot(c, d) * uy;
    const fx = upright ? part(Math.sign(a) * (a * ox + me)) : turned ? part(Math.sign(b) * (b * ox + mf)) : 0;
    const fy = upright ? part(Math.sign(d) * (d * oy + mf)) : turned ? part(Math.sign(c) * (c * oy + me)) : 0;
    // At `kx` by `ky` pixels a CSS pixel, the image's corner `fx`, `fy` in one, a clear pixel all around (its edge is smooth
    // when it is turned).
    const at = (kx, ky, fx, fy, smooth) => {
      const w = Math.max(1, Math.ceil(iw * kx + fx - 1e-3)) + 2, h = Math.max(1, Math.ceil(ih * ky + fy - 1e-3)) + 2;
      const across = (x) => (x - ox) / ux * kx + fx + 1, down = (y) => (y - oy) / uy * ky + fy + 1;
      let l = 0, t = 0, r = w, u = h;
      if (!(w * h <= SVG_WHOLE && w <= SVG_SIDE && h <= SVG_SIDE)) {
        // Only what the canvas shows of it: where the canvas's corners are in it.
        const xs = [], ys = [];
        for (const [x, y] of [[0, 0], [cw, 0], [0, ch], [cw, ch]]) {
          xs.push(across((d * (x - me) - c * (y - mf)) / det));
          ys.push(down((a * (y - mf) - b * (x - me)) / det));
        }
        l = Math.max(0, Math.floor(Math.max(Math.min(...xs), across(x0))) - 1);
        r = Math.min(w, Math.ceil(Math.min(Math.max(...xs), across(x1))) + 1);
        t = Math.max(0, Math.floor(Math.max(Math.min(...ys), down(y0))) - 1);
        u = Math.min(h, Math.ceil(Math.min(Math.max(...ys), down(y1))) + 1);
        if (!(r > l && u > t)) return null;
        const less = Math.min(1, SVG_SIDE / (r - l + 4), SVG_SIDE / (u - t + 4), Math.sqrt(SVG_PART / ((r - l + 4) * (u - t + 4))));
        if (less < 1) return at(kx * less, ky * less, 0, 0, 1);
      }
      return { __proto__: null, kx, ky, fx, fy, smooth, across, down, l, t, w: r - l, h: u - t };
    };
    const drawn = (p, by) => by(svg, iw, ih, p.w, p.h, (p.l - p.fx - 1) / p.kx, (p.t - p.fy - 1) / p.ky, (p.l + p.w - p.fx - 1) / p.kx, (p.t + p.h - p.fy - 1) / p.ky, true);
    let p = at(kx, ky, fx, fy, upright || turned ? 0 : 1);
    if (!p) return null;
    let e = drawn(p, svg.known);
    // (One that moves or grows is drawn another way each time, at the price of all its shapes: past SVG_WAYS of them, each less
    // than a second after the other, it is drawn at a few sizes only, the next larger one interpolated.)
    if (!e) {
      const { rec } = svg, now = realNow(), next = (k) => 2 ** (Math.ceil(Math.log2(k) * 4 - 1e-6) / 4);
      rec.ways = now - rec.drawnAt < 1000 ? rec.ways + 1 : 1;
      rec.drawnAt = now;
      if (rec.ways > SVG_WAYS) p = at(next(kx), next(ky), 0, 0, 1);
      if (!p || !(e = drawn(p, svg.pixels))) return null;
    }
    // (Interpolated, its edges are smooth with the clear pixels around it: they are in what is read, just.)
    if (p.smooth) { const ex = 1e-4 / p.kx * ux, ey = 1e-4 / p.ky * uy; x0 -= ex; x1 += ex; y0 -= ey; y1 += ey; }
    const user = (v, o, u, k, f) => o + (v - f - 1) / k * u;
    x0 = Math.max(x0, user(p.l, ox, ux, p.kx, p.fx)); x1 = Math.min(x1, user(p.l + p.w, ox, ux, p.kx, p.fx));
    y0 = Math.max(y0, user(p.t, oy, uy, p.ky, p.fy)); y1 = Math.min(y1, user(p.t + p.h, oy, uy, p.ky, p.fy));
    if (!(x1 > x0 && y1 > y0)) return null;
    return { __proto__: null, e, smooth: p.smooth,
      at: [p.across(x0) - p.l, p.down(y0) - p.t, (x1 - x0) / ux * p.kx, (y1 - y0) / uy * p.ky, x0, y0, x1 - x0, y1 - y0] };
  }
  const canvasImageTypes = "'(HTMLCanvasElement or HTMLImageElement or HTMLVideoElement or ImageBitmap or OffscreenCanvas or SVGImageElement or VideoFrame)'";
  // What a CanvasImageSource gives drawImage, createPattern and createImageBitmap: its pixels when the bridge has them
  // ({ px, w, h }; an SVG image has its drawing, `svg`, in their place; `live` when they change after: a canvas's), whether what it
  // puts in a bitmap may be read back (clean), or null when it is not ready to be drawn (nothing happens). Throws as the
  // HTML Standard's usability check does.
  function imageSource(image, what) {
    if (image === null || typeof image !== 'object') throw new TypeError(`${what}: The provided value is not of type ${canvasImageTypes}.`);
    const id = idOf(image);
    if (id !== undefined && N.kind(id) === 1) {
      const home = homeOf(id);
      if (home !== canvasHome) return home.imageSource(image, what);
      if (isHtml(id, 'canvas')) {
        const record = placeholders.get(image);
        const [w, h] = record ? [record.width, record.height] : canvasSize(image);
        if (!w || !h) throw fail('InvalidStateError', `${what}: The image argument is a canvas element with a width or height of 0.`);
        const ctx = record ? record.context : elementContexts.get(image);
        const s = ctx && contexts.get(ctx);
        // (Its iframe removed: a blank one, as Blink's context is lost with its document; its bitmaps and patterns stay.)
        const gone = shared.deadDocs !== undefined && shared.deadDocs.has(N.owner(id));
        return sourceOf(s && !gone ? bitmapOf(s) : null, w, h, s ? s.clean : true, s && !gone ? !s.alpha : false, true, false);
      }
      if (isHtml(id, 'img')) {
        // Not yet loaded, or nothing asked for (no src, an empty or unparsable URL): nothing is drawn. Broken (its
        // fetch failed, or what came is no image): an InvalidStateError (image_element_base.cc, the usability check).
        // (Whether it may be read back: the address it came from, and every one its src and srcset name now, of the page's
        // origin, whichever was chosen; or, asked with a crossorigin attribute, an image CORS let through (its record's `cors`: 03-html.js), as Blink's
        // CORS-same-origin image.)
        const images = imagesOf(id), state = images.states.get(id);
        if (images.requests.has(id)) return null;
        if (!state) return null;
        const rec = state.rec;
        if (!rec) {
          if (state.failed) throw fail('InvalidStateError', `${what}: The HTMLImageElement provided is in the 'broken' state.`);
          return null;
        }
        const urls = [getA(id, 'src'), ...srcsetURLs(getA(id, 'srcset'))].filter((u) => u !== null && u !== '');
        if (urls.length === 0) return null;
        const pixels = imagePixelsOf(rec), svg = rec.kind === 'svg' ? svgSource(rec) : null;
        // (`tainted`: they are another origin's that CORS did not let through, whatever its src and the page's <base> say
        // by now. `foreign`: the same, said with the pixels themselves, which a page that changed the record on its way
        // through a Map of its own does not change.)
        const clean = !rec.tainted && ((rec.cors === true && getA(id, 'crossorigin') !== null) || (readableByPage(rec.url) && urls.every((u) => urlOriginClean(u, id))));
        return pixels ? sourceOf(pixels.px, pixels.w, pixels.h, clean && !pixels.foreign, false, false, false) : sourceOf(null, rec.w, rec.h, clean, false, false, false, svg);
      }
      if (isHtml(id, 'video')) {
        const shown = mediaApi ? mediaApi.picture(image) : null;
        if (shown) return sourceOf(shown.px, shown.w, shown.h, shown.clean, true, false, false);
        const urls = [getA(id, 'src'), ...N.elements(id, 1, 'source').map((sid) => getA(sid, 'src'))].filter((u) => u !== null && u !== '');
        if (urls.length === 0) return null;
        return sourceOf(null, 0, 0, urls.every((u) => urlOriginClean(u, id)), false, false, false);
      }
      if (N.ns(id) === SVG_NS_ID && N.string(id, 0) === 'image') {
        const href = N.getAttrNS(id, '', 'href') ?? N.getAttrNS(id, 'http://www.w3.org/1999/xlink', 'href');
        if (href === null || href === '') return null;
        return sourceOf(null, 0, 0, urlOriginClean(href, id), false, false, false);
      }
    }
    const bitmap = bitmapSlots.get(image);
    if (bitmap) {
      if (!bitmap.px) throw fail('InvalidStateError', `${what}: The image source is detached.`);
      return sourceOf(bitmap.px, bitmap.w, bitmap.h, bitmap.clean, false, false, false);
    }
    const record = offscreenSlots.get(image);
    if (record) {
      if (record.detached) throw fail('InvalidStateError', `${what}: The image source is detached.`);
      if (!record.width || !record.height) throw fail('InvalidStateError', `${what}: The image argument is an OffscreenCanvas element with a width or height of 0.`);
      const s = record.context && contexts.get(record.context);
      return sourceOf(s ? bitmapOf(s) : null, record.width, record.height, s ? s.clean : true, s ? !s.alpha : false, true, false);
    }
    throw new TypeError(`${what}: The provided value is not of type ${canvasImageTypes}.`);
  }
  canvasHome.imageSource = imageSource;

  const ATTRIBUTE_ENUMS = { lineCap: ['butt', 'round', 'square'], lineJoin: ['round', 'bevel', 'miter'],
    textAlign: ['start', 'end', 'left', 'right', 'center'], textBaseline: ['top', 'hanging', 'middle', 'alphabetic', 'ideographic', 'bottom'],
    direction: ['ltr', 'rtl', 'inherit'], fontKerning: ['auto', 'normal', 'none'] };
  const contextAttribute = (k) => ({
    get() { return ctxSlots(this).state[k]; },
    set(v) {
      const s = ctxSlots(this);
      // (A pattern or a gradient by its slots, whichever realm made it.)
      const style = k === 'fillStyle' || k === 'strokeStyle', made = style && v !== null && typeof v === 'object';
      const clean = made ? patternClean.get(v) : undefined;
      if (clean === false) s.clean = false;
      // A colour (HTML's canvas: one it cannot read leaves the one before).
      if (k === 'shadowColor' || (style && clean === undefined && !(made && gradientSlots.has(v)))) {
        const c = parsedColor(String(v));
        if (!c) return;
        v = c.css;
      }
      // (As a browser's: an alpha out of 0..1 and an operator it does not know are ignored; smoothing is a boolean.)
      if (k === 'globalAlpha') {
        const a = +v;
        if (!Number.isFinite(a) || a < 0 || a > 1) return;
        v = a;
      } else if (k === 'globalCompositeOperation') {
        v = String(v);
        if (!(v in OPS)) return;
      } else if (k === 'imageSmoothingEnabled') {
        v = !!v;
      } else if (k === 'lineWidth' || k === 'miterLimit') {
        v = +v;
        if (!Number.isFinite(v) || v <= 0) return;
      } else if (k === 'lineDashOffset') {
        v = +v;
        if (!Number.isFinite(v)) return;
      } else if (k in ATTRIBUTE_ENUMS) {
        v = String(v);
        if (!ATTRIBUTE_ENUMS[k].includes(v)) return;
      } else if (k === 'font') {
        const f = parseFont(v, fontEm(s));
        if (!f) return;
        s.state.fontInfo = f;
        v = f.css;
      }
      s.state[k] = v;
    },
    enumerable: true,
    configurable: true,
  });
  // The 2D context's methods, the same for a canvas element's and an OffscreenCanvas's.
  const context2D = {
    save() { const s = ctxSlots(this); s.stack.push(Object.assign({}, s.state, { m: s.state.m.slice(), dash: s.state.dash.slice() })); },
    restore() { const s = ctxSlots(this); if (s.stack.length) s.state = s.stack.pop(); },
    reset() { const s = ctxSlots(this); resetContext(s); changed(this); },
    scale(x, y) { const m = ctxSlots(this).state.m; m[0] *= x; m[1] *= x; m[2] *= y; m[3] *= y; },
    translate(x, y) { const m = ctxSlots(this).state.m; m[4] += m[0] * x + m[2] * y; m[5] += m[1] * x + m[3] * y; },
    rotate(angle) {
      const s = ctxSlots(this);
      if (!Number.isFinite(+angle)) return;
      const [cos, sin] = [Math.cos(angle), Math.sin(angle)];
      const m = s.state.m;
      s.state.m = [m[0] * cos + m[2] * sin, m[1] * cos + m[3] * sin, m[2] * cos - m[0] * sin, m[3] * cos - m[1] * sin, m[4], m[5]];
    },
    transform(a, b, c, d, e, f) {
      const s = ctxSlots(this);
      if (![a, b, c, d, e, f].every((v) => Number.isFinite(+v))) return;
      const m = s.state.m;
      s.state.m = [m[0] * a + m[2] * b, m[1] * a + m[3] * b, m[0] * c + m[2] * d, m[1] * c + m[3] * d, m[0] * e + m[2] * f + m[4], m[1] * e + m[3] * f + m[5]];
    },
    setTransform(a, b, c, d, e, f) {
      const s = ctxSlots(this);
      if (typeof a === 'object' && a) s.state.m = [a.a ?? a.m11 ?? 1, a.b ?? a.m12 ?? 0, a.c ?? a.m21 ?? 0, a.d ?? a.m22 ?? 1, a.e ?? a.m41 ?? 0, a.f ?? a.m42 ?? 0];
      else if (arguments.length === 0) s.state.m = [1, 0, 0, 1, 0, 0];
      else if ([a, b, c, d, e, f].every((v) => Number.isFinite(+v))) s.state.m = [+a, +b, +c, +d, +e, +f];
    },
    resetTransform() { ctxSlots(this).state.m = [1, 0, 0, 1, 0, 0]; },
    getTransform() { const [a, b, c, d, e, f] = ctxSlots(this).state.m; return new DOMMatrix([a, b, c, d, e, f]); },
    clearRect(x, y, w, h) {
      const s = ctxSlots(this);
      if (![x, y, w, h].every((v) => Number.isFinite(+v))) return;
      fillRectangle(s, +x, +y, +w, +h, null);
      changed(this);
    },
    fillRect(x, y, w, h) {
      const s = ctxSlots(this);
      if (![x, y, w, h].every((v) => Number.isFinite(+v))) return;
      const style = s.state.fillStyle;
      // (A colour drawn source-over: here, as before. A gradient, or another operator: natively, canvas2d.rs.)
      if (typeof style === 'string' && s.state.globalCompositeOperation === 'source-over') fillRectangle(s, +x, +y, +w, +h, canvasColor(style));
      else if (patternImages.has(style)) fillPattern(s, +x, +y, +w, +h, patternImages.get(style));
      else if (+w && +h) {
        const m = s.state.m;
        x = +x; y = +y; w = +w; h = +h;
        fillPath(s, [7, m[0], m[1], m[2], m[3], m[4], m[5], 0, x, y, 1, x + w, y, 1, x + w, y + h, 1, x, y + h, 2], 'nonzero', style);
      }
      changed(this);
    },
    strokeRect(x, y, w, h) {
      const s = ctxSlots(this);
      if (![x, y, w, h].every((v) => Number.isFinite(+v))) return;
      x = +x; y = +y; w = +w; h = +h;
      if (!w && !h) return;
      const m = s.state.m;
      // (one side 0: a line; else the rectangle, closed)
      strokePath(s, !w || !h ? [7, m[0], m[1], m[2], m[3], m[4], m[5], 0, x, y, 1, x + w, y + h]
        : [7, m[0], m[1], m[2], m[3], m[4], m[5], 0, x, y, 1, x + w, y, 1, x + w, y + h, 1, x, y + h, 2]);
      changed(this);
    },
    beginPath() { ctxSlots(this).path = null; },
    // The path filled with the fill style, by its rule ('nonzero' or 'evenodd'): the context's, or a Path2D through the
    // transform.
    fill(a, b) {
      const s = ctxSlots(this);
      const given = a !== undefined && a !== null && typeof a === 'object' ? path2DSlots.get(a) : undefined;
      if (a !== undefined && typeof a === 'object' && !given) throw new TypeError("Failed to execute 'fill' on 'CanvasRenderingContext2D': parameter 1 is not of type 'Path2D'.");
      const rule = String(given ? (b ?? 'nonzero') : (a ?? 'nonzero'));
      if (rule !== 'nonzero' && rule !== 'evenodd') throw new TypeError(`Failed to execute 'fill' on 'CanvasRenderingContext2D': The provided value '${rule}' is not a valid enum value of type CanvasFillRule.`);
      let cmds;
      if (given) {
        const m = s.state.m;
        cmds = [8, m[0], m[1], m[2], m[3], m[4], m[5]].concat(given.cmds);
      } else {
        cmds = s.path ? s.path.cmds : [];
      }
      if (!cmds.length) return;
      fillPath(s, cmds, rule, s.state.fillStyle);
      changed(this);
    },
    // The path stroked with the stroke style: the context's, or a Path2D through the transform.
    stroke(a) {
      const s = ctxSlots(this);
      const given = a !== undefined ? path2DSlots.get(a) : undefined;
      if (a !== undefined && !given) throw new TypeError("Failed to execute 'stroke' on 'CanvasRenderingContext2D': parameter 1 is not of type 'Path2D'.");
      let cmds;
      if (given) {
        const m = s.state.m;
        cmds = [8, m[0], m[1], m[2], m[3], m[4], m[5]].concat(given.cmds);
      } else {
        cmds = s.path ? s.path.cmds : [];
      }
      if (!cmds.length) return;
      strokePath(s, cmds);
      changed(this);
    },
    // The clip made smaller by the path, by its rule: the context's, or a Path2D through the transform.
    clip(a, b) {
      const s = ctxSlots(this);
      const [given, rule] = pathAndRule(a, b, 'clip');
      const m = s.state.m;
      clipTo(s, given ? [8, m[0], m[1], m[2], m[3], m[4], m[5]].concat(given.cmds) : s.path ? s.path.cmds : [], rule);
    },
    isPointInPath(a, b, c, d) {
      const s = ctxSlots(this);
      const [given, rule] = typeof a === 'object' && a !== null ? pathAndRule(a, d, 'isPointInPath') : pathAndRule(undefined, c, 'isPointInPath');
      return given ? pointIn(+b, +c, s.state.m, given.cmds, rule, null) : pointIn(+a, +b, IDENTITY, s.path ? s.path.cmds : [], rule, null);
    },
    isPointInStroke(a, b, c) {
      const s = ctxSlots(this);
      const given = typeof a === 'object' && a !== null ? pathAndRule(a, undefined, 'isPointInStroke')[0] : null;
      return given ? pointIn(+b, +c, s.state.m, given.cmds, 'nonzero', s.state) : pointIn(+a, +b, IDENTITY, s.path ? s.path.cmds : [], 'nonzero', s.state);
    },
    fillText(text, x, y, maxWidth) { drawText(this, text, x, y, maxWidth, false, arguments.length); },
    strokeText(text, x, y, maxWidth) { drawText(this, text, x, y, maxWidth, true, arguments.length); },
    // As Chromium's TextMetrics: from the text's alignment point, the baseline given by textBaseline.
    measureText(text) {
      const s = ctxSlots(this);
      if (arguments.length < 1) throw new TypeError("Failed to execute 'measureText' on 'CanvasRenderingContext2D': 1 argument required, but only 0 present.");
      const st = s.state;
      const r = textMeasures(fontOf(s), canvasTextOf(text), false);
      const [width, left, right, ascent, descent, fa, fd, ta, td] = r;
      const dx = textAlignOf(st) * width, base = textBaselineOf(st.textBaseline, r);
      const t = new TextMetrics();
      Object.assign(t, { width, actualBoundingBoxLeft: left + dx, actualBoundingBoxRight: right - dx, fontBoundingBoxAscent: fa - base,
        fontBoundingBoxDescent: fd + base, actualBoundingBoxAscent: ascent - base, actualBoundingBoxDescent: descent + base,
        emHeightAscent: ta - base, emHeightDescent: td + base, hangingBaseline: fa * 0.8 - base, alphabeticBaseline: -base,
        ideographicBaseline: -fd - base });
      return t;
    },
    // (a value not finite or below 0: the list ignored; an odd one: repeated, as the specification says)
    setLineDash(d) {
      const s = ctxSlots(this);
      if (d === null || typeof d !== 'object' || !(Symbol.iterator in d)) throw new TypeError("Failed to execute 'setLineDash' on 'CanvasRenderingContext2D': The provided value cannot be converted to a sequence.");
      const list = Array.from(d, Number);
      if (list.length > 1024 || list.some((v) => !Number.isFinite(v) || v < 0)) return;
      s.state.dash = list.length % 2 ? list.concat(list) : list;
    },
    getLineDash() { return ctxSlots(this).state.dash.slice(); },
    createLinearGradient(x0, y0, x1, y1) {
      ctxSlots(this);
      const n = [x0, y0, x1, y1].map(Number);
      if (arguments.length < 4) throw new TypeError(`Failed to execute 'createLinearGradient' on 'CanvasRenderingContext2D': 4 arguments required, but only ${arguments.length} present.`);
      if (!finiteAll(...n)) throw new TypeError("Failed to execute 'createLinearGradient' on 'CanvasRenderingContext2D': The provided double value is non-finite.");
      return newGradient('linear', n);
    },
    createRadialGradient(x0, y0, r0, x1, y1, r1) {
      ctxSlots(this);
      const what = "Failed to execute 'createRadialGradient' on 'CanvasRenderingContext2D'";
      const n = [x0, y0, r0, x1, y1, r1].map(Number);
      if (arguments.length < 6) throw new TypeError(`${what}: 6 arguments required, but only ${arguments.length} present.`);
      if (!finiteAll(...n)) throw new TypeError(`${what}: The provided double value is non-finite.`);
      if (n[2] < 0 || n[5] < 0) throw fail('IndexSizeError', `${what}: The ${n[2] < 0 ? 'r0' : 'r1'} provided is less than 0.`);
      return newGradient('radial', n);
    },
    createConicGradient(angle, x, y) { ctxSlots(this); return newGradient('conic', [+angle, +x, +y]); },
    // A pattern of the image's pixels as they are now (canvas_2d_recorder_context.cc; canvas_pattern.cc reads the
    // repetition: null and "" are "repeat"); null for an image not ready to be drawn.
    createPattern(image, repetition) {
      const size = canvasSizeOf(ctxSlots(this));
      const what = "Failed to execute 'createPattern' on 'CanvasRenderingContext2D'";
      if (arguments.length < 2) throw new TypeError(`${what}: 2 arguments required, but only ${arguments.length} present.`);
      const mode = repetition === null ? '' : String(repetition);
      if (!['', 'repeat', 'repeat-x', 'repeat-y', 'no-repeat'].includes(mode)) {
        throw fail('SyntaxError', `${what}: The provided type ('${mode}') is not one of 'repeat', 'no-repeat', 'repeat-x', or 'repeat-y'.`);
      }
      const pattern = new CanvasPattern();
      const across = mode === '' || mode === 'repeat' || mode === 'repeat-x', down = mode === '' || mode === 'repeat' || mode === 'repeat-y';
      // (Read last: nothing of the page's runs from here on.)
      let src = imageSource(image, what);
      if (src && src.svg) src = svgAtItsSize(src, size[0], size[1]);
      if (!src) return null;
      // (Its own copy of pixels that may change, or that another realm made: they would keep an iframe's realm.)
      const spx = src.w && src.h ? src.px : null, copied = spx !== null && (src.live || PX.protoOf(spx) !== PX.U8C.prototype);
      patternClean.set(pattern, src.clean);
      patternImages.set(pattern, { __proto__: null, px: copied ? copyPixels(spx, src.w * src.h * 4) : spx, w: src.w, h: src.h, x: across, y: down, clean: src.clean });
      return pattern;
    },
    createImageData(a, b) {
      ctxSlots(this);
      const what = "Failed to execute 'createImageData' on 'CanvasRenderingContext2D'";
      if (imageDataSlots.has(a)) { const s = imageDataSlots.get(a); return newImageData(s.width, s.height, what); }
      if (arguments.length < 2) throw new TypeError(`${what}: 2 arguments required, but only ${arguments.length} present.`);
      const w = Math.abs(a | 0), h = Math.abs(b | 0);
      if (!w) throw fail('IndexSizeError', `${what}: The source width is 0.`);
      if (!h) throw fail('IndexSizeError', `${what}: The source height is 0.`);
      return newImageData(w, h, what);
    },
    getImageData(sx, sy, sw, sh) {
      const s = ctxSlots(this);
      const what = "Failed to execute 'getImageData' on 'CanvasRenderingContext2D'";
      if (arguments.length < 4) throw new TypeError(`${what}: 4 arguments required, but only ${arguments.length} present.`);
      [sx, sy, sw, sh] = [sx | 0, sy | 0, sw | 0, sh | 0];
      if (!sw) throw fail('IndexSizeError', `${what}: The source width is 0.`);
      if (!sh) throw fail('IndexSizeError', `${what}: The source height is 0.`);
      if (!s.clean) throw fail('SecurityError', `${what}: The canvas has been tainted by cross-origin data.`);
      if (sw < 0) { sx += sw; sw = -sw; }
      if (sh < 0) { sy += sh; sh = -sh; }
      const out = newImageData(sw, sh, what);
      const px = bitmapOf(s);
      if (!px) return out;
      const data = imageDataSlots.get(out).data;
      const x0 = Math.max(0, sx), x1 = Math.min(s.w, sx + sw), y0 = Math.max(0, sy), y1 = Math.min(s.h, sy + sh);
      // (Asked again: one of the calls above may be the page's, and have drawn.)
      if (!s.clean) throw fail('SecurityError', `${what}: The canvas has been tainted by cross-origin data.`);
      if (x1 > x0) copyRows(px, (y0 * s.w + x0) * 4, s.w * 4, data, ((y0 - sy) * sw + (x0 - sx)) * 4, sw * 4, (x1 - x0) * 4, y1 - y0);
      return out;
    },
    putImageData(imagedata, dx, dy, dirtyX, dirtyY, dirtyWidth, dirtyHeight) {
      const s = ctxSlots(this);
      const what = "Failed to execute 'putImageData' on 'CanvasRenderingContext2D'";
      if (arguments.length !== 3 && arguments.length !== 7) throw new TypeError(`${what}: Valid arities are: [3, 7], but ${arguments.length} arguments provided.`);
      const img = imageDataOf(imagedata, what);
      const data = img.data;
      if (slotApply(PX.byteLength, data, []) !== img.width * img.height * 4) throw fail('InvalidStateError', `${what}: The source data has been detached.`);
      dx |= 0; dy |= 0;
      let [x, y, w, h] = arguments.length === 7 ? [dirtyX | 0, dirtyY | 0, dirtyWidth | 0, dirtyHeight | 0] : [0, 0, img.width, img.height];
      if (w < 0) { x += w; w = -w; }
      if (h < 0) { y += h; h = -h; }
      if (x < 0) { w += x; x = 0; }
      if (y < 0) { h += y; y = 0; }
      if (x + w > img.width) w = img.width - x;
      if (y + h > img.height) h = img.height - y;
      if (w <= 0 || h <= 0) return;
      const px = bitmapOf(s);
      changed(this);
      if (!px) return;
      // The dirty rectangle where it lands in the bitmap, clipped to it.
      const tx0 = Math.max(0, dx + x), tx1 = Math.min(s.w, dx + x + w), ty0 = Math.max(0, dy + y), ty1 = Math.min(s.h, dy + y + h);
      if (tx1 <= tx0) return;
      copyRows(data, ((ty0 - dy) * img.width + (tx0 - dx)) * 4, img.width * 4, px, (ty0 * s.w + tx0) * 4, s.w * 4, (tx1 - tx0) * 4, ty1 - ty0);
      if (!s.alpha) {
        if (LITTLE_ENDIAN) {
          const px32 = pixelWords(px);
          for (let ty = ty0; ty < ty1; ty++) {
            for (let i = ty * s.w + tx0, end = ty * s.w + tx1; i < end; i++) px32[i] |= 0xFF000000;
          }
        } else {
          for (let ty = ty0; ty < ty1; ty++) for (let tx = tx0; tx < tx1; tx++) px[(ty * s.w + tx) * 4 + 3] = 255;
        }
      }
    },
    // Another bitmap of the bridge's (a canvas, an OffscreenCanvas, an ImageBitmap) or an image's pixels (decoded here:
    // imagePixelsOf) are drawn pixel by pixel, an SVG image as svgPlaced says; an image the bridge cannot read draws nothing
    // here, but one of another origin taints all the same.
    drawImage(image, ...a) {
      const s = ctxSlots(this);
      const what = "Failed to execute 'drawImage' on 'CanvasRenderingContext2D'";
      if (a.length !== 2 && a.length !== 4 && a.length !== 8) throw new TypeError(`${what}: Valid arities are: [3, 5, 9], but ${a.length + 1} arguments provided.`);
      // (The page's numbers first: one's valueOf may draw on the very canvas this one draws.)
      const n = a.map(Number);
      if (drawing.now) throw busyDrawing(what);
      drawing.now = true;
      try { drawSource(this, s, imageSource(image, what), n); } finally { drawing.now = false; }
    },
    getContextAttributes() { return { alpha: ctxSlots(this).alpha, colorSpace: 'srgb', desynchronized: false, willReadFrequently: false }; },
    isContextLost() { return false; },
  };
  // drawImage's pixels: a source's (imageSource; null, nothing) drawn as `n`, its two, four or eight numbers, say.
  function drawSource(ctx, s, src, n) {
    if (!src) return;
    if (!src.clean) s.clean = false;
    if (!n.every(Number.isFinite)) return;
    const { svg } = src, canvas = svg ? canvasSizeOf(s) : null;
    const [w, h] = svg ? svgSizeIn(svg.width, svg.height, svg.ratio, canvas[0], canvas[1]) : [src.w, src.h];
    let [sx, sy, sw, sh, dx, dy, dw, dh] = n.length === 8 ? n : n.length === 4 ? [0, 0, w, h, ...n] : [0, 0, w, h, n[0], n[1], w, h];
    if (!sw || !sh || !(src.px || svg)) return;
    [sx, sy, sw, sh] = normRect(sx, sy, sw, sh);
    [dx, dy, dw, dh] = normRect(dx, dy, dw, dh);
    if (!dw || !dh) return;
    let smooth = s.state.imageSmoothingEnabled;
    if (svg) {
      // (One whose size is less than half a pixel draws nothing, however large it is asked for.)
      const placed = Math.round(w) > 0 && Math.round(h) > 0 ? svgPlaced(svg, s.state.m, canvas[0], canvas[1], w, h, sx, sy, sw, sh, dx, dy, dw, dh) : null;
      if (!placed) return;
      const { e } = placed;
      if (e.foreign) s.clean = false;
      src = sourceOf(e.px, e.w, e.h, src.clean && !e.foreign, false, false, false);
      [sx, sy, sw, sh, dx, dy, dw, dh] = placed.at;
      smooth = placed.smooth === 1;
    }
    const px = bitmapOf(s);
    if (!px) return;
    const spx = src.px, galpha = s.state.globalAlpha;
    // Smoothed when stretched or turned (imageSmoothingEnabled, bilinear), or another operator: natively (canvas2d.rs).
    // An image drawn at its size by a whole-pixel translation: here, as before.
    const [ma, mb, mc, md, me, mf] = s.state.m;
    const plain = ma === 1 && mb === 0 && mc === 0 && md === 1 && sw === dw && sh === dh && Number.isInteger(me + dx - sx) && Number.isInteger(mf + dy - sy);
    // All of the canvas replaced by an image at its size: its rows as they are. (Composed a pixel at a time, as what follows does, a
    // canvas of a large window took 100 ms.)
    const X = me + dx, Y = mf + dy;
    if (s.state.globalCompositeOperation === 'copy' && plain && galpha === 1 && !s.state.clip && !svg && spx !== px && Number.isInteger(X) && Number.isInteger(Y)
      && X <= 0 && Y <= 0 && X + dw >= s.w && Y + dh >= s.h && sx >= X && sy >= Y && sx - X + s.w <= src.w && sy - Y + s.h <= src.h) {
      copyRows(spx, ((sy - Y) * src.w + (sx - X)) * 4, src.w * 4, px, 0, s.w * 4, s.w * 4, s.h);
      changed(ctx);
      return;
    }
    if (nativeCanvas() && (svg || s.state.clip || s.state.globalCompositeOperation !== 'source-over' || (smooth && !plain))) {
      const op = OPS[s.state.globalCompositeOperation] ?? 0;
      const spec = new Float64Array([op, galpha, smooth && !plain ? 1 : 0, ...s.state.m, sx, sy, sw, sh, dx, dy, dw, dh]);
      N.canvasImage(px, s.w, spx === px ? copyPixels(spx, src.w * src.h * 4) : spx, src.w, spec, s.state.clip);
      changed(ctx);
      return;
    }
    const r = axisRect(s, dx, dy, dw, dh);
    if (r) {
      // Each device pixel's centre mapped back to the source, row by row.
      const [x0, x1, y0, y1] = r;
      const [a, , , d, e, f] = s.state.m;
      const rowW = x1 - x0;
      if (rowW > 0 && y1 > y0 && a === 1 && d === 1 && sw === dw && sh === dh && galpha >= 1 && spx !== px) {
        const sx0 = Math.floor(sx + (x0 + 0.5 - e) - dx);
        const sy0 = Math.floor(sy + (y0 + 0.5 - f) - dy);
        if (sx0 >= 0 && sy0 >= 0 && sx0 + rowW <= src.w && sy0 + (y1 - y0) <= src.h) {
          if (src.opaque) {
            copyRows(spx, (sy0 * src.w + sx0) * 4, src.w * 4, px, (y0 * s.w + x0) * 4, s.w * 4, rowW * 4, y1 - y0);
            changed(ctx);
            return;
          }
          if (LITTLE_ENDIAN) {
            const spx32 = pixelWords(spx), px32 = pixelWords(px);
            for (let Y = y0; Y < y1; Y++) {
              let si = (sy0 + (Y - y0)) * src.w + sx0, di = Y * s.w + x0;
              for (let k = 0; k < rowW; k++, si++, di++) {
                const w = spx32[si], sa = w >>> 24;
                if (sa === 0) continue;
                if (sa === 255) { px32[di] = w; continue; }
                blend(px, di * 4, w & 255, (w >>> 8) & 255, (w >>> 16) & 255, sa / 255);
              }
            }
            changed(ctx);
            return;
          }
        }
      }
      const cols = new Int32Array(Math.max(0, rowW));
      for (let X = x0; X < x1; X++) cols[X - x0] = Math.floor(sx + ((X + 0.5 - e) / a - dx) / dw * sw);
      for (let Y = y0; Y < y1; Y++) {
        const y = Math.floor(sy + ((Y + 0.5 - f) / d - dy) / dh * sh);
        if (y < 0 || y >= src.h) continue;
        for (let X = x0; X < x1; X++) {
          const x = cols[X - x0];
          if (x < 0 || x >= src.w) continue;
          const k = (y * src.w + x) * 4;
          blend(px, (Y * s.w + X) * 4, spx[k], spx[k + 1], spx[k + 2], (spx[k + 3] / 255) * galpha);
        }
      }
      changed(ctx);
      return;
    }
    eachPixel(s, dx, dy, dw, dh, (i, u, v) => {
      const x = Math.floor(sx + (u / dw) * sw), y = Math.floor(sy + (v / dh) * sh);
      if (x < 0 || y < 0 || x >= src.w || y >= src.h) return;
      const k = (y * src.w + x) * 4;
      blend(px, i, spx[k], spx[k + 1], spx[k + 2], (spx[k + 3] / 255) * galpha);
    });
    changed(ctx);
  }
  // (The context's path: through its transform as each piece is added.)
  Object.assign(context2D, canvasPathMethods((ctx) => {
    const s = ctxSlots(ctx);
    return s.path || (s.path = newPath(null));
  }, (ctx) => ctxSlots(ctx).state.m, 'CanvasRenderingContext2D'));
  for (const k of ['fillStyle', 'strokeStyle', 'globalAlpha', 'globalCompositeOperation', 'lineWidth', 'lineCap', 'lineJoin', 'miterLimit',
    'lineDashOffset', 'font', 'textAlign', 'textBaseline', 'direction', 'imageSmoothingEnabled', 'imageSmoothingQuality', 'shadowBlur',
    'shadowColor', 'shadowOffsetX', 'shadowOffsetY', 'filter', 'letterSpacing', 'fontKerning']) {
    Object.defineProperty(context2D, k, contextAttribute(k));
  }
  class CanvasRenderingContext2D {
    constructor() { throw new TypeError('Illegal constructor'); }
    get canvas() { return ctxSlots(this).element; }
  }
  class OffscreenCanvasRenderingContext2D {
    constructor() { throw new TypeError('Illegal constructor'); }
    get canvas() { const s = ctxSlots(this); return s.offscreen.object; }
  }
  for (const C of [CanvasRenderingContext2D, OffscreenCanvasRenderingContext2D]) {
    for (const k of Object.getOwnPropertyNames(context2D)) {
      const d = Object.getOwnPropertyDescriptor(context2D, k);
      if (typeof d.value === 'function') {
        const f = d.value;
        Object.defineProperty(C.prototype, k, { value: f, writable: true, enumerable: true, configurable: true });
      } else {
        Object.defineProperty(C.prototype, k, d);
      }
    }
  }
  changedAtHome('CanvasRenderingContext2D', CanvasRenderingContext2D, contexts);
  changedAtHome('OffscreenCanvasRenderingContext2D', OffscreenCanvasRenderingContext2D, contexts);

  // ---- Serializing a bitmap: toDataURL, toBlob, convertToBlob. ----
  // The kind __dom.image encodes for a MIME type: 1 for JPEG, 0 (PNG) for every other, as the HTML Standard allows.
  const imageKind = (type) => (String(type).toLowerCase() === 'image/jpeg' ? 1 : 0);
  const imageQuality = (q) => (typeof q === 'number' && q >= 0 && q <= 1 ? q : -1);
  // A bitmap's file: [bytes or base64 string, MIME type], or null when it has no pixels (a side of 0 or too big). `kind`
  // and `quality`: read before (imageKind, imageQuality), the page's own toString before the bitmap is known to be clean.
  function encodeBitmap(px, w, h, kind, quality, base64, what) {
    if (!w || !h) return null;
    if (!px) {
      if (w > CANVAS_MAX_SIDE || h > CANVAS_MAX_SIDE || w * h > CANVAS_MAX_AREA) return null;
      // A canvas never drawn into: transparent black.
      try { px = newPixels(w * h * 4); } catch { return null; }
    }
    const r = N.image(kind, px, w, h, quality, base64);
    if (typeof r === 'string') {
      const colon = r.indexOf(':');
      if (r.startsWith('IndexSizeError:')) return null;
      throw fail(r.slice(0, colon), `${what}: ${r.slice(colon + 1)}`);
    }
    return [r[0], kind ? 'image/jpeg' : 'image/png'];
  }
  // A canvas element's bitmap for serializing: its 2D context's, its OffscreenCanvas's when it is a placeholder, or
  // none (never drawn into).
  function elementBitmap(element) {
    const record = placeholders.get(element);
    const ctx = record ? record.context : elementContexts.get(element);
    const s = ctx && contexts.get(ctx);
    const [w, h] = record ? [record.width, record.height] : canvasSize(element);
    const px = s ? bitmapOf(s) : null;
    return { __proto__: null, px, w, h, clean: s ? s.clean : true };
  }

  // ---- OffscreenCanvas: its record (size, context, the placeholder canvas it shows in) moves to the new object when
  // it is transferred (to a worker); the old one is left detached. ----
  const offscreenSlots = canvasSlots();
  const recordOf = (o, what) => {
    const r = offscreenSlots.get(o);
    if (!r) throw new TypeError(`${what}: Illegal invocation`);
    return r;
  };
  // [EnforceRange] unsigned long long.
  function enforceSize(v, what) {
    const n = Number(v);
    if (!Number.isFinite(n)) throw new TypeError(`${what}: Value is not a finite number.`);
    const t = Math.trunc(n);
    if (t < 0 || t > Number.MAX_SAFE_INTEGER) throw new TypeError(`${what}: Value is outside the 'unsigned long long' value range.`);
    return t;
  }
  class OffscreenCanvas extends EventTarget {
    constructor(width, height) {
      super();
      const what = "Failed to construct 'OffscreenCanvas'";
      if (arguments.length < 2) throw new TypeError(`${what}: 2 arguments required, but only ${arguments.length} present.`);
      const record = { width: enforceSize(width, what), height: enforceSize(height, what), context: null, placeholder: null, placeholderPort: null, object: this, detached: false };
      offscreenSlots.set(this, record);
    }
    get width() { return recordOf(this, 'width').width; }
    set width(v) {
      const r = recordOf(this, 'width');
      if (r.detached) throw fail('InvalidStateError', 'The OffscreenCanvas is detached.');
      r.width = enforceSize(v, "Failed to set the 'width' property on 'OffscreenCanvas'");
      if (r.context) { resetContext(contexts.get(r.context)); changed(r.context); }
    }
    get height() { return recordOf(this, 'height').height; }
    set height(v) {
      const r = recordOf(this, 'height');
      if (r.detached) throw fail('InvalidStateError', 'The OffscreenCanvas is detached.');
      r.height = enforceSize(v, "Failed to set the 'height' property on 'OffscreenCanvas'");
      if (r.context) { resetContext(contexts.get(r.context)); changed(r.context); }
    }
    getContext(type, options) {
      const what = "Failed to execute 'getContext' on 'OffscreenCanvas'";
      const r = recordOf(this, what);
      if (arguments.length < 1) throw new TypeError(`${what}: 1 argument required, but only 0 present.`);
      type = String(type);
      if (!['2d', 'bitmaprenderer', 'webgl', 'webgl2', 'webgpu'].includes(type)) {
        throw new TypeError(`${what}: The provided value '${type}' is not a valid enum value of type OffscreenRenderingContextType.`);
      }
      if (r.detached) throw fail('InvalidStateError', `${what}: OffscreenCanvas object is detached.`);
      if (type === 'webgl' || type === 'webgl2') return offscreenWebgl(this, r, type === 'webgl2' ? 2 : 1, options);
      if (type !== '2d') return null;
      if (r.context && contexts.get(r.context).gl) return null;
      if (!r.context) r.context = makeContext(OffscreenCanvasRenderingContext2D.prototype, null, r, options);
      return r.context;
    }
    transferToImageBitmap() {
      const what = "Failed to execute 'transferToImageBitmap' on 'OffscreenCanvas'";
      const r = recordOf(this, what);
      if (r.detached) throw fail('InvalidStateError', `${what}: Cannot transfer an ImageBitmap from a detached OffscreenCanvas.`);
      if (!r.context) throw fail('InvalidStateError', `${what}: Cannot transfer an ImageBitmap from an OffscreenCanvas with no context.`);
      const s = contexts.get(r.context);
      // A WebGL context's drawing buffer, then cleared as one presented is (unless preserveDrawingBuffer).
      if (s.gl) {
        const [w, h] = canvasSizeOf(s);
        const px = s.gl.take();
        return makeImageBitmap(px ? copyPixels(px, w * h * 4) : null, w, h, s.clean);
      }
      const px = bitmapOf(s);
      const bitmap = makeImageBitmap(px ? copyPixels(px, s.w * s.h * 4) : null, s.w, s.h, s.clean);
      // The canvas starts over from a transparent bitmap.
      if (px) { s.made = false; bitmapOf(s); }
      changed(r.context);
      return bitmap;
    }
    convertToBlob(options) {
      const what = "Failed to execute 'convertToBlob' on 'OffscreenCanvas'";
      return new Promise((resolve, reject) => {
        const r = recordOf(this, what);
        if (r.detached) throw fail('InvalidStateError', `${what}: OffscreenCanvas object is detached.`);
        const s = r.context && contexts.get(r.context);
        const o = options && typeof options === 'object' ? options : {};
        const kind = imageKind(o.type === undefined ? 'image/png' : o.type), quality = imageQuality(o.quality), px = s ? bitmapOf(s) : null;
        if (s && !s.clean) throw fail('SecurityError', `${what}: Tainted OffscreenCanvas may not be exported.`);
        if (!r.width || !r.height) throw fail('IndexSizeError', `${what}: The size of the OffscreenCanvas is zero.`);
        const file = encodeBitmap(px, r.width, r.height, kind, quality, false, what);
        if (!file) throw fail('EncodingError', `${what}: Encoding of the OffscreenCanvas failed.`);
        resolve(new Blob([new Uint8Array(file[0])], { type: file[1] }));
        void reject;
      });
    }
  }
  changedAtHome('OffscreenCanvas', OffscreenCanvas, offscreenSlots);
  defineHandlers(OffscreenCanvas.prototype, ['contextlost', 'contextrestored']);
  // An OffscreenCanvas transferred within this realm (a MessageChannel's transfer list): a new object with its record,
  // the old one detached. Throws as structured transfer does.
  function transferOffscreen(o) {
    const r = offscreenSlots.get(o);
    if (r.detached) throw fail('DataCloneError', 'An OffscreenCanvas could not be transferred because it was detached.');
    if (r.context) throw fail('InvalidStateError', 'An OffscreenCanvas could not be transferred because it had a rendering context.');
    const moved = new OffscreenCanvas(0, 0);
    offscreenSlots.set(moved, r);
    r.object = moved;
    offscreenSlots.set(o, { width: 0, height: 0, context: null, placeholder: null, placeholderPort: null, object: o, detached: true });
    return moved;
  }
  // An OffscreenCanvas transferred to another realm (0865-workers.js, once the message is posted): this object
  // detached. Its record stays its placeholder element's, when it has one here: the frames the other realm draws come
  // to it (showFrame). The other realm has a new OffscreenCanvas of its own (adoptOffscreen), never this record.
  function detachOffscreen(o) {
    const r = offscreenSlots.get(o);
    offscreenSlots.set(o, { width: 0, height: 0, context: null, placeholder: null, placeholderPort: null, object: o, detached: true });
    r.object = null;
    r.placeholderPort = null;
  }
  // An OffscreenCanvas of this realm's made of one another realm transferred (0865-workers.js): its size, and the native
  // port its frames go to when it shows in a canvas element of another realm.
  function adoptOffscreen(width, height, port) {
    const o = new OffscreenCanvas(width, height);
    offscreenSlots.get(o).placeholderPort = port;
    return o;
  }

  // ---- ImageBitmap and createImageBitmap. ----
  const bitmapSlots = canvasSlots();
  const bitmapOfImage = (b, what) => {
    const s = bitmapSlots.get(b);
    if (!s) throw new TypeError(`${what}: Illegal invocation`);
    return s;
  };
  class ImageBitmap {
    constructor() { throw new TypeError('Illegal constructor'); }
    get width() { return bitmapOfImage(this, 'width').w; }
    get height() { return bitmapOfImage(this, 'height').h; }
    close() { const s = bitmapOfImage(this, 'close'); s.px = null; s.w = 0; s.h = 0; }
  }
  function makeImageBitmap(px, w, h, clean) {
    const b = Object.create(ImageBitmap.prototype);
    if (!px && w && h) px = pixelArray(w, h, 'ImageBitmap');
    bitmapSlots.set(b, { __proto__: null, px, w, h, clean });
    return b;
  }
  // An ImageBitmap for another realm: cloned (its pixels copied), or transferred (the old one closed).
  function cloneBitmap(b, transfer) {
    const s = bitmapSlots.get(b);
    if (!s.px) throw fail('DataCloneError', 'An ImageBitmap could not be cloned because it was detached.');
    const out = makeImageBitmap(transfer ? s.px : copyPixels(s.px, s.w * s.h * 4), s.w, s.h, s.clean);
    if (transfer) { s.px = null; s.w = 0; s.h = 0; }
    return out;
  }
  // A Blob's image as createImageBitmap takes it (image_bitmap_factories.cc: decoded, turned by its EXIF orientation
  // as "from-image" asks), its pixels its own; InvalidStateError as Blink's when it is no image the bridge decodes (an
  // SVG among them) or its pixels cannot be had.
  function blobImageSource(blob, what) {
    const record = blobData.get(blob);
    const bytes = record ? record.bytes : null;
    const info = bytes && bytes.length ? imageInfoOf(bytes) : null;
    if (!info || !info[0] || !info[1]) throw fail('InvalidStateError', `${what}: The source image could not be decoded.`);
    let px;
    try { px = pixelArray(info[0], info[1], what); } catch { throw fail('InvalidStateError', `${what}: The ImageBitmap could not be allocated.`); }
    if (!N.imageDecode(bytes, px)) throw fail('InvalidStateError', `${what}: The source image could not be decoded.`);
    return sourceOf(px, info[0], info[1], true, false, false, true);
  }
  function createImageBitmap(image, ...rest) {
    const what = "Failed to execute 'createImageBitmap' on 'Window'";
    return new Promise((resolve) => {
      if (arguments.length < 1) throw new TypeError(`${what}: 1 argument required, but only 0 present.`);
      let crop = null, options = {};
      if (rest.length >= 4) {
        crop = rest.slice(0, 4).map((v) => v | 0);
        options = rest[4];
        if (!crop[2]) throw new RangeError(`${what}: The crop rect width is 0.`);
        if (!crop[3]) throw new RangeError(`${what}: The crop rect height is 0.`);
      } else if (rest.length === 1) {
        options = rest[0];
      } else if (rest.length > 1) {
        throw new TypeError(`${what}: Valid arities are: [1, 2, 5, 6], but ${arguments.length} arguments provided.`);
      }
      options = options && typeof options === 'object' ? options : {};
      // (The page's options read before the image: one's getter may draw on the very canvas asked for.)
      const width = options.resizeWidth === undefined ? undefined : enforceSize(options.resizeWidth, what);
      const height = options.resizeHeight === undefined ? undefined : enforceSize(options.resizeHeight, what);
      const flip = options.imageOrientation === 'flipY';
      if (drawing.now) throw busyDrawing(what);
      drawing.now = true;
      let bitmap;
      try { bitmap = croppedBitmap(image, crop, width, height, flip, what); } finally { drawing.now = false; }
      resolve(bitmap);
    });
  }
  // The size of a bitmap of a rectangle `w` by `h`, `width` by `height` asked for: one alone keeps the rectangle's ratio.
  const bitmapSize = (w, h, width, height) => [width ?? (height === undefined ? w : Math.ceil(w * height / h)), height ?? (width === undefined ? h : Math.ceil(h * width / w))];
  // An SVG image's source for a bitmap: the rectangle asked for, drawn at the size asked for. One that does not say its size has
  // none but that.
  function svgBitmap(src, crop, width, height, what) {
    const { svg } = src, sized = svg.width >= 0 && svg.height >= 0;
    if (!sized && (width === undefined || height === undefined)) throw fail('InvalidStateError', `${what}: The image element contains an SVG image without natural dimensions, and no resize options are specified.`);
    const iw = sized ? svg.width : width, ih = sized ? svg.height : height, w = Math.round(iw), h = Math.round(ih);
    if (!w || !h) throw fail('InvalidStateError', `${what}: The image source's ${w ? 'height' : 'width'} is 0.`);
    const [x, y, cw, ch] = crop ? normRect(...crop) : [0, 0, w, h], [rw, rh] = bitmapSize(cw, ch, width, height);
    if (!rw || !rh) throw fail('InvalidStateError', `${what}: The resize width or height is 0.`);
    const e = svg.pixels(svg, iw, ih, rw, rh, x * iw / w, y * ih / h, (x + cw) * iw / w, (y + ch) * ih / h, false);
    return sourceOf(e ? e.px : null, rw, rh, src.clean && !(e && e.foreign), false, false, e !== null);
  }
  // createImageBitmap's: the image's pixels in the rectangle `crop` ([x, y, w, h], null for all of it) at `width` by
  // `height` (undefined, the rectangle's), each the nearest pixel's.
  function croppedBitmap(image, crop, width, height, flip, what) {
    let src;
    if (imageDataSlots.has(image)) {
      const d = imageDataSlots.get(image);
      if (slotApply(PX.byteLength, d.data, []) !== d.width * d.height * 4) throw fail('InvalidStateError', `${what}: The source data has been detached.`);
      src = sourceOf(d.data, d.width, d.height, true, false, true, false);
    } else if (image instanceof Blob) {
      src = blobImageSource(image, what);
    } else {
      src = imageSource(image, what);
      if (src && src.svg) {
        src = svgBitmap(src, crop, width, height, what);
        crop = null;
        width = height = undefined;
      }
    }
    if (!src || (!src.px && !src.w)) throw fail('InvalidStateError', `${what}: The source image could not be decoded.`);
    const [cx, cy, cw, ch] = crop ? normRect(...crop) : [0, 0, src.w, src.h];
    const [rw, rh] = bitmapSize(cw, ch, width, height);
    if (!rw || !rh) throw fail('InvalidStateError', `${what}: The resize width or height is 0.`);
    // (A Blob's pixels, or an SVG image's, made for this bitmap alone, are its own when nothing is cropped, scaled or flipped.)
    if (src.own && !crop && rw === src.w && rh === src.h && !flip) return makeImageBitmap(src.px, rw, rh, src.clean);
    const opx = pixelArray(rw, rh, what), spx = src.px;
    if (spx) {
      for (let y = 0; y < rh; y++) {
        const sy = cy + Math.floor(((flip ? rh - 1 - y : y) + 0.5) * ch / rh);
        if (sy < 0 || sy >= src.h) continue;
        for (let x = 0; x < rw; x++) {
          const sx = cx + Math.floor((x + 0.5) * cw / rw);
          if (sx < 0 || sx >= src.w) continue;
          const i = (y * rw + x) * 4, k = (sy * src.w + sx) * 4;
          opx[i] = spx[k]; opx[i + 1] = spx[k + 1]; opx[i + 2] = spx[k + 2]; opx[i + 3] = spx[k + 3];
        }
      }
    }
    return makeImageBitmap(opx, rw, rh, src.clean);
  }

  // ---- The canvas element. ----
  // Its context, and the OffscreenCanvas its control goes to (of its document's realm, whichever realm's function asks).
  canvasHome.contextFor = (element, type, options) => {
    if (type === 'webgl' || type === 'experimental-webgl' || type === 'webgl2') return webglContext(element, type === 'webgl2' ? 2 : 1, options);
    if (type !== '2d') return null;
    let ctx = elementContexts.get(element);
    if (ctx && contexts.get(ctx).gl) return null;
    if (!ctx) elementContexts.set(element, (ctx = makeContext(CanvasRenderingContext2D.prototype, element, null, options)));
    return ctx;
  };
  canvasHome.offscreenFor = (element) => {
    const [w, h] = canvasSize(element);
    const offscreen = new OffscreenCanvas(w, h);
    const record = offscreenSlots.get(offscreen);
    record.placeholder = element;
    placeholders.set(element, record);
    return offscreen;
  };
  iface('HTMLCanvasElement', 'canvas', (c) => {
    reflect(c, 'width:n height:n', { width: 300, height: 150 });
    // A placeholder's size is its OffscreenCanvas's: setting it throws.
    for (const p of ['width', 'height']) {
      const d = Object.getOwnPropertyDescriptor(c.prototype, p);
      Object.defineProperty(c.prototype, p, {
        get: d.get,
        set(v) {
          if (placeholders.has(this)) throw fail('InvalidStateError', `Failed to set the '${p}' property on 'HTMLCanvasElement': Cannot resize canvas after call to transferControlToOffscreen().`);
          d.set.call(this, v);
        },
        enumerable: true,
        configurable: true,
      });
    }
    c.prototype.getContext = function getContext(type, options) {
      const what = "Failed to execute 'getContext' on 'HTMLCanvasElement'";
      if (!isHtml(this[ID], 'canvas')) throw new TypeError('Illegal invocation');
      if (arguments.length < 1) throw new TypeError(`${what}: 1 argument required, but only 0 present.`);
      if (placeholders.has(this)) throw fail('InvalidStateError', `${what}: Cannot get context from a canvas that has transferred its control to offscreen.`);
      return homeOf(this[ID]).contextFor(this, String(type), options);
    };
    c.prototype.toDataURL = function toDataURL(type = 'image/png', quality) {
      const what = "Failed to execute 'toDataURL' on 'HTMLCanvasElement'";
      if (!isHtml(this[ID], 'canvas')) throw new TypeError('Illegal invocation');
      const kind = imageKind(type), b = elementBitmap(this);
      if (!b.clean) throw fail('SecurityError', `${what}: Tainted canvases may not be exported.`);
      const file = encodeBitmap(b.px, b.w, b.h, kind, imageQuality(quality), true, what);
      return file ? `data:${file[1]};base64,${file[0]}` : 'data:,';
    };
    c.prototype.toBlob = function toBlob(callback, type = 'image/png', quality) {
      const what = "Failed to execute 'toBlob' on 'HTMLCanvasElement'";
      if (!isHtml(this[ID], 'canvas')) throw new TypeError('Illegal invocation');
      if (typeof callback !== 'function') throw new TypeError(`${what}: The callback provided as parameter 1 is not a function.`);
      const kind = imageKind(type), b = elementBitmap(this);
      if (!b.clean) throw fail('SecurityError', `${what}: Tainted canvases may not be exported.`);
      // The bitmap as it is now (encoded at once), given in a task.
      const file = encodeBitmap(b.px, b.w, b.h, kind, imageQuality(quality), false, what);
      const blob = file ? new Blob([new Uint8Array(file[0])], { type: file[1] }) : null;
      queueTask(() => callback.call(undefined, blob));
    };
    c.prototype.transferControlToOffscreen = function transferControlToOffscreen() {
      const what = "Failed to execute 'transferControlToOffscreen' on 'HTMLCanvasElement'";
      if (!isHtml(this[ID], 'canvas')) throw new TypeError('Illegal invocation');
      if (elementContexts.has(this)) throw fail('InvalidStateError', `${what}: Cannot transfer control from a canvas that has a rendering context.`);
      if (placeholders.has(this)) throw fail('InvalidStateError', `${what}: Cannot transfer control from a canvas for more than one time.`);
      return homeOf(this[ID]).offscreenFor(this);
    };
  });
  // Setting a canvas's width or height (to any value) resets its bitmap.
  {
    const previous = attributeSteps;
    attributeSteps = (e, local, ns, old, value) => {
      previous(e, local, ns, old, value);
      if (ns !== null || (local !== 'width' && local !== 'height') || !isHtml(e, 'canvas')) return;
      const ctx = elementContexts.get(wrap(e));
      if (ctx) { resetContext(contexts.get(ctx)); changed(ctx); }
    };
  }
