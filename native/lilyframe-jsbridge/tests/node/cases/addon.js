// A native addon (../addon/addon.c, built by run.sh): what every N-API function the runtime has answers, as Node's do.
const path = require('path');
const addon = require(path.join(__dirname, '..', 'addon', 'build', 'addon.node'));
const show = (label, f) => {
  try { console.log(label, JSON.stringify(f())); } catch (e) { console.log(label, 'threw', e.constructor.name, e.code, e.message); }
};
console.log('exports', Object.keys(addon).sort((a, b) => (a < b ? -1 : a > b ? 1 : 0)).join(','), addon.VERSION, addon.napi8, addon.hello.name);
show('add', () => addon.add(2, 3.5));
show('add bad', () => addon.add('2', 3));
const a = addon.args.call('self', 1, 2);
console.log('args', a.argc, a.fourth, a.data, typeof a.self);
show('utf8', () => addon.utf8('héllo wörld', 64));
show('utf8 cut', () => addon.utf8('aaaaaé', 7));
show('utf8 cut inside', () => addon.utf8('aaaaaé', 6));
show('utf8 zero', () => addon.utf8('abc', 0));
show('utf8 bad', () => addon.utf8(12, 8));
console.log('kinds', [undefined, null, true, 1, 's', Symbol('x'), {}, () => {}, 10n].map((v) => addon.kind(v)).join(','));
show('numbers 3.7', () => addon.numbers(3.7));
show('numbers -1', () => addon.numbers(-1));
show('numbers 2^32+5', () => addon.numbers(2 ** 32 + 5));
show('numbers NaN', () => addon.numbers(Number.NaN));
show('numbers true', () => addon.numbers(true));
show('lastError', () => addon.lastError());
const c = addon.caught();
console.log('caught', c.before, c.during, c.after, c.error instanceof RangeError, c.error.code, c.error.message);
show('rethrow', () => addon.rethrow(new SyntaxError('given')));
show('rethrow value', () => addon.rethrow(42));
const errs = addon.errors();
console.log('errors', errs.map((e) => `${e.constructor.name}:${e.code}:${e.message}`).join(' '), errs.isError);
const o = addon.objects({ k: 'v' }, 'k');
console.log('objects', o[0], o[1], o[2] === Object.prototype, o[3], o[4], o[5], o[6], o.extra);
console.log('scopes', addon.scopes(), addon.refs({}), addon.externals());
const { Counter } = addon;
const n = new Counter(5);
console.log('counter', n.inc(), n.inc(), n.value, (n.value = 40), n.inc(), n instanceof Counter, Counter.name);
console.log('statics', Counter.describe(), Counter.LIMIT, Object.keys(Counter).join(','), Object.keys(Counter.prototype).join(','));
console.log('isCounter', addon.isCounter(n, Counter), addon.isCounter({}, Counter));
show('no new', () => Counter(1));
show('bad this', () => Counter.prototype.inc.call({}));
show('bad this getter', () => Object.getOwnPropertyDescriptor(Counter.prototype, 'value').get.call({}));
console.log('release', n.release());
show('released', () => n.inc());
class Sub extends Counter { twice() { this.inc(); return this.inc(); } }
console.log('subclass', new Sub(1).twice(), new Sub(0) instanceof Counter);
show('missing', () => require(path.join(__dirname, 'no-such.node')));
