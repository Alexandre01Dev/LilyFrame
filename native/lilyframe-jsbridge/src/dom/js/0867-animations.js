  // ---- Web Animations 1 (drafts.csswg.org/web-animations-1), as Chromium ships it (animation.cc, keyframe_effect.cc,
  // effect_input.cc, timing_input.cc, document_timeline.cc): the timelines, the effects and their timing, the
  // Animation's state machine with its promises and events, getAnimations. What an effect draws is the host's: its
  // keyframes are sent as `anim` records (`hostAnimation`, 09-host.js) and compiled there as the page's @keyframes are,
  // then run by the host's runner with the CSS animations (lilyframe-host's motion.rs), at the time state this file
  // keeps (start time, hold time, rate). The timing model (§4.8) is here too, for getComputedTiming and the finished
  // state; the interpolation is the host's alone. ----
  // Declared by an earlier file of this one scope (lib.rs concatenates the files), assigned here:
  /* global renderingWanted:writable, frameDue:writable */

  // An animation's record to the host ({o:'anim', k:'set'|'state'|'cancel', …}), and the node id of the element it
  // targets for a `set` (0 otherwise): false when the element is not in this realm's document yet (sent later).
  let hostAnimation = (_id, _record) => false;

  const NativePromise = Promise;
  const promiseThen = Promise.prototype.then;
  const enqueueMicrotask = G.queueMicrotask;
  const markHandled = (p) => { void Reflect.apply(promiseThen, p, [undefined, () => {}]); return p; };
  // A promise with its settling functions (WA's "current ready promise", "current finished promise").
  function newPromise() {
    const d = { promise: null, resolve: null, reject: null, settled: false };
    d.promise = new NativePromise((resolve, reject) => { d.resolve = resolve; d.reject = reject; });
    return d;
  }
  const settlePromise = (d, value) => { if (!d.settled) { d.settled = true; d.resolve(value); } };
  const abortError = () => new DOMException('The user aborted a request.', 'AbortError');

  // ---- Easing functions (CSS Easing 1 and 2), parsed, serialized and evaluated as Chromium does
  // (timing_function.cc). The before flag (§3.1.1) is the steps'. ----

  const CSS_NUMBER = /^[+-]?(?:\d+(?:\.\d+)?|\.\d+)(?:e[+-]?\d+)?$/i;
  const cssNumber = (s) => (CSS_NUMBER.test(s) ? +s : Number.NaN);
  // WTF::String::Number: six significant digits, no trailing zeros.
  const numberText = (n) => String(+(+n).toPrecision(6));
  function cubicBezier(x1, y1, x2, y2) {
    const cx = 3 * x1, bx = 3 * (x2 - x1) - cx, ax = 1 - cx - bx;
    const cy = 3 * y1, by = 3 * (y2 - y1) - cy, ay = 1 - cy - by;
    const sampleX = (t) => ((ax * t + bx) * t + cx) * t;
    const sampleY = (t) => ((ay * t + by) * t + cy) * t;
    const slopeX = (t) => (3 * ax * t + 2 * bx) * t + cx;
    const solve = (x) => {
      let t = x;
      for (let i = 0; i < 8; i++) {
        const e = sampleX(t) - x;
        if (Math.abs(e) < 1e-7) return t;
        const d = slopeX(t);
        if (Math.abs(d) < 1e-6) break;
        t -= e / d;
      }
      let lo = 0, hi = 1;
      t = x;
      while (hi - lo > 1e-9) {
        const v = sampleX(t);
        if (Math.abs(v - x) < 1e-7) return t;
        if (x > v) lo = t; else hi = t;
        t = (hi + lo) / 2;
      }
      return t;
    };
    // Past its ends, along its end tangents (gfx::CubicBezier, as the host's Easing::at_flagged).
    const start = x1 > 0 ? y1 / x1 : y1 === 0 && x2 > 0 ? y2 / x2 : y1 === 0 && y2 === 0 ? 1 : 0;
    const end = x2 < 1 ? (y2 - 1) / (x2 - 1) : y2 === 1 && x1 < 1 ? (y1 - 1) / (x1 - 1) : y2 === 1 && y1 === 1 ? 1 : 0;
    return (x) => (x <= 0 ? start * x : x >= 1 ? 1 + end * (x - 1) : sampleY(solve(x)));
  }
  function stepsFunction(n, position) {
    const jumps = position === 'jump-both' ? n + 1 : position === 'jump-none' ? n - 1 : n;
    const early = position === 'start' || position === 'jump-start' || position === 'jump-both';
    return (x, before) => {
      let step = Math.floor(x * n) + (early ? 1 : 0);
      if (before && (x * n) % 1 === 0) step -= 1;
      if (x >= 0 && step < 0) step = 0;
      if (x <= 1 && step > jumps) step = jumps;
      return step / jumps;
    };
  }
  // linear(<linear-stop>#): its control points, canonicalized (CSS Easing 2 §2.1.2); null when it is not one.
  function linearPoints(args) {
    if (args.length < 2) return null;
    const points = [];
    for (const arg of args) {
      const parts = arg.split(/\s+/).filter(Boolean);
      let y = null;
      const xs = [];
      for (const p of parts) {
        if (p.endsWith('%')) {
          const v = cssNumber(p.slice(0, -1));
          if (numberIsNaN(v)) return null;
          xs.push(v / 100);
        } else {
          if (y !== null) return null;
          y = cssNumber(p);
          if (numberIsNaN(y)) return null;
        }
      }
      if (y === null || xs.length > 2) return null;
      if (xs.length === 0) points.push({ x: null, y });
      for (const x of xs) points.push({ x, y });
    }
    if (points[0].x === null) points[0].x = 0;
    if (points[points.length - 1].x === null) points[points.length - 1].x = 1;
    let largest = -Infinity;
    for (const p of points) if (p.x !== null) { if (p.x < largest) p.x = largest; largest = p.x; }
    for (let i = 1; i < points.length; i++) {
      if (points[i].x !== null) continue;
      let j = i;
      while (points[j].x === null) j++;
      const a = points[i - 1].x, b = points[j].x;
      for (let k = i; k < j; k++) points[k].x = a + ((b - a) * (k - i + 1)) / (j - i + 1);
      i = j;
    }
    return points;
  }
  function linearFunction(points) {
    return (x) => {
      let a = 0;
      for (let i = 0; i < points.length; i++) if (points[i].x <= x) a = i;
      if (a === points.length - 1) a--;
      const p = points[a], q = points[a + 1];
      if (p.x === q.x) return q.y;
      return p.y + ((x - p.x) / (q.x - p.x)) * (q.y - p.y);
    };
  }
  const LINEAR = Object.freeze({ text: 'linear', at: (x) => x });
  const BEZIER_KEYWORDS = { ease: [0.25, 0.1, 0.25, 1], 'ease-in': [0.42, 0, 1, 1], 'ease-out': [0, 0, 0.58, 1], 'ease-in-out': [0.42, 0, 0.58, 1] };
  const easingCache = new Map();
  // An easing function from its CSS text: { text (serialized as Chromium does), at(x, before) }; null when invalid.
  function parseEasing(input) {
    const s = input.trim().toLowerCase();
    let e = easingCache.get(s);
    if (e !== undefined) return e;
    e = parseEasingText(s);
    if (easingCache.size < 256) easingCache.set(s, e);
    return e;
  }
  function parseEasingText(s) {
    if (s === 'linear') return LINEAR;
    if (Object.prototype.hasOwnProperty.call(BEZIER_KEYWORDS, s)) return Object.freeze({ text: s, at: cubicBezier(...BEZIER_KEYWORDS[s]) });
    if (s === 'step-start') return Object.freeze({ text: 'steps(1, start)', at: stepsFunction(1, 'start') });
    if (s === 'step-end') return Object.freeze({ text: 'steps(1)', at: stepsFunction(1, 'end') });
    const m = /^([a-z-]+)\(([^()]*)\)$/.exec(s);
    if (!m) return null;
    const args = m[2].split(',').map((a) => a.trim());
    if (m[1] === 'cubic-bezier') {
      if (args.length !== 4) return null;
      const v = args.map(cssNumber);
      if (v.some((x) => numberIsNaN(x)) || v[0] < 0 || v[0] > 1 || v[2] < 0 || v[2] > 1) return null;
      return Object.freeze({ text: `cubic-bezier(${v.map(numberText).join(', ')})`, at: cubicBezier(v[0], v[1], v[2], v[3]) });
    }
    if (m[1] === 'steps') {
      if (args.length < 1 || args.length > 2 || !/^\+?\d+$/.test(args[0])) return null;
      const n = +args[0];
      const position = args.length === 2 ? args[1] : 'end';
      if (!['start', 'end', 'jump-start', 'jump-end', 'jump-none', 'jump-both'].includes(position)) return null;
      if (n < 1 || (position === 'jump-none' && n < 2)) return null;
      const shown = position === 'end' || position === 'jump-end' ? '' : ', ' + position;
      return Object.freeze({ text: `steps(${n}${shown})`, at: stepsFunction(n, position) });
    }
    if (m[1] === 'linear') {
      const points = linearPoints(args);
      if (!points) return null;
      return Object.freeze({ text: `linear(${points.map((p) => `${numberText(p.y)} ${numberText(p.x * 100)}%`).join(', ')})`, at: linearFunction(points) });
    }
    return null;
  }

  // ---- WebIDL conversions, with Chromium's messages. ----

  const failed = (what, on) => `Failed to ${what} on '${on}': `;
  const constructing = (on) => `Failed to construct '${on}': `;
  function restrictedDouble(v, ctx) {
    const n = +v;
    if (!Number.isFinite(n)) throw new TypeError(ctx + 'The provided double value is non-finite.');
    return n;
  }
  function enumValue(v, values, type, ctx) {
    const s = hostText(v);
    if (!values.includes(s)) throw new TypeError(`${ctx}The provided value '${s}' is not a valid enum value of type ${type}.`);
    return s;
  }
  const FILLS = ['none', 'forwards', 'backwards', 'both', 'auto'];
  const DIRECTIONS = ['normal', 'reverse', 'alternate', 'alternate-reverse'];
  const COMPOSITES = ['replace', 'add', 'accumulate'];
  const COMPOSITES_OR_AUTO = ['replace', 'add', 'accumulate', 'auto'];
  const isObject = (v) => v !== null && (typeof v === 'object' || typeof v === 'function');
  function dictionary(v, type, ctx) {
    if (v === undefined || v === null) return null;
    if (!isObject(v)) throw new TypeError(`${ctx}The provided value is not of type '${type}'.`);
    return v;
  }
  // An EffectTiming (or OptionalEffectTiming) dictionary's members present in `input`, read in WebIDL's order.
  function readTiming(input, ctx, out = {}) {
    if (input === null) return out;
    let v = input.delay;
    if (v !== undefined) out.delay = restrictedDouble(v, ctx);
    v = input.direction;
    if (v !== undefined) out.direction = enumValue(v, DIRECTIONS, 'PlaybackDirection', ctx);
    v = input.duration;
    if (v !== undefined) out.duration = typeof v === 'number' ? v : hostText(v);
    v = input.easing;
    if (v !== undefined) out.easing = hostText(v);
    v = input.endDelay;
    if (v !== undefined) out.endDelay = restrictedDouble(v, ctx);
    v = input.fill;
    if (v !== undefined) out.fill = enumValue(v, FILLS, 'FillMode', ctx);
    v = input.iterationStart;
    if (v !== undefined) out.iterationStart = restrictedDouble(v, ctx);
    v = input.iterations;
    if (v !== undefined) out.iterations = +v;
    return out;
  }
  // WA's "update the timing properties of an animation effect": checked whole, then assigned.
  function updateTimingOf(timing, input, ctx) {
    if (input.iterationStart !== undefined && input.iterationStart < 0) throw new TypeError(ctx + 'iterationStart must be non-negative.');
    if (input.iterations !== undefined && (input.iterations < 0 || Number.isNaN(input.iterations))) throw new TypeError(ctx + 'iterationCount must be non-negative.');
    if (input.duration !== undefined) {
      const d = input.duration;
      if (typeof d === 'string' ? d !== 'auto' : d < 0 || numberIsNaN(d)) throw new TypeError(ctx + 'duration must be non-negative or auto.');
    }
    let easing;
    if (input.easing !== undefined) {
      easing = parseEasing(input.easing);
      if (!easing) throw new TypeError(`${ctx}'${input.easing}' is not a valid value for easing`);
    }
    for (const k of ['delay', 'direction', 'duration', 'endDelay', 'fill', 'iterationStart', 'iterations']) if (input[k] !== undefined) timing[k] = input[k];
    if (easing) timing.easing = easing;
  }
  const defaultTiming = () => ({ delay: 0, direction: 'normal', duration: 'auto', easing: LINEAR, endDelay: 0, fill: 'auto', iterationStart: 0, iterations: 1 });

  // ---- The timing model (WA §4.8), for an effect at a local time, its animation's playback rate giving the
  // animation direction. ----

  function effectTimes(t) {
    const duration = t.duration === 'auto' ? 0 : t.duration;
    const active = duration === 0 || t.iterations === 0 ? 0 : duration * t.iterations;
    return { duration, active, end: Math.max(t.delay + active + t.endDelay, 0) };
  }
  function timingAt(t, local, rate) {
    const { duration, active, end } = effectTimes(t);
    const r = { duration, active, end, local, phase: 'idle', activeTime: null, iteration: null, progress: null };
    if (local === null) return r;
    const beforeActive = Math.max(Math.min(t.delay, end), 0);
    const activeAfter = Math.max(Math.min(t.delay + active, end), 0);
    const backwards = rate < 0;
    if (local < beforeActive || (backwards && local === beforeActive)) r.phase = 'before';
    else if (local > activeAfter || (!backwards && local === activeAfter)) r.phase = 'after';
    else r.phase = 'active';
    const fill = t.fill === 'auto' ? 'none' : t.fill;
    if (r.phase === 'before') r.activeTime = fill === 'backwards' || fill === 'both' ? Math.max(local - t.delay, 0) : null;
    else if (r.phase === 'active') r.activeTime = local - t.delay;
    else r.activeTime = fill === 'forwards' || fill === 'both' ? Math.max(Math.min(local - t.delay, active), 0) : null;
    if (r.activeTime === null) return r;
    let overall = duration === 0 ? (r.phase === 'before' ? 0 : t.iterations) : r.activeTime / duration;
    overall += t.iterationStart;
    let simple = overall === Infinity ? t.iterationStart % 1 : overall % 1;
    if (simple === 0 && (r.phase === 'active' || r.phase === 'after') && r.activeTime === active && t.iterations !== 0) simple = 1;
    r.iteration = r.phase === 'after' && t.iterations === Infinity ? Infinity : simple === 1 ? Math.floor(overall) - 1 : Math.floor(overall);
    let d = r.iteration;
    if (t.direction === 'alternate-reverse') d += 1;
    const forwards = t.direction === 'normal' || ((t.direction === 'alternate' || t.direction === 'alternate-reverse') && (d === Infinity || d % 2 === 0));
    const directed = forwards ? simple : 1 - simple;
    const before = (r.phase === 'before' && forwards) || (r.phase === 'after' && !forwards);
    r.progress = t.easing.at(directed, before);
    return r;
  }

  // ---- Timelines. ----

  const timelines = new WeakMap(); // timeline -> { document, origin }
  let constructTimeline = 0;
  // The document timeline's time (ms since the time origin, as performance.now and the animation frames give it): the
  // time of the frame the pump ran, for the rest of that pump; else the pump's (a frame from now, as Blink's
  // AnimationClock estimates it outside frames). Constant within a task, never going back.
  let frameTimelineClock = -1, frameTimelineTime = 0, lastTimelineTime = 0;
  function documentTime() {
    let t = frameTimelineClock === clock ? frameTimelineTime : clock + PAGE_TIME_OFFSET;
    if (t < lastTimelineTime) t = lastTimelineTime;
    lastTimelineTime = t;
    return t;
  }
  // A timeline's current time: null for one of a document without a browsing context (DOMParser's, a template's).
  function timelineTime(timeline) {
    if (timeline === null) return null;
    const t = timelines.get(timeline);
    return t.document === N.main() ? documentTime() - t.origin : null;
  }
  class AnimationTimeline {
    constructor() {
      if (!constructTimeline) throw new TypeError('Illegal constructor');
      timelines.set(this, { document: N.main(), origin: 0 });
    }
    get currentTime() {
      if (!timelines.has(this)) throw new TypeError('Illegal invocation');
      return timelineTime(this);
    }
    get duration() {
      if (!timelines.has(this)) throw new TypeError('Illegal invocation');
      return null;
    }
  }
  class DocumentTimeline extends AnimationTimeline {
    constructor(options = undefined) {
      const ctx = constructing('DocumentTimeline');
      options = dictionary(options, 'DocumentTimelineOptions', ctx);
      const origin = options && options.originTime !== undefined ? restrictedDouble(options.originTime, ctx) : 0;
      constructTimeline++;
      try { super(); } finally { constructTimeline--; }
      timelines.get(this).origin = origin;
    }
  }
  const documentTimelines = new Map(); // document id -> its default timeline
  function documentTimeline(doc) {
    let t = documentTimelines.get(doc);
    if (!t) {
      constructTimeline++;
      try { t = new DocumentTimeline(); } finally { constructTimeline--; }
      timelines.get(t).document = doc;
      documentTimelines.set(doc, t);
    }
    return t;
  }

  // ---- Effects. ----

  const effects = new WeakMap(); // effect -> { timing, animation, target, pseudo, composite, keyframes }
  let constructEffect = 0;
  function effectOf(e, what) {
    const s = effects.get(e);
    if (!s) throw new TypeError(`Failed to execute '${what}' on 'AnimationEffect': Illegal invocation`);
    return s;
  }
  const effectRate = (s) => (s.animation ? anims.get(s.animation).rate : 1);
  const effectLocal = (s) => (s.animation ? currentTime(anims.get(s.animation)) : null);
  class AnimationEffect {
    constructor() {
      if (!constructEffect) throw new TypeError('Illegal constructor');
      effects.set(this, { timing: defaultTiming(), animation: null, target: 0, pseudo: null, composite: 'replace', keyframes: [] });
    }
    getTiming() {
      const t = effectOf(this, 'getTiming').timing;
      return { delay: t.delay, direction: t.direction, duration: t.duration, easing: t.easing.text, endDelay: t.endDelay, fill: t.fill,
        iterationStart: t.iterationStart, iterations: t.iterations };
    }
    getComputedTiming() {
      const s = effectOf(this, 'getComputedTiming');
      const t = s.timing;
      const r = timingAt(t, effectLocal(s), effectRate(s));
      return { delay: t.delay, direction: t.direction, duration: r.duration, easing: t.easing.text, endDelay: t.endDelay,
        fill: t.fill === 'auto' ? 'none' : t.fill, iterationStart: t.iterationStart, iterations: t.iterations,
        activeDuration: r.active, currentIteration: r.iteration, endTime: r.end, localTime: r.local, progress: r.progress };
    }
    updateTiming(timing = undefined) {
      const s = effectOf(this, 'updateTiming');
      const ctx = failed("execute 'updateTiming'", 'AnimationEffect');
      updateTimingOf(s.timing, readTiming(dictionary(timing, 'OptionalEffectTiming', ctx), ctx), ctx);
      if (s.animation) {
        const a = anims.get(s.animation);
        effectChanged(a);
        updateFinishedState(a, false, false);
        animationTouched(a);
      }
    }
  }

  // The properties a keyframe may animate, by IDL name (camelCase; cssFloat, cssOffset): Blink's
  // KeyframeAttributeToCSSProperty less what CSSAnimations::IsAnimationAffectingProperty refuses. Custom properties
  // (--x) too.
  const NOT_ANIMATABLE = new Set(['all', 'contain', 'container', 'container-name', 'container-type', 'direction', 'text-combine-upright',
    'text-orientation', 'unicode-bidi', 'will-change', 'writing-mode']);
  const KEYFRAME_PROPERTIES = new Map();
  for (const p of CSS_PROPERTIES) {
    if (p.startsWith('-') || p.startsWith('animation') || p.startsWith('transition') || NOT_ANIMATABLE.has(p)) continue;
    KEYFRAME_PROPERTIES.set(p === 'float' ? 'cssFloat' : p === 'offset' ? 'cssOffset' : camel(p), p);
  }
  for (const [old, { name }] of RENAMED) if (!old.startsWith('-')) KEYFRAME_PROPERTIES.set(camel(old), name); // (`gridGap`)
  const propertyIdl = (css) => (css.startsWith('--') ? css : css === 'float' ? 'cssFloat' : css === 'offset' ? 'cssOffset' : camel(css));
  const isIterable = (v) => isObject(v) && v[Symbol.iterator] !== undefined && v[Symbol.iterator] !== null;
  function iterateWith(object, method, fn) {
    if (typeof method !== 'function') throw new TypeError('The object must have a callable @@iterator property.');
    const it = Reflect.apply(method, object, []);
    if (!isObject(it)) throw new TypeError('Result of the Symbol.iterator method is not an object');
    const next = it.next;
    for (;;) {
      const r = Reflect.apply(next, it, []);
      if (!isObject(r)) throw new TypeError('Iterator result is not an object');
      if (r.done) return;
      fn(r.value);
    }
  }
  const sequenceOf = (v, convert) => { const out = []; iterateWith(v, v[Symbol.iterator], (x) => out.push(convert(x))); return out; };
  // A value CSS takes for a property, as the host's compiler parses it (css.supports); kept when the host says
  // nothing. (Blink discards a keyframe's invalid values.)
  function validValue(css, value) {
    if (css.startsWith('--')) return true;
    const asked = hostJson('css.supports', hostStringify({ property: css, value }));
    return asked !== false;
  }
  // WA's "process a keyframe-like object": BaseKeyframe's members (composite, easing, offset: WebIDL's order), then
  // the animatable properties in code point order, each read once.
  function keyframeLike(input, lists, ctx) {
    const out = { offset: null, easing: lists ? [] : 'linear', composite: lists ? [] : 'auto', props: [] };
    if (input === null || input === undefined) return out;
    let v = input.composite;
    if (v !== undefined) out.composite = lists && isIterable(v) ? sequenceOf(v, (x) => enumValue(x, COMPOSITES_OR_AUTO, 'CompositeOperationOrAuto', ctx))
      : enumValue(v, COMPOSITES_OR_AUTO, 'CompositeOperationOrAuto', ctx);
    v = input.easing;
    if (v !== undefined) out.easing = lists && isIterable(v) ? sequenceOf(v, hostText) : hostText(v);
    v = input.offset;
    const offset = (x) => (x === null || x === undefined ? null : restrictedDouble(x, ctx));
    if (v !== undefined) out.offset = lists && isIterable(v) ? sequenceOf(v, offset) : v === null ? null : restrictedDouble(v, ctx);
    const names = Object.keys(input).filter((k) => k.startsWith('--') || KEYFRAME_PROPERTIES.has(k));
    names.sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
    for (const name of names) {
      const raw = input[name];
      const values = lists && isIterable(raw) ? sequenceOf(raw, hostText) : hostText(raw);
      out.props.push([name, name.startsWith('--') ? name : KEYFRAME_PROPERTIES.get(name), values]);
    }
    return out;
  }
  // Blink's order (EffectInput's ConvertArrayForm), keyframe by keyframe: its offset in [0, 1], not below the one
  // before, then its easing; then the easings no keyframe took; then the values CSS does not take are dropped.
  function checkKeyframes(frames, extraEasings, ctx) {
    let last = -Infinity;
    for (const f of frames) {
      if (f.offset !== null) {
        if (f.offset < 0 || f.offset > 1) throw new TypeError(ctx + 'Offsets must be null or in the range [0,1].');
        if (f.offset < last) throw new TypeError(ctx + 'Offsets must be monotonically non-decreasing.');
        last = f.offset;
      }
      const e = parseEasing(f.easing);
      if (!e) throw new TypeError(`${ctx}'${f.easing}' is not a valid value for easing`);
      f.easing = e;
    }
    for (const text of extraEasings) if (!parseEasing(text)) throw new TypeError(`${ctx}'${text}' is not a valid value for easing`);
    for (const f of frames) {
      for (const p of f.props) p[2] = p[2].trim();
      f.props = f.props.filter(([, css, value]) => validValue(css, value));
    }
    return frames;
  }
  // WA's "process a keyframes argument": the frames as { offset, easing, composite, props: [[idl, css, value]] }.
  function processKeyframes(object, ctx) {
    if (object === null || object === undefined) return [];
    const method = object[Symbol.iterator];
    if (method !== undefined && method !== null) {
      const frames = [];
      iterateWith(object, method, (item) => {
        if (item !== undefined && item !== null && !isObject(item)) throw new TypeError(ctx + 'Keyframes must be objects, or null or undefined.');
        const k = keyframeLike(item, false, ctx);
        frames.push({ offset: k.offset, easing: k.easing, composite: k.composite, props: k.props });
      });
      return checkKeyframes(frames, [], ctx);
    }
    const k = keyframeLike(object, true, ctx);
    const byOffset = new Map(); // computed offset -> frame
    for (const [idl, css, values] of k.props) {
      const list = typeof values === 'string' ? [values] : values;
      list.forEach((value, i) => {
        const at = list.length === 1 ? 1 : i / (list.length - 1);
        let f = byOffset.get(at);
        if (!f) byOffset.set(at, (f = { at, offset: null, easing: 'linear', composite: 'auto', props: [] }));
        f.props.push([idl, css, value]);
      });
    }
    const frames = [...byOffset.values()].sort((a, b) => a.at - b.at);
    const offsets = Array.isArray(k.offset) ? k.offset : [k.offset];
    for (let i = 0; i < frames.length && i < offsets.length; i++) frames[i].offset = offsets[i];
    let easings = typeof k.easing === 'string' ? [k.easing] : k.easing;
    if (easings.length === 0) easings = ['linear'];
    for (let i = 0; i < frames.length; i++) frames[i].easing = easings[i % easings.length];
    const unused = easings.slice(frames.length);
    const composites = typeof k.composite === 'string' ? [k.composite] : k.composite;
    if (composites.length) for (let i = 0; i < frames.length; i++) frames[i].composite = composites[i % composites.length];
    return checkKeyframes(frames, unused, ctx);
  }
  // WA's "compute missing keyframe offsets".
  function computedOffsets(frames) {
    const out = frames.map((f) => f.offset);
    if (out.length > 1 && out[0] === null) out[0] = 0;
    if (out.length && out[out.length - 1] === null) out[out.length - 1] = 1;
    for (let i = 1; i < out.length; i++) {
      if (out[i] !== null) continue;
      let j = i;
      while (out[j] === null) j++;
      for (let k = i; k < j; k++) out[k] = out[i - 1] + ((out[j] - out[i - 1]) * (k - i + 1)) / (j - i + 1);
      i = j;
    }
    return out;
  }
  const PSEUDO_ELEMENTS = new Set(['::before', '::after', '::marker', '::placeholder', '::selection', '::first-letter', '::first-line', '::backdrop',
    '::file-selector-button', '::view-transition', '::scroll-marker', '::scroll-marker-group']);
  const VIEW_TRANSITION_PSEUDO = /^::view-transition-(group|group-children|image-pair|old|new)\(/;
  function pseudoSelector(v, ctx) {
    if (v === null || v === undefined) return null;
    let s = hostText(v);
    if (/^:(before|after|first-letter|first-line)$/i.test(s)) s = ':' + s.toLowerCase();
    const lower = s.toLowerCase();
    // (What a transition names is told in its own letters.)
    if (VIEW_TRANSITION_PSEUDO.test(lower) && lower.endsWith(')')) return lower.slice(0, lower.indexOf('(')) + s.slice(s.indexOf('('));
    if (PSEUDO_ELEMENTS.has(lower) || /^::(part|slotted|highlight)\(.*\)$/.test(lower)) return lower;
    throw new DOMException(`${ctx}A valid pseudo-selector must be null or start with ::.`, 'SyntaxError');
  }
  function elementOrNull(v, ctx) {
    if (v === null || v === undefined) return 0;
    const id = idOf(v);
    if (id === undefined || N.kind(id) !== 1) throw new TypeError(ctx + "parameter 1 is not of type 'Element'.");
    return id;
  }
  class KeyframeEffect extends AnimationEffect {
    constructor(target, keyframes = undefined, options = undefined) {
      const ctx = constructing('KeyframeEffect');
      if (arguments.length === 1) {
        // KeyframeEffect(source): a copy of its target, keyframes, composite and timing.
        const from = target !== null && typeof target === 'object' ? effects.get(target) : undefined;
        if (!from || !(target instanceof KeyframeEffect)) throw new TypeError(ctx + "parameter 1 is not of type 'KeyframeEffect'.");
        constructEffect++;
        try { super(); } finally { constructEffect--; }
        const s = effects.get(this);
        Object.assign(s.timing, from.timing);
        s.target = from.target;
        s.pseudo = from.pseudo;
        s.composite = from.composite;
        s.keyframes = from.keyframes.map((f) => ({ ...f, props: f.props.map((p) => [...p]) }));
        return;
      }
      if (arguments.length === 0) throw new TypeError(ctx + '1 argument required, but only 0 present.');
      const id = elementOrNull(target, ctx);
      if (keyframes !== null && keyframes !== undefined && !isObject(keyframes)) throw new TypeError(ctx + "The provided value is not of type 'object'.");
      const settings = effectOptions(options, ctx, false);
      constructEffect++;
      try { super(); } finally { constructEffect--; }
      const s = effects.get(this);
      updateTimingOf(s.timing, settings.timing, ctx);
      s.target = id;
      s.pseudo = settings.pseudo;
      s.composite = settings.composite;
      s.keyframes = processKeyframes(keyframes, ctx);
    }
    get target() { const s = effectOf(this, 'target'); return s.target ? wrap(s.target) : null; }
    set target(v) {
      const s = effectOf(this, 'target');
      const id = elementOrNull(v, failed("set the 'target' property", 'KeyframeEffect'));
      if (id === s.target) return;
      s.target = id;
      if (s.animation) { effectChanged(anims.get(s.animation)); animationTouched(anims.get(s.animation)); }
    }
    get pseudoElement() { return effectOf(this, 'pseudoElement').pseudo; }
    set pseudoElement(v) {
      const s = effectOf(this, 'pseudoElement');
      s.pseudo = pseudoSelector(v, failed("set the 'pseudoElement' property", 'KeyframeEffect'));
      if (s.animation) effectChanged(anims.get(s.animation));
    }
    get composite() { return effectOf(this, 'composite').composite; }
    set composite(v) {
      const s = effectOf(this, 'composite');
      const c = hostText(v);
      // (An attribute given a value of no enumeration's ignores it, WebIDL §3.2.)
      if (COMPOSITES.includes(c)) s.composite = c;
    }
    getKeyframes() {
      const s = effectOf(this, 'getKeyframes');
      const cssKeyframes = s.css ? s.css() : null;
      if (cssKeyframes) return cssKeyframes;
      const offsets = computedOffsets(s.keyframes);
      return s.keyframes.map((f, i) => {
        const o = { offset: f.offset, easing: f.easing.text, composite: f.composite };
        for (const [idl, , value] of f.props) o[idl] = value;
        o.computedOffset = offsets[i];
        return o;
      });
    }
    setKeyframes(keyframes) {
      const s = effectOf(this, 'setKeyframes');
      const ctx = failed("execute 'setKeyframes'", 'KeyframeEffect');
      if (arguments.length === 0) throw new TypeError(ctx + '1 argument required, but only 0 present.');
      if (keyframes !== null && keyframes !== undefined && !isObject(keyframes)) throw new TypeError(ctx + "The provided value is not of type 'object'.");
      s.keyframes = processKeyframes(keyframes, ctx);
      if (s.animation) { effectChanged(anims.get(s.animation)); animationTouched(anims.get(s.animation)); }
    }
  }
  // (unrestricted double or KeyframeEffectOptions), or KeyframeAnimationOptions for animate(): its members in WebIDL's
  // order (EffectTiming's, KeyframeEffectOptions', then KeyframeAnimationOptions').
  function effectOptions(options, ctx, animation) {
    const out = { timing: {}, composite: 'replace', pseudo: null, id: '', timeline: undefined };
    if (options === undefined || options === null || isObject(options)) {
      if (!isObject(options)) return out;
      readTiming(options, ctx, out.timing);
      let v = options.composite;
      if (v !== undefined) out.composite = enumValue(v, COMPOSITES, 'CompositeOperation', ctx);
      v = options.pseudoElement;
      if (v !== undefined) out.pseudo = pseudoSelector(v, ctx);
      if (animation) {
        v = options.id;
        if (v !== undefined) out.id = hostText(v);
        void options.rangeEnd;
        void options.rangeStart;
        v = options.timeline;
        if (v !== undefined) {
          if (v !== null && !timelines.has(v)) throw new TypeError(ctx + "The provided value is not of type 'AnimationTimeline'.");
          out.timeline = v;
        }
      }
      return out;
    }
    out.timing.duration = +options;
    return out;
  }

  // ---- Animations (WA §4.4). ----

  const anims = new WeakMap(); // Animation -> its state
  let animationCount = 0;
  // The animations that may still change what is drawn or be listed: pending, running, or in effect.
  const tracked = new Set();
  // Those whose record to the host is due (`flushAnimationRecords`).
  const dirtyAnimations = new Set();
  // The document's pending animation event queue: { event, target, time, order }.
  let pendingAnimationEvents = [];
  function stateOf(a, what) {
    const s = a !== null && typeof a === 'object' ? anims.get(a) : undefined;
    if (!s) throw new TypeError(`Failed to execute '${what}' on 'Animation': Illegal invocation`);
    return s;
  }
  function currentTime(s, ignoreHold = false) {
    if (s.hold !== null && !ignoreHold) return s.hold;
    if (s.start === null) return null;
    const t = timelineTime(s.timeline);
    return t === null ? null : (t - s.start) * s.rate;
  }
  const effectiveRate = (s) => (s.pendingRate !== null ? s.pendingRate : s.rate);
  const effectEnd = (s) => (s.effect ? effectTimes(effects.get(s.effect).timing).end : 0);
  function playState(s) {
    const t = currentTime(s);
    if (t === null && s.start === null && s.task === null) return 'idle';
    if (s.task === 'pause' || (s.start === null && s.task !== 'play')) return 'paused';
    if (t !== null) {
      const rate = effectiveRate(s);
      if ((rate > 0 && t >= effectEnd(s)) || (rate < 0 && t <= 0)) return 'finished';
    }
    return 'running';
  }
  const timelineActive = (s) => timelineTime(s.timeline) !== null;
  function applyPendingRate(s) {
    if (s.pendingRate === null) return;
    s.rate = s.pendingRate;
    s.pendingRate = null;
  }
  // The effect's timing at the animation's current time.
  function effectTiming(s) {
    if (!s.effect) return null;
    return timingAt(effects.get(s.effect).timing, currentTime(s), s.rate);
  }
  function relevant(s) {
    if (s.replace === 'removed' || !s.effect) return false;
    const r = effectTiming(s);
    if (r.activeTime !== null) return true;
    return r.phase === 'active' || (s.rate > 0 && r.phase === 'before') || (s.rate < 0 && r.phase === 'after');
  }
  // What the host is told next: a `set` (keyframes, timing and time) or a `state` (time alone).
  function effectChanged(s) {
    s.dirty = 2;
    dirtyAnimations.add(s.self);
  }
  function timeChanged(s) {
    if (s.dirty < 1) s.dirty = 1;
    dirtyAnimations.add(s.self);
  }
  // After a change by script: tracked while it may draw or has to be ready, untracked (and taken from the host)
  // otherwise; the next frame asked for when it waits to be ready, else the frame of its end.
  const keptTracked = (s) => s.task !== null || relevant(s) || playState(s) === 'running';
  function animationTouched(s) {
    if (keptTracked(s)) {
      if (!tracked.has(s.self)) {
        tracked.add(s.self);
        if (!s.host) effectChanged(s);
      }
    } else tracked.delete(s.self);
    timeChanged(s);
    if (s.task !== null) { if (timelineActive(s)) queueRenderingStep(); }
    else armEnd(s);
  }

  function silentlySetCurrentTime(s, seek, ctx) {
    if (seek === null) {
      if (currentTime(s) !== null) throw new TypeError(ctx + 'currentTime may not be changed from resolved to unresolved');
      return;
    }
    if (s.hold !== null || s.start === null || !timelineActive(s) || s.rate === 0) s.hold = seek;
    else s.start = timelineTime(s.timeline) - seek / s.rate;
    if (!timelineActive(s)) s.start = null;
    s.previous = null;
  }
  function setCurrentTime(s, seek, ctx) {
    silentlySetCurrentTime(s, seek, ctx);
    if (s.task === 'pause') {
      s.hold = seek;
      applyPendingRate(s);
      s.start = null;
      s.task = null;
      settlePromise(s.ready, s.self);
    }
    updateFinishedState(s, true, false);
  }
  function setStartTime(s, start) {
    const t = timelineTime(s.timeline);
    if (t === null && start !== null) s.hold = null;
    const previous = currentTime(s);
    applyPendingRate(s);
    s.start = start;
    if (start !== null) { if (s.rate !== 0) s.hold = null; }
    else s.hold = previous;
    if (s.task !== null) {
      s.task = null;
      settlePromise(s.ready, s.self);
    }
    updateFinishedState(s, true, false);
  }
  function play(s, autoRewind) {
    const abortedPause = s.task === 'pause';
    let hasPendingReady = false;
    const previous = currentTime(s);
    const rate = effectiveRate(s);
    const end = effectEnd(s);
    let seek = null;
    if (autoRewind) {
      if (rate >= 0 && (previous === null || previous < 0 || previous >= end)) seek = 0;
      else if (rate < 0 && (previous === null || previous <= 0 || previous > end)) {
        if (end === Infinity) throw new DOMException("Failed to execute 'play' on 'Animation': Cannot play reversed Animation with infinite target effect end.", 'InvalidStateError');
        seek = end;
      }
    }
    if (seek === null && s.start === null && previous === null) seek = 0;
    if (seek !== null) s.hold = seek;
    if (s.hold !== null) s.start = null;
    if (s.task !== null) {
      s.task = null;
      hasPendingReady = true;
    }
    if (s.hold === null && seek === null && !abortedPause && s.pendingRate === null) return;
    if (!hasPendingReady) s.ready = newPromise();
    s.task = 'play';
    updateFinishedState(s, false, false);
  }
  function pause(s) {
    if (s.task === 'pause' || playState(s) === 'paused') return;
    let seek = null;
    if (currentTime(s) === null) {
      if (s.rate >= 0) seek = 0;
      else {
        if (effectEnd(s) === Infinity) throw new DOMException("Failed to execute 'pause' on 'Animation': Cannot pause, Animation has infinite target effect end.", 'InvalidStateError');
        seek = effectEnd(s);
      }
    }
    if (seek !== null) s.hold = seek;
    if (s.task === 'play') s.task = null;
    else s.ready = newPromise();
    s.task = 'pause';
    updateFinishedState(s, false, false);
  }
  // A pending play or pause task, run when the animation is ready (Blink: once its frame is committed), at the time
  // of the timeline then.
  function runPendingTask(s) {
    const ready = timelineTime(s.timeline);
    if (s.task === 'play') {
      if (s.hold !== null) {
        applyPendingRate(s);
        s.start = s.rate === 0 ? ready : ready - s.hold / s.rate;
        if (s.rate !== 0) s.hold = null;
      } else if (s.start !== null && s.pendingRate !== null) {
        const match = (ready - s.start) * s.rate;
        applyPendingRate(s);
        if (s.rate === 0) s.hold = match;
        s.start = s.rate === 0 ? ready : ready - match / s.rate;
      }
    } else {
      if (s.start !== null && s.hold === null) s.hold = (ready - s.start) * s.rate;
      applyPendingRate(s);
      s.start = null;
    }
    s.task = null;
    settlePromise(s.ready, s.self);
    updateFinishedState(s, false, false);
    timeChanged(s);
  }
  function updateFinishedState(s, didSeek, synchronously) {
    const was = s.start, held = s.hold;
    const unconstrained = currentTime(s, !didSeek);
    if (unconstrained !== null && s.start !== null && s.task === null) {
      const end = effectEnd(s);
      if (s.rate > 0 && unconstrained >= end) {
        s.hold = didSeek ? unconstrained : s.previous === null ? end : Math.max(s.previous, end);
      } else if (s.rate < 0 && unconstrained <= 0) {
        s.hold = didSeek ? unconstrained : s.previous === null ? 0 : Math.min(s.previous, 0);
      } else if (s.rate !== 0 && timelineActive(s)) {
        if (didSeek && s.hold !== null) s.start = timelineTime(s.timeline) - s.hold / s.rate;
        s.hold = null;
      }
    }
    s.previous = currentTime(s);
    const finished = playState(s) === 'finished';
    if (finished && !s.finished.settled) {
      if (synchronously) {
        s.notify++;
        finishNotification(s);
      } else if (!s.notifyQueued) {
        s.notifyQueued = true;
        const ticket = s.notify;
        enqueueMicrotask(() => {
          s.notifyQueued = false;
          if (ticket === s.notify) finishNotification(s);
        });
      }
    }
    if (!finished && s.finished.settled) s.finished = newPromise();
    if (s.start !== was || s.hold !== held) timeChanged(s);
  }
  function finishNotification(s) {
    if (playState(s) !== 'finished') return;
    settlePromise(s.finished, s.self);
    queueAnimationEvent(s, 'finish', currentTime(s));
  }
  function queueAnimationEvent(s, type, current) {
    const timeline = timelineTime(s.timeline);
    const event = new AnimationPlaybackEvent(type, { currentTime: current, timelineTime: timeline });
    if (s.timeline !== null && timelines.get(s.timeline).document === N.main()) {
      pendingAnimationEvents.push({ event, target: s.self });
      // (Those of a frame's update are sent in that frame.)
      if (!updatingAnimations) queueRenderingStep();
    } else {
      queueTask(() => fireEvent(s.self, event));
    }
  }
  function resetPendingTasks(s) {
    if (s.task === null) return;
    s.task = null;
    applyPendingRate(s);
    s.ready.settled = true;
    s.ready.reject(abortError());
    markHandled(s.ready.promise);
    s.ready = newPromise();
    settlePromise(s.ready, s.self);
  }
  function cancelAnimation(s) {
    if (playState(s) !== 'idle') {
      resetPendingTasks(s);
      s.finished.settled = true;
      s.finished.reject(abortError());
      markHandled(s.finished.promise);
      s.finished = newPromise();
      queueAnimationEvent(s, 'cancel', null);
    }
    s.hold = null;
    s.start = null;
    timeChanged(s);
  }
  function finish(s) {
    const rate = effectiveRate(s);
    if (rate === 0) throw new DOMException("Failed to execute 'finish' on 'Animation': Cannot finish Animation with a playbackRate of 0.", 'InvalidStateError');
    if (rate > 0 && effectEnd(s) === Infinity) throw new DOMException("Failed to execute 'finish' on 'Animation': Cannot finish Animation with an infinite target effect end.", 'InvalidStateError');
    applyPendingRate(s);
    const limit = s.rate > 0 ? effectEnd(s) : 0;
    silentlySetCurrentTime(s, limit, '');
    if (s.start === null && timelineActive(s)) s.start = timelineTime(s.timeline) - limit / s.rate;
    if (s.task === 'pause' && s.start !== null) {
      s.hold = null;
      s.task = null;
      settlePromise(s.ready, s.self);
    }
    if (s.task === 'play' && s.start !== null) {
      s.task = null;
      settlePromise(s.ready, s.self);
    }
    updateFinishedState(s, true, true);
  }
  function setPlaybackRate(s, rate) {
    s.pendingRate = null;
    const previous = currentTime(s);
    s.rate = rate;
    if (s.timeline !== null && previous !== null) setCurrentTime(s, previous, '');
  }
  function updatePlaybackRate(s, rate) {
    const previous = playState(s);
    s.pendingRate = rate;
    if (s.task !== null) return;
    if (previous === 'idle' || previous === 'paused' || currentTime(s) === null) applyPendingRate(s);
    else if (previous === 'finished') {
      const unconstrained = currentTime(s, true);
      const t = timelineTime(s.timeline);
      s.start = rate === 0 ? t : t === null || unconstrained === null ? null : t - unconstrained / rate;
      applyPendingRate(s);
      updateFinishedState(s, false, false);
    } else play(s, false);
  }
  function setEffect(s, effect) {
    const old = s.effect;
    if (effect === old) return;
    if (effect !== null) {
      const e = effects.get(effect);
      if (e.animation && e.animation !== s.self) {
        const other = anims.get(e.animation);
        setEffect(other, null);
        animationTouched(other);
      }
    }
    if (old !== null) effects.get(old).animation = null;
    s.effect = effect;
    if (effect !== null) effects.get(effect).animation = s.self;
    effectChanged(s);
    updateFinishedState(s, false, false);
  }

  const nullableTime = (v, ctx) => (v === null || v === undefined ? null : restrictedDouble(v, ctx));
  class AnimationPlaybackEvent extends Event {
    constructor(type, init = undefined) {
      const ctx = constructing('AnimationPlaybackEvent');
      if (arguments.length === 0) throw new TypeError(ctx + '1 argument required, but only 0 present.');
      init = dictionary(init, 'AnimationPlaybackEventInit', ctx);
      super(type, init);
      const e = eventState.get(this);
      e.iface = 'AnimationPlaybackEvent';
      e.currentTime = init ? nullableTime(init.currentTime, ctx) : null;
      e.timelineTime = init ? nullableTime(init.timelineTime, ctx) : null;
    }
    get currentTime() { return state(this).currentTime ?? null; }
    get timelineTime() { return state(this).timelineTime ?? null; }
  }

  class Animation extends EventTarget {
    constructor(effect = null, timeline = undefined) {
      const ctx = constructing('Animation');
      if (effect !== null && !effects.has(effect)) throw new TypeError(ctx + "parameter 1 is not of type 'AnimationEffect'.");
      if (timeline === undefined) timeline = documentTimeline(N.main());
      else if (timeline !== null && !timelines.has(timeline)) throw new TypeError(ctx + "parameter 2 is not of type 'AnimationTimeline'.");
      super();
      const order = ++animationCount;
      const s = {
        self: this, id: '', effect: null, timeline, start: null, hold: null, rate: 1, pendingRate: null, task: null, previous: null,
        ready: newPromise(), finished: newPromise(), notify: 0, notifyQueued: false, replace: 'active', order, uid: 's' + order,
        host: false, dirty: 0, css: null,
      };
      settlePromise(s.ready, this);
      anims.set(this, s);
      if (effect !== null) setEffect(s, effect);
    }
    get id() { return stateOf(this, 'id').id; }
    set id(v) { stateOf(this, 'id').id = hostText(v); }
    get effect() { return stateOf(this, 'effect').effect; }
    set effect(v) {
      const s = stateOf(this, 'effect');
      if (v !== null && v !== undefined && !effects.has(v)) throw new TypeError("Failed to set the 'effect' property on 'Animation': The provided value is not of type 'AnimationEffect'.");
      setEffect(s, v ?? null);
      animationTouched(s);
    }
    get timeline() { return stateOf(this, 'timeline').timeline; }
    set timeline(v) {
      const s = stateOf(this, 'timeline');
      if (v === undefined) v = null;
      if (v !== null && !timelines.has(v)) throw new TypeError("Failed to set the 'timeline' property on 'Animation': The provided value is not of type 'AnimationTimeline'.");
      if (v === s.timeline) return;
      s.timeline = v;
      if (s.start !== null) s.hold = null;
      updateFinishedState(s, false, false);
      cssControlled(s);
      animationTouched(s);
    }
    get startTime() {
      const s = stateOf(this, 'startTime');
      return s.start;
    }
    set startTime(v) {
      const s = stateOf(this, 'startTime');
      setStartTime(s, nullableTime(v, "Failed to set the 'startTime' property on 'Animation': "));
      cssControlled(s);
      animationTouched(s);
    }
    get currentTime() { return currentTime(stateOf(this, 'currentTime')); }
    set currentTime(v) {
      const s = stateOf(this, 'currentTime');
      const ctx = "Failed to set the 'currentTime' property on 'Animation': ";
      setCurrentTime(s, nullableTime(v, ctx), ctx);
      cssControlled(s);
      animationTouched(s);
    }
    get playbackRate() { return stateOf(this, 'playbackRate').rate; }
    set playbackRate(v) {
      const s = stateOf(this, 'playbackRate');
      setPlaybackRate(s, restrictedDouble(v, "Failed to set the 'playbackRate' property on 'Animation': "));
      cssControlled(s);
      animationTouched(s);
    }
    // (A CSS animation's or transition's style flushed first, as Blink's CSSAnimation and CSSTransition do.)
    get playState() { const s = stateOf(this, 'playState'); if (s.css) cssSync(s); return playState(s); }
    get replaceState() { return stateOf(this, 'replaceState').replace; }
    get pending() { const s = stateOf(this, 'pending'); if (s.css) cssSync(s); return s.task !== null; }
    get ready() { return stateOf(this, 'ready').ready.promise; }
    get finished() { return stateOf(this, 'finished').finished.promise; }
    get overallProgress() {
      const s = stateOf(this, 'overallProgress');
      const t = currentTime(s);
      if (!s.effect || t === null) return null;
      const end = effectEnd(s);
      if (end === 0) return t < 0 ? 0 : 1;
      return Math.min(Math.max(t / end, 0), 1);
    }
    get onfinish() { return handlerOf(this, 'finish'); }
    set onfinish(v) { setHandler(this, 'finish', v); }
    get oncancel() { return handlerOf(this, 'cancel'); }
    set oncancel(v) { setHandler(this, 'cancel', v); }
    get onremove() { return handlerOf(this, 'remove'); }
    set onremove(v) { setHandler(this, 'remove', v); }
    play() {
      const s = stateOf(this, 'play');
      play(s, true);
      cssControlled(s);
      animationTouched(s);
    }
    pause() {
      const s = stateOf(this, 'pause');
      pause(s);
      cssControlled(s);
      animationTouched(s);
    }
    reverse() {
      const s = stateOf(this, 'reverse');
      if (!timelineActive(s)) throw new DOMException("Failed to execute 'reverse' on 'Animation': Cannot reverse an animation with no active timeline", 'InvalidStateError');
      const original = s.pendingRate;
      s.pendingRate = -effectiveRate(s);
      try { play(s, true); } catch (e) { s.pendingRate = original; throw e; }
      cssControlled(s);
      animationTouched(s);
    }
    finish() {
      const s = stateOf(this, 'finish');
      finish(s);
      cssControlled(s);
      animationTouched(s);
    }
    cancel() {
      const s = stateOf(this, 'cancel');
      cancelAnimation(s);
      if (s.css) { s.css.cancelled = true; s.css.controlled = false; }
      animationTouched(s);
    }
    updatePlaybackRate(rate) {
      const s = stateOf(this, 'updatePlaybackRate');
      if (arguments.length === 0) throw new TypeError("Failed to execute 'updatePlaybackRate' on 'Animation': 1 argument required, but only 0 present.");
      updatePlaybackRate(s, restrictedDouble(rate, "Failed to execute 'updatePlaybackRate' on 'Animation': "));
      cssControlled(s);
      animationTouched(s);
    }
    persist() {
      const s = stateOf(this, 'persist');
      if (s.replace === 'removed') {
        s.replace = 'persisted';
        effectChanged(s);
      } else s.replace = 'persisted';
      animationTouched(s);
    }
    // The effect's values now written into its target's style attribute (WA §4.4.17), as the host interpolates them
    // (`anim.values`); this animation's own, not the effects below it.
    commitStyles() {
      const s = stateOf(this, 'commitStyles');
      const ctx = failed("execute 'commitStyles'", 'Animation');
      const e = s.effect ? effects.get(s.effect) : null;
      if (!e || !e.target) return;
      if (e.pseudo !== null) throw new DOMException(ctx + 'Animation target is not styleable', 'NoModificationAllowedError');
      if (!isConnected(e.target)) throw new DOMException(ctx + 'Target element is not rendered.', 'InvalidStateError');
      forceLayout();
      flushAnimationRecords();
      const values = hostJson('anim.values', hostStringify({ u: s.uid, t: currentTime(s) }));
      if (!values || typeof values !== 'object') return;
      const style = wrap(e.target).style;
      for (const name of Object.keys(values)) style.setProperty(name, hostText(values[name]));
    }
  }
  // A CSS animation or transition whose time a script set: the host runs it at the time this keeps (`state` records),
  // its style's play-state no longer moving it.
  function cssControlled(s) { if (s.css) { s.css.controlled = true; s.css.cancelled = false; } }

  // ---- CSS animations and transitions as scripts see them (CSS Animations 2's CSSAnimation, CSS Transitions 2's
  // CSSTransition, Blink's css_animation.cc and css_transition.cc): the host runs them (lilyframe-host's motion.rs) and
  // lists them (`anim.list`), each with its uid (`a…`, `t…`), its owning element (and its pseudo-element), its animation's name or its property,
  // its place in animation-name or its transition's generation, its timing and its time. Each is an Animation whose
  // time is the host's until a script plays, pauses, seeks, reverses or finishes it, or changes its rate: from then on
  // its time is this file's, sent as `state` records (`flushAnimationRecords`); cancelled, a `cancel` record. Its
  // effect is a KeyframeEffect on its owning element with its timing (a transition's fills backwards, both ease
  // linearly: their keyframes carry the timing function); its keyframes are not given (getKeyframes() is empty). ----

  let constructCss = 0;
  const cssWrappers = new Map(); // host uid -> its CSSAnimation or CSSTransition
  function cssOf(a, what, kind) {
    const s = a !== null && typeof a === 'object' ? anims.get(a) : undefined;
    if (!s || !s.css || s.css.kind !== kind) throw new TypeError(`Failed to execute '${what}' on '${kind === 'a' ? 'CSSAnimation' : 'CSSTransition'}': Illegal invocation`);
    return s.css;
  }
  class CSSAnimation extends Animation {
    constructor() {
      if (!constructCss) throw new TypeError('Illegal constructor');
      super(null, documentTimeline(N.main()));
    }
    get animationName() { return cssOf(this, 'animationName', 'a').name; }
  }
  class CSSTransition extends Animation {
    constructor() {
      if (!constructCss) throw new TypeError('Illegal constructor');
      super(null, documentTimeline(N.main()));
    }
    get transitionProperty() { return cssOf(this, 'transitionProperty', 't').name; }
  }
  // An entry of `anim.list` given to its wrapper (made the first time): its owner, name, place and timing, and its time
  // while no script set it.
  function cssWrapper(l, owner) {
    let a = cssWrappers.get(l.u);
    let s;
    if (!a) {
      constructCss++;
      try { a = l.k === 'a' ? new CSSAnimation() : new CSSTransition(); } finally { constructCss--; }
      s = anims.get(a);
      s.uid = l.u;
      s.css = { kind: l.k, name: '', index: 0, generation: 0, owner: 0, controlled: false, cancelled: false };
      let effect;
      constructEffect++;
      try { effect = Reflect.construct(AnimationEffect, [], KeyframeEffect); } finally { constructEffect--; }
      setEffect(s, effect);
      cssWrappers.set(l.u, a);
    } else s = anims.get(a);
    const c = s.css;
    c.name = hostText(l.n);
    c.index = +l.x || 0;
    c.generation = +l.g || 0;
    c.owner = owner;
    const e = effects.get(s.effect);
    e.target = owner;
    e.pseudo = l.p ? hostText(l.p) : null;
    const t = l.t || {};
    Object.assign(e.timing, { duration: +t.d || 0, delay: +t.de || 0, iterations: t.n === null ? Infinity : +t.n, direction: DIRECTIONS.includes(t.di) ? t.di : 'normal',
      fill: FILLS.includes(t.fi) ? t.fi : 'none' });
    if (!c.controlled && !c.cancelled) {
      const st = l.s && typeof l.s.st === 'number' ? l.s.st : null;
      const h = l.s && typeof l.s.h === 'number' ? l.s.h : null;
      s.start = st === null ? null : st - timelines.get(s.timeline).origin;
      s.hold = h;
      s.rate = l.s && typeof l.s.r === 'number' ? l.s.r : 1;
      s.task = null;
      s.pendingRate = null;
      s.previous = currentTime(s);
      animationTouched(s);
    }
    return s;
  }
  // A wrapper the host no longer lists: cancelled by its style (its animation's name, its transition's property taken
  // away), unless its time ran out (finished) or a script cancelled it (a CSS animation then stays idle while its
  // element lists it: kept, to be played again).
  function cssGone(s) {
    if (s.css.cancelled) { if (s.css.kind === 't') cssWrappers.delete(s.uid); return; }
    if (playState(s) !== 'finished' && playState(s) !== 'idle') { cancelAnimation(s); animationTouched(s); }
    cssWrappers.delete(s.uid);
  }
  // One wrapper's time and place from the host, its style flushed first (no script set its time).
  function cssSync(s) {
    if (s.css.controlled || s.css.cancelled || inDocument(s.css.owner) !== N.main()) return;
    forceLayout();
    const list = hostJson('anim.list', hostStringify({ u: s.uid }));
    if (!Array.isArray(list)) return;
    const l = list.find((l) => l && l.u === s.uid);
    const owner = l ? N.byHostId(+l.i) : 0;
    if (owner) cssWrapper(l, owner);
    else cssGone(s);
  }
  // Composite order (Blink's Animation::HasLowerCompositeOrdering): transitions, then animations; by their owning
  // element's tree order, then its own before its pseudo-elements'; an animation by its place in animation-name, a transition by its generation, then its
  // property's name in code point order.
  const PSEUDO_ORDER = [null, '::marker', '::before', '::after', '::backdrop'];
  function compareCss(x, y) {
    const a = x.css, b = y.css;
    if (a.kind !== b.kind) return a.kind === 't' ? -1 : 1;
    if (a.owner !== b.owner) return N.compare(a.owner, b.owner) & 4 ? -1 : 1;
    // (A view transition's boxes after all the others, as the host has them.)
    const [p, q] = [x, y].map((s) => (PSEUDO_ORDER.indexOf(effects.get(s.effect).pseudo) + 1 || PSEUDO_ORDER.length + 1));
    if (p !== q) return p - q;
    if (a.kind === 'a') return a.index - b.index;
    if (a.generation !== b.generation) return a.generation - b.generation;
    return a.name < b.name ? -1 : a.name > b.name ? 1 : 0;
  }
  // The relevant CSS animations and transitions of `root` (as `animationsOf` selects), from the host after a style
  // flush; none for a document the host does not draw.
  function cssAnimationsOf(root, subtree, scope) {
    if (inDocument(root) !== N.main()) return [];
    forceLayout();
    const list = hostJson('anim.list', '{}');
    if (!Array.isArray(list)) return [];
    const seen = new Set();
    const out = [];
    for (const l of list) {
      if (!l || typeof l.u !== 'string' || (l.k !== 'a' && l.k !== 't')) continue;
      const owner = N.byHostId(+l.i);
      if (!owner) continue;
      seen.add(l.u);
      const s = cssWrapper(l, owner);
      if (s.css.cancelled || !relevant(s)) continue;
      if (scope ? N.root(owner) === root : subtree ? N.contains(root, owner) : owner === root && !l.p) out.push(s);
    }
    for (const [uid, a] of [...cssWrappers]) if (!seen.has(uid)) cssGone(anims.get(a));
    out.sort(compareCss);
    return out.map((s) => s.self);
  }

  // ---- Element.animate, getAnimations, the document's timeline. ----

  function animateElement(element, keyframes, options) {
    const ctx = failed("execute 'animate'", 'Element');
    if (keyframes !== null && keyframes !== undefined && !isObject(keyframes)) throw new TypeError(ctx + "The provided value is not of type 'object'.");
    const settings = effectOptions(options, ctx, true);
    let effect;
    constructEffect++;
    try { effect = Reflect.construct(AnimationEffect, [], KeyframeEffect); } finally { constructEffect--; }
    const e = effects.get(effect);
    updateTimingOf(e.timing, settings.timing, ctx);
    e.target = idOf(element);
    e.pseudo = settings.pseudo;
    e.composite = settings.composite;
    e.keyframes = processKeyframes(keyframes, ctx);
    const doc = inDocument(e.target) || N.owner(e.target);
    const animation = new Animation(effect, settings.timeline === undefined ? documentTimeline(doc) : settings.timeline);
    const s = anims.get(animation);
    s.id = settings.id;
    play(s, true);
    animationTouched(s);
    return animation;
  }
  // The relevant animations whose target is this element (its pseudo-elements and descendants too with {subtree:
  // true}), or of this document's or shadow root's own tree (`scope`: Blink's DocumentAnimations::getAnimations), in
  // composite order (Blink's Animation::HasLowerCompositeOrdering): CSS transitions, CSS animations, then script's,
  // each in its order.
  function animationsOf(root, subtree, scope = false) {
    const css = cssAnimationsOf(root, subtree, scope);
    const own = [];
    for (const a of tracked) {
      const s = anims.get(a);
      if (s.css || !relevant(s)) continue;
      const e = effects.get(s.effect);
      const target = e.target;
      if (!target) continue;
      if (scope ? N.root(target) === root : subtree ? N.contains(root, target) : target === root && e.pseudo === null) own.push(s);
    }
    own.sort((x, y) => x.order - y.order);
    return [...css, ...own.map((s) => s.self)];
  }
  function elementAnimations(element, options) {
    const ctx = failed("execute 'getAnimations'", 'Element');
    options = dictionary(options, 'GetAnimationsOptions', ctx);
    const subtree = !!(options && options.subtree);
    return animationsOf(idOf(element), subtree);
  }

  // ---- The frames: HTML's "update animations and send events" (after the scroll steps, before the animation frame
  // callbacks), then Blink's pending animations committed with the frame's time (after them). ----

  let updatingAnimations = false;
  function updateAnimations(frameTime) {
    frameTimelineClock = clock;
    frameTimelineTime = frameTime;
    if (!tracked.size && !pendingAnimationEvents.length) return;
    updatingAnimations = true;
    try {
      runTask(() => {
        for (const a of tracked) {
          const s = anims.get(a);
          if (s.task === null) updateFinishedState(s, false, false);
        }
        removeReplacedAnimations();
      });
    } finally {
      updatingAnimations = false;
    }
    // In the order they were queued, as Blink dispatches its animation frame events (it does not sort them by their
    // scheduled time as WA §4.4.18.2 says).
    const events = pendingAnimationEvents;
    pendingAnimationEvents = [];
    for (const { event, target } of events) runTask(() => fireEvent(target, event));
  }
  function commitPendingAnimations() {
    let any = false;
    for (const a of tracked) if (anims.get(a).task !== null) { any = true; break; }
    if (any) {
      runTask(() => {
        for (const a of [...tracked]) {
          const s = anims.get(a);
          if (s.task !== null && timelineActive(s)) runPendingTask(s);
        }
      });
    }
    pruneAnimations();
  }
  // WA §5.5: a finished, filling script animation whose every property a later one overrides is removed.
  function removeReplacedAnimations() {
    const replaceable = [];
    for (const a of tracked) {
      const s = anims.get(a);
      if (s.css || s.replace === 'removed' || !s.effect || s.timeline === null || playState(s) !== 'finished') continue;
      const e = effects.get(s.effect);
      if (!e.target || effectTiming(s).activeTime === null) continue;
      replaceable.push(s);
    }
    if (replaceable.length < 2) return;
    const top = new Map(); // element and property -> the highest composite order targeting it
    const keys = (s) => {
      const e = effects.get(s.effect);
      const out = new Set();
      for (const f of e.keyframes) for (const [, css] of f.props) out.add(e.target + '\u0000' + (e.pseudo || '') + '\u0000' + css);
      return out;
    };
    for (const s of replaceable) for (const k of keys(s)) if (!(top.get(k) >= s.order)) top.set(k, s.order);
    for (const s of replaceable) {
      if (s.replace !== 'active') continue;
      const own = keys(s);
      if (![...own].every((k) => top.get(k) > s.order)) continue;
      s.replace = 'removed';
      queueAnimationEvent(s, 'remove', currentTime(s));
      effectChanged(s);
    }
  }
  // After a frame: what can no longer draw nor be listed leaves the tracked set (and the host), and the next end is
  // asked for.
  function pruneAnimations() {
    for (const a of [...tracked]) {
      const s = anims.get(a);
      if (s.task !== null) { if (timelineActive(s)) queueRenderingStep(); continue; }
      if (keptTracked(s)) { armEnd(s); continue; }
      tracked.delete(a);
      if (s.host) effectChanged(s);
    }
  }
  // A frame at the time a running animation reaches its end (its finished state, the finish event): an engine timer
  // that asks for one then, rather than a frame every 16 ms.
  let endTimer = 0, endDue = Infinity;
  function armEnd(s) {
    if (s.task !== null || s.start === null || s.hold !== null || s.rate === 0 || !timelineActive(s)) return;
    const t = currentTime(s);
    const end = effectEnd(s);
    const left = s.rate > 0 ? (end - t) / s.rate : t / -s.rate;
    if (!(left < Infinity)) return;
    const due = clock + Math.max(left, 0) + 0.001;
    if (endTimer && endDue <= due) return;
    if (endTimer) timers.delete(endTimer);
    endDue = due;
    endTimer = addInternalTimer(() => {
      endTimer = 0;
      endDue = Infinity;
      renderingWanted = true;
      if (frameDue === null || frameDue > clock) frameDue = clock;
    }, due - clock);
  }

  // ---- The records to the host: each animation whose time or effect changed, once per call (`__lily_mutations`,
  // forceLayout). ----

  function animationRecord(s) {
    const e = effects.get(s.effect);
    const t = e.timing;
    const offsets = computedOffsets(e.keyframes);
    const frames = e.keyframes.map((f, i) => {
      // Shorthands before their longhands (a longhand of the keyframe wins), then code point order.
      const d = f.props.map(([, css, value]) => [css, value]);
      d.sort((x, y) => (x[0].split('-').length - y[0].split('-').length) || (x[0] < y[0] ? -1 : x[0] > y[0] ? 1 : 0));
      return { o: offsets[i], e: f.easing.text, d };
    });
    const timing = { d: t.duration === 'auto' ? 0 : t.duration === Infinity ? null : t.duration, de: t.delay, ed: t.endDelay,
      n: t.iterations === Infinity ? null : t.iterations, s: t.iterationStart, di: t.direction, fi: t.fill === 'auto' ? 'none' : t.fill, e: t.easing.text };
    return { o: 'anim', k: 'set', u: s.uid, p: e.pseudo || undefined, f: frames, t: timing, s: timeState(s) };
  }
  // The time the host draws at: held, or running from a start time on the page's timeline, or none (idle).
  function timeState(s) {
    const origin = s.timeline === null ? 0 : timelines.get(s.timeline).origin;
    if (s.hold !== null) return { st: null, h: s.hold, r: s.rate };
    if (s.start !== null && timelineActive(s)) return { st: s.start + origin, h: null, r: s.rate };
    return { st: null, h: null, r: s.rate };
  }
  function flushAnimationRecords() {
    if (!dirtyAnimations.size) return;
    for (const a of [...dirtyAnimations]) {
      const s = anims.get(a);
      if (s.css) {
        // A CSS animation's or transition's: its time once a script set it, its cancelling; its effect is its style's.
        if (s.css.cancelled) hostAnimation(0, { o: 'anim', k: 'cancel', u: s.uid });
        else if (s.css.controlled) hostAnimation(0, { o: 'anim', k: 'state', u: s.uid, s: timeState(s) });
        s.dirty = 0;
        dirtyAnimations.delete(a);
        continue;
      }
      const e = s.effect ? effects.get(s.effect) : null;
      const drawn = tracked.has(a) && e && e.target && (e.pseudo === null || inTransition(e.pseudo)) && s.replace !== 'removed' && !s.css;
      if (!drawn) {
        if (s.host) hostAnimation(0, { o: 'anim', k: 'cancel', u: s.uid });
        s.host = false;
      } else if (s.dirty === 2 || !s.host) {
        // (An element not in the document yet: sent once it is, at a later call.)
        if (!hostAnimation(e.target, animationRecord(s))) continue;
        s.host = true;
      } else {
        hostAnimation(0, { o: 'anim', k: 'state', u: s.uid, s: timeState(s) });
      }
      s.dirty = 0;
      dirtyAnimations.delete(a);
    }
  }

  // ---- Animations along a scroll (Scroll-driven Animations 1): `animation-timeline: scroll()`, `view()` or a name. The host
  // keeps such an animation at rest, a second long from the start of its range to its end (motion.rs, DRIVEN); where it is
  // comes from here, at each scroll and each change of the layout, as a script's `currentTime` does. ----

  const drivenTimes = new Map(); // host uid -> the time last given
  let drives; // Whether a rule of the page asks for it (undefined: to be asked).
  function driveAnimations(changed) {
    if (changed) drives = undefined;
    drives ??= hostCall('anim.driven', '') === '1';
    if (!drives) return;
    forceLayout();
    // (Those that go along one, or may, alone: `al`, the timeline and its range, as the page's compiler has them. A host of before
    // gives every animation of the page and says none of it: the style of those that last a second is asked for then, and at each
    // scroll, three times a frame, that was a computed style of each.)
    const list = hostJson('anim.list', '{"driven":1}');
    drivenStyles.clear();
    if (!Array.isArray(list)) return;
    const seen = new Set();
    for (const l of list) {
      const owner = l && l.k === 'a' && (l.al || +l.t.d === 1000) ? N.byHostId(+l.i) : 0;
      if (!owner) continue;
      const style = l.al ? null : getComputedStyle(wrap(owner), l.p || undefined);
      const nth = (name, initial) => { const all = splitValue(style.getPropertyValue(name) || initial, ','); return all[(+l.x || 0) % all.length].trim(); };
      const [timeline, from, to] = l.al || [nth('animation-timeline', 'auto'), nth('animation-range-start', 'normal'), nth('animation-range-end', 'normal')];
      if (timeline === 'auto' || timeline === 'none') continue;
      seen.add(l.u);
      const wrapper = cssWrappers.get(l.u);
      if (wrapper && anims.get(wrapper).css.controlled) continue;
      const total = (+l.t.d || 0) * (l.t.n === null ? 1 : +l.t.n);
      const part = partOfTimeline(owner, timeline, from, to);
      // (A timeline without a scroll gives no time: before the start, where only a fill backwards shows.)
      const time = part === null ? -1 : Math.max(-1, Math.min(2, part)) * total;
      if (drivenTimes.get(l.u) === time) continue;
      drivenTimes.set(l.u, time);
      hostAnimation(0, { o: 'anim', k: 'state', u: l.u, s: { st: null, h: time, r: 1 } });
    }
    for (const uid of [...drivenTimes.keys()]) if (!seen.has(uid)) drivenTimes.delete(uid);
  }
  // A property of an element, asked once while the animations are told where they are: no script runs meanwhile, and those of a
  // page go along the same few boxes.
  const drivenStyles = new Map();
  function drivenStyle(id, name) {
    const key = id + ' ' + name;
    let value = drivenStyles.get(key);
    if (value === undefined) drivenStyles.set(key, value = getComputedStyle(wrap(id)).getPropertyValue(name));
    return value;
  }
  const scrollsAlong = (id, down) => /auto|scroll|hidden/.test(drivenStyle(id, down ? 'overflow-y' : 'overflow-x'));
  const pageRoot = () => idOf(documentObject.documentElement);
  // The nearest box around an element that scrolls, the page's when none does.
  function scrollerOf(id, down) {
    for (let n = flatParent(id); n && n !== pageRoot(); n = flatParent(n)) if (scrollsAlong(n, down) && !isHtml(n, 'body')) return n;
    return pageRoot();
  }
  const goesDown = (axis, id) => {
    if (axis === 'x' || axis === 'y') return axis === 'y';
    return (axis === 'inline') !== drivenStyle(id, 'writing-mode').startsWith('horizontal');
  };
  // How far a box is scrolled, how far it can be, and how much of it shows.
  function scrollOf(id, down) {
    const root = id === pageRoot(), box = root ? documentObject.scrollingElement || documentObject.documentElement : wrap(id);
    const view = root ? viewport[down ? 1 : 0] : down ? box.clientHeight : box.clientWidth;
    return { at: Math.abs(down ? box.scrollTop : box.scrollLeft), most: (down ? box.scrollHeight : box.scrollWidth) - view, view };
  }
  // Where a box starts in what its scroller scrolls, as it is laid out: its own transformations, which these animations
  // move, are not in it.
  function startIn(id, scroller, down) {
    let at = 0;
    for (let n = wrap(id); n; n = n.offsetParent) {
      at += down ? n.offsetTop : n.offsetLeft;
      const parent = n.offsetParent;
      if (!parent || idOf(parent) === scroller || isHtml(idOf(parent), 'body')) break;
      at += down ? parent.clientTop : parent.clientLeft;
      if (N.contains(idOf(parent), scroller)) { at -= startIn(scroller, idOf(parent), down); break; }
    }
    return at;
  }
  // A name's timeline: declared by the element or by one around it, or in the scope one around it gives (`timeline-scope`).
  function namedTimeline(id, name) {
    const declares = (n) => {
      const style = getComputedStyle(wrap(n));
      for (const kind of ['scroll', 'view']) {
        const at = splitValue(style.getPropertyValue(`${kind}-timeline-name`), ',').findIndex((one) => one.trim() === name);
        const nth = (part) => { const all = splitValue(style.getPropertyValue(`${kind}-timeline-${part}`), ','); return all[at % all.length].trim(); };
        if (at >= 0) return { kind, source: n, axis: nth('axis'), inset: kind === 'view' ? nth('inset') : '' };
      }
      return null;
    };
    for (let n = id; n; n = flatParent(n)) { const found = declares(n); if (found) return found; }
    for (let n = id; n; n = flatParent(n)) {
      const scope = getComputedStyle(wrap(n)).getPropertyValue('timeline-scope');
      if (scope !== 'all' && !splitValue(scope, ',').some((one) => one.trim() === name)) continue;
      for (const inside of wrap(n).querySelectorAll('*')) { const found = declares(idOf(inside)); if (found) return found; }
    }
    return null;
  }
  // A length and a share of `whole`, a calculation of both too, in pixels.
  function lengthOf(value, whole) {
    let sum = 0;
    for (const [, sign, number, unit] of value.matchAll(/([+-]?)\s*([\d.]+(?:e[+-]?\d+)?)(px|%)/g)) sum += (sign === '-' ? -1 : 1) * number * (unit === '%' ? whole / 100 : 1);
    return sum;
  }
  // How far along its range an animation is: 0 at its start, 1 at its end; null for a timeline that is not there.
  function partOfTimeline(id, timeline, from, to) {
    const call = /^(scroll|view)\((.*)\)$/.exec(timeline), words = call ? splitValue(call[2], ' ').filter(Boolean) : [];
    const axisIn = (list) => list.find((word) => ['block', 'inline', 'x', 'y'].includes(word)) || 'block';
    let kind, source, axis, inset = 'auto';
    if (call) {
      [kind, axis] = [call[1], axisIn(words)];
      const own = words.includes('self'), down = goesDown(axis, id);
      source = kind === 'view' ? id : own ? id : words.includes('root') ? pageRoot() : scrollerOf(id, down);
      if (kind === 'view') inset = words.filter((word) => word !== axis).join(' ') || 'auto';
    } else {
      const found = namedTimeline(id, timeline);
      if (!found) return null;
      ({ kind, source, axis, inset } = found);
    }
    const scroller = kind === 'view' ? scrollerOf(source, goesDown(axis, source)) : source, down = goesDown(axis, scroller);
    const { at, most, view } = scrollOf(scroller, down);
    if (kind === 'scroll') {
      if (most <= 0) return null;
      const edge = (value, initial) => (value === 'normal' ? initial : lengthOf(value.replace(/^[a-z-]+\s*/, ''), most));
      const [start, end] = [edge(from, 0), edge(to, most)];
      return end > start ? (at - start) / (end - start) : +(at >= end);
    }
    const [before, after = before] = inset.split(' ').map((one) => (one === 'auto' ? 0 : lengthOf(one, view)));
    const box = wrap(source), size = down ? box.offsetHeight : box.offsetWidth, first = startIn(source, scroller, down);
    // (The scroll at which its start comes in at the far edge, its end does, its start leaves at the near one, its end does.)
    const enters = first - view + after, entered = enters + size, leaves = first - before, left = leaves + size;
    const [whole, wholeEnd] = [Math.min(entered, leaves), Math.max(entered, leaves)];
    const ranges = { cover: [enters, left], contain: [whole, wholeEnd], entry: [enters, whole], exit: [wholeEnd, left], 'entry-crossing': [enters, entered], 'exit-crossing': [leaves, left], scroll: [0, most] };
    const edge = (value, last) => {
      const name = /^[a-z][a-z-]*/.exec(value)?.[0], [a, b] = ranges[name] || ranges.cover, rest = value.slice(ranges[name] ? name.length : 0).trim();
      return value === 'normal' || rest === '' ? (last ? b : a) : a + lengthOf(rest, b - a);
    };
    const [start, end] = [edge(from, false), edge(to, true)];
    return end > start ? (at - start) / (end - start) : +(at >= end);
  }

  // ---- View transitions (CSS View Transitions 1, Chromium's view_transition.cc). This side leads one, step by step, at each
  // frame (`stepViewTransition`); the host keeps the pictures of what the page showed, and draws them and what it shows now in
  // the boxes of the transition (view_transition.rs): `vt.ask` for the pictures, which the next frame takes; the update
  // callback, as a task, the page as it was still showing; `vt.changed`, for the next frame to see where its elements are;
  // `vt.show`, the boxes, `ready`; `vt.step` at each frame, until none of their animations runs; `vt.end`, `finished`.
  // One that cannot go on, or whose page is hidden, is skipped: its callback runs all the same. A page the host does not draw
  // (an iframe's, a worker's) has each skipped from its start. ----

  let constructTransition = false;
  const viewTransitions = new WeakMap();
  const transitionTypes = new WeakMap();
  // A transition's types (a setlike of strings), its own Set behind it.
  class ViewTransitionTypeSet {
    constructor() {
      if (!constructTransition) throw new TypeError('Illegal constructor');
      transitionTypes.set(this, new Set());
    }
    get size() { return typesOf(this).size; }
    has(type) { return typesOf(this).has(String(type)); }
    add(type) { typesOf(this).add(String(type)); return this; }
    delete(type) { return typesOf(this).delete(String(type)); }
    clear() { typesOf(this).clear(); }
    forEach(callback, thisArg = undefined) {
      if (typeof callback !== 'function') throw new TypeError("Failed to execute 'forEach' on 'ViewTransitionTypeSet': The callback provided as parameter 1 is not a function.");
      for (const type of [...typesOf(this)]) Reflect.apply(callback, thisArg, [type, type, this]);
    }
    entries() { return typesOf(this).entries(); }
    keys() { return typesOf(this).values(); }
    values() { return typesOf(this).values(); }
    [Symbol.iterator]() { return typesOf(this).values(); }
  }
  function typesOf(set) {
    const t = transitionTypes.get(set);
    if (!t) throw new TypeError('Illegal invocation');
    return t;
  }
  Object.defineProperty(ViewTransitionTypeSet.prototype, Symbol.toStringTag, { value: 'ViewTransitionTypeSet', configurable: true });
  class ViewTransition {
    constructor() {
      if (!constructTransition) throw new TypeError('Illegal constructor');
    }
    get updateCallbackDone() { return transitionOf(this).updateCallbackDone.promise; }
    get ready() { return transitionOf(this).ready.promise; }
    get finished() { return transitionOf(this).finished.promise; }
    get types() { return transitionOf(this).types; }
    set types(value) {
      const types = typesOf(transitionOf(this).types);
      types.clear();
      if (value !== null && value !== undefined) for (const type of value) types.add(String(type));
    }
    skipTransition() { skipTransition(transitionOf(this), aborted('AbortError', 'skipped. skipTransition() called')); }
    get transitionRoot() { transitionOf(this); return documentObject.documentElement; }
    waitUntil(promise) {
      const v = transitionOf(this), one = NativePromise.resolve(promise);
      if (v.over) throw new DOMException("Failed to execute 'waitUntil' on 'ViewTransition': The transition is over.", 'InvalidStateError');
      v.waits++;
      const done = () => { v.waits--; };
      Reflect.apply(promiseThen, one, [done, done]);
    }
  }
  function transitionOf(t) {
    const v = viewTransitions.get(t);
    if (!v) throw new TypeError('Illegal invocation');
    return v;
  }
  Object.defineProperty(ViewTransition.prototype, Symbol.toStringTag, { value: 'ViewTransition', configurable: true });
  // document.startViewTransition(callbackOptions): its argument a callback, or a StartViewTransitionOptions dictionary
  // (its members in WebIDL's order: types, then update).
  function startViewTransition(callbackOptions) {
    const ctx = "Failed to execute 'startViewTransition' on 'Document': ";
    let update = null, types = [];
    if (typeof callbackOptions === 'function') update = callbackOptions;
    else if (callbackOptions !== undefined && callbackOptions !== null) {
      if (!isObject(callbackOptions)) throw new TypeError(ctx + "The provided value is not of type '(StartViewTransitionOptions or ViewTransitionUpdateCallback)'.");
      const t = callbackOptions.types;
      if (t !== undefined && t !== null) {
        if (!isObject(t) || typeof t[Symbol.iterator] !== 'function') throw new TypeError(ctx + "Failed to read the 'types' property from 'StartViewTransitionOptions': The provided value cannot be converted to a sequence.");
        for (const type of t) types.push(String(type));
      }
      const u = callbackOptions.update;
      if (u !== undefined && u !== null) {
        if (typeof u !== 'function') throw new TypeError(ctx + "Failed to read the 'update' property from 'StartViewTransitionOptions': The provided value is not a function.");
        update = u;
      }
    }
    const v = newTransition(update, types);
    if (activeTransition) skipTransition(activeTransition, aborted('AbortError', 'skipped. New ViewTransition started'));
    if (pageHidden) skipTransition(v, aborted('InvalidStateError', 'aborted because of invalid state. The page is hidden'));
    else if (hostCall('vt.ask', '') !== '1') skipTransition(v, aborted('AbortError', 'skipped'));
    else {
      activeTransition = v;
      tellTransition(v);
      wantFrame();
    }
    return v.transition;
  }

  let activeTransition = null;
  // A page that takes another's place with a view transition (CSS View Transitions 2 §3, `@view-transition { navigation: auto }`
  // in both): what that one showed is there already, and its transition goes on from where its elements are now. Its first
  // frame says so to the page (`pagereveal`).
  let revealed = false, arriving = false;
  const hears = (type) => (listeners.get(G) || []).some((l) => l.type === type);
  function newTransition(update, types) {
    constructTransition = true;
    let transition, typeSet;
    try {
      transition = new ViewTransition();
      typeSet = new ViewTransitionTypeSet();
    } finally { constructTransition = false; }
    for (const type of types) typesOf(typeSet).add(type);
    // Its step: `ask` (the pictures of what the page shows), `update` (the page changes), `seen` (where its elements are now),
    // `run` (its boxes show). `over`: nothing of it shows any more.
    const v = { transition, updateCallbackDone: newPromise(), ready: newPromise(), finished: newPromise(), types: typeSet, update, called: false, over: false, step: 'ask', waits: 0, waited: 0 };
    viewTransitions.set(transition, v);
    return v;
  }
  // The transition from a page to the next, its update done, by the types the host says after a `+`; null where it says none.
  function crossing(step) {
    const said = hostCall(step, '');
    if (typeof said !== 'string' || said[0] !== '+') return null;
    const v = newTransition(null, said.slice(1).split(/\s+/).filter(Boolean));
    v.called = true;
    return v;
  }
  function revealPage() {
    const v = arriving ? crossing('vt.arrived') : null;
    if (v) {
      v.updateCallbackDone.resolve(undefined);
      v.step = 'seen';
      activeTransition = v;
      tellTransition(v);
    }
    if (hears('pagereveal')) runTask(() => fireEvent(G, new PageRevealEvent('pagereveal', { viewTransition: v && v.transition }), true));
    if (v && !v.over) {
      hostCall('vt.changed', '');
      wantFrame();
    }
  }
  // The one a page that is left has, for `pageswap` to hear of: it may be skipped, and what it names is then no matter.
  function leavingTransition() {
    const v = pageHidden ? null : crossing('vt.leaves');
    if (!v) return null;
    v.leaves = true;
    v.updateCallbackDone.resolve(undefined);
    return v.transition;
  }
  const aborted = (name, why) => new DOMException(`Transition was ${why}`, name);
  // (Chromium's: an update that takes longer has its transition skipped.)
  const UPDATE_TIMEOUT = 4000;
  const MOST_FRAMES_WAITED = 60;
  // The root element matches `:active-view-transition` from now on (`v` null: no more), and by its types.
  function tellTransition(v) {
    const root = documentObject.documentElement;
    if (!root) return;
    N.setState(idOf(root), STATE_MODAL, v !== null);
    hostProperty(idOf(root), 'viewTransition', v === null ? null : [...typesOf(v.types)].join(' '));
  }
  // The update callback, once, as a task; `finished` follows it when nothing shows.
  function callUpdate(v) {
    if (v.called) return;
    v.called = true;
    queueTask(() => {
      let result;
      const failed = (reason) => {
        v.updateCallbackDone.reject(reason);
        v.updated = false;
        skipTransition(v, reason);
      };
      try {
        result = v.update === null ? undefined : Reflect.apply(v.update, undefined, []);
      } catch (e) {
        failed(e);
        return;
      }
      Reflect.apply(promiseThen, NativePromise.resolve(result), [() => {
        v.updateCallbackDone.resolve(undefined);
        if (v.over) return;
        v.step = 'seen';
        hostCall('vt.changed', '');
        wantFrame();
      }, failed]);
    });
  }
  // What shows of it is taken away, and the page drawn as ever.
  function endTransition(v) {
    if (v.over) return;
    v.over = true;
    if (activeTransition !== v) return;
    activeTransition = null;
    tellTransition(null);
    hostCall('vt.end', '');
    layoutChanged();
  }
  function skipTransition(v, reason) {
    if (v.over) return;
    if (v.leaves) hostCall('vt.stay', '');
    endTransition(v);
    if (!v.ready.settled) {
      v.ready.settled = true;
      markHandled(v.ready.promise);
      v.ready.reject(reason);
    }
    if (!v.finished.settled) {
      v.finished.settled = true;
      Reflect.apply(promiseThen, v.updateCallbackDone.promise, [() => v.finished.resolve(undefined), (e) => v.finished.reject(e)]);
    }
    callUpdate(v);
  }
  // Whether a script's animation of one of its boxes has not ended.
  function animatesTransition() {
    for (const a of tracked) {
      const s = anims.get(a), e = s.effect ? effects.get(s.effect) : null;
      if (!s.css && e && inTransition(e.pseudo) && ['running', 'paused'].includes(playState(s))) return true;
    }
    return false;
  }
  const inTransition = (pseudo) => pseudo !== null && pseudo.startsWith('::view-transition');
  // A frame, before its callbacks: whether these wait, the page as it was still showing.
  function stepViewTransition() {
    const v = activeTransition;
    if (!v) return false;
    if (v.step === 'update') return true;
    let state = hostCall('vt.state', '');
    // (A page the host draws no more, without a word: it is not waited for.)
    if (state === 'wait' && ++v.waited > MOST_FRAMES_WAITED) state = 'not drawn';
    if (state === 'wait') {
      wantFrame();
      return v.step === 'seen';
    }
    v.waited = 0;
    if (state !== 'ready') {
      skipTransition(v, aborted('InvalidStateError', 'aborted because of invalid state. ' + (v.step === 'ask' ? 'Snapshot capture failed' : 'Animation start failed')));
      return false;
    }
    if (v.step === 'ask') {
      v.step = 'update';
      addInternalTimer(() => v.step === 'update' && skipTransition(v, aborted('TimeoutError', 'aborted because of timeout in DOM update. DOM update timed out')), UPDATE_TIMEOUT);
      callUpdate(v);
      return true;
    }
    if (v.step === 'seen') {
      if (hostCall('vt.show', '') !== '1') {
        skipTransition(v, aborted('InvalidStateError', 'aborted because of invalid state. Animation start failed'));
        return false;
      }
      layoutChanged();
      v.step = 'run';
      v.ready.settled = true;
      v.ready.resolve(undefined);
    } else if (hostCall('vt.step', '') !== 'run' && !animatesTransition() && !v.waits) {
      endTransition(v);
      settlePromise(v.finished, undefined);
      return false;
    }
    wantFrame();
    return false;
  }
