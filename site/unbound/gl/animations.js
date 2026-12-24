// `element.animate`: the engine draws it with the page's own animations; its clock, its end and who waits for it are here.
import { Element } from './dom.js';
import { Target, Event } from './events.js';

const all = new Set();                                                      // those a script may still find
let last = 0;

export class Animation extends Target {
  constructor(element, frames, how) {
    super();
    const { id = '', playbackRate = 1, ...said } = typeof how === 'number' ? { duration: how } : how || {};
    this.$timing = { duration: 0, delay: 0, endDelay: 0, iterations: 1, iterationStart: 0, direction: 'normal', fill: 'none', easing: 'linear', ...said };
    if (this.$timing.duration === 'auto') this.$timing.duration = 0;
    Object.assign(this, { id, $element: element, $frames: listed(frames), $name: `s${++last}`, $rate: playbackRate, $from: null, $held: null });
    this.$promise();
    this.play();
    this.$given = true;
    this.$tell({ k: 'set', i: element.$n, f: keyframes(this.$frames), t: timing(this.$timing), s: this.$now });
  }
  get effect() { return { target: this.$element, getTiming: () => ({ ...this.$timing }), getKeyframes: () => this.$frames.map(one => ({ ...one })) }; }
  get $end() { const { duration, delay, endDelay, iterations } = this.$timing; return Math.max(0, delay + (duration && iterations && duration * iterations) + endDelay); }

  // ---- Its time ----
  get currentTime() { return this.$held ?? (this.$from === null ? null : (performance.now() - this.$from) * this.$rate); }
  set currentTime(at) { this.$to(+at, this.playState === 'paused'); }
  get playState() {
    const at = this.currentTime;
    if (at === null) return 'idle';
    return this.$done ? 'finished' : this.$held === null ? 'running' : 'paused';
  }
  get playbackRate() { return this.$rate; }
  set playbackRate(rate) { const at = this.currentTime; this.$rate = rate; if (at !== null) this.$to(at, this.playState === 'paused'); }
  play() {
    const at = this.currentTime, begins = this.$rate < 0 ? this.$end : 0;
    if (this.$done) this.$promise();
    this.$to(at === null || this.$done || at < 0 || at > this.$end ? begins : at, false);
  }
  pause() { this.$to(this.currentTime ?? 0, true); }
  reverse() { this.$rate = -this.$rate; this.play(); }
  finish() { this.$to(this.$rate < 0 ? 0 : this.$end, false); this.$look(); }
  cancel() {
    if (this.playState === 'idle') return;
    this.$from = this.$held = null;
    this.$forget();
    this.$tell({ k: 'cancel' });
    this.$fail(new DOMException('The animation was cancelled.', 'AbortError'));
    this.$promise();
    this.dispatchEvent(new Event('cancel'));
  }
  /** At a time of its own, held there or going on. */
  $to(at, held) {
    held ||= !this.$rate;
    this.$done = false;
    this.$held = held ? at : null;
    this.$from = held ? null : performance.now() - at / this.$rate;
    all.add(this);
    if (this.$given) this.$tell({ k: 'state', s: this.$now });
    clearTimeout(this.$timer);
    const left = (this.$rate < 0 ? at : this.$end - at) / Math.abs(this.$rate);
    if (!held && left < 2e9) this.$timer = setTimeout(() => this.$look(), left);
  }
  /** At its end: it stays there, and those who wait hear of it. */
  $look() {
    const at = this.currentTime, end = this.$rate < 0 ? 0 : this.$end;
    if (this.$done || this.$held !== null || at === null || (this.$rate < 0 ? at > end : at < end)) return;
    Object.assign(this, { $done: true, $held: end });
    this.$tell({ k: 'state', s: this.$now });
    this.$element.$doc.$ask('moment');                                     // (who hears of it finds it where it ended)
    if (!/forwards|both/.test(this.$timing.fill)) this.$forget();
    this.$keep(this);
    this.dispatchEvent(Object.assign(new Event('finish'), { currentTime: end }));
  }
  $forget() { clearTimeout(this.$timer); all.delete(this); }
  $promise() { this.finished = new Promise((keep, fail) => Object.assign(this, { $keep: keep, $fail: fail })); this.finished.catch(() => {}); }
  get $now() { return { at: this.currentTime, rate: this.$rate, held: this.$held !== null }; }
  $tell(record) { if (this.$element.isConnected) this.$element.$doc.$tell({ o: 'anim', u: this.$name, ...record }); }
}
for (const type of ['finish', 'cancel']) Object.defineProperty(Animation.prototype, 'on' + type, { get() { return this.$handler(type); }, set(listener) { this.$setHandler(type, listener); } });

Element.prototype.animate = function (frames, how) { return new Animation(this, frames, how); };
Element.prototype.getAnimations = function ({ subtree } = {}) { return [...all].filter(one => one.$element === this || (subtree && this.contains(one.$element))); };
/** Before a picture: those that reached their end say so, so that what was animated is not seen once more as it was. */
export const ends = () => { for (const one of all) one.$look(); };

// ---- As the engine reads them ----
/** Keyframes as a list, whether they were said one by one or property by property. */
function listed(frames) {
  if (frames?.[Symbol.iterator]) return [...frames];
  const { offset = [], easing = [], composite, ...properties } = frames || {}, by = new Map();
  for (const [name, said] of Object.entries(properties)) {
    [said].flat().forEach((value, i, { length }) => {
      const at = [offset].flat()[i] ?? (length > 1 ? i / (length - 1) : 1);
      by.set(at, { ...by.get(at), offset: at, easing: [easing].flat()[i] ?? [easing].flat()[0] ?? 'linear', [name]: value });
    });
  }
  return [...by.values()].sort((a, b) => a.offset - b.offset);
}
/** Each with its place, evenly between those that say theirs. */
function keyframes(list) {
  const at = list.map(one => one.offset ?? null);
  if (at.length > 1) at[0] ??= 0;
  at[at.length - 1] ??= 1;
  return list.map(({ offset, easing = 'linear', composite, ...said }, i) => {
    const next = at.findIndex((one, k) => k >= i && one !== null);
    if (next > i) at[i] = at[i - 1] + (at[next] - at[i - 1]) / (next - i + 1);
    return { o: at[i], e: easing, d: Object.entries(said).map(([name, value]) => [name === 'cssOffset' ? 'offset' : name === 'cssFloat' ? 'float' : name.replace(/[A-Z]/g, c => '-' + c.toLowerCase()), String(value)]) };
  });
}
const timing = ({ duration, delay, endDelay, iterations, iterationStart, direction, fill, easing }) => ({ d: duration, de: delay, ed: endDelay, n: iterations === Infinity ? null : iterations, s: iterationStart, di: direction, fi: fill, e: easing });
