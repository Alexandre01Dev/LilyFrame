// The methods of one window's Map, Set, WeakMap and WeakSet on another window's collections, for keys of every kind: a
// collection answers the same whichever window's method asks it. Gives what differs, and how many checks were made.
(async () => {
  const wrong = [], N = 40;
  let checks = 0;
  const check = (what, got, wanted) => { checks++; if (!Object.is(got, wanted)) wrong.push(`${what}: ${String(got)}, not ${String(wanted)}`); };
  const frame = async () => { const f = document.createElement('iframe'); f.srcdoc = '<p>x'; document.body.append(f); await new Promise((r) => setTimeout(r, 60)); return f; };
  const objects = Array.from({ length: N }, () => ({})), symbols = Array.from({ length: N }, (_, i) => Symbol('s' + i)), long = 'long '.repeat(3000);
  const kinds = {
    string: (i) => 'k' + i, 'joined string': (i) => long + i, integer: (i) => i - 7, double: (i) => i + 0.25, object: (i) => objects[i], symbol: (i) => symbols[i],
    bigint: (i) => BigInt(i), 'large bigint': (i) => (1n << 90n) + BigInt(i), special: (i) => [NaN, -0, undefined, null, true, false, Infinity, ''][i % 8],
  };
  const methods = (W) => Object.fromEntries(['Map', 'Set', 'WeakMap', 'WeakSet'].map((c) => [c, Object.fromEntries(Object.getOwnPropertyNames(W[c].prototype)
    .filter((n) => typeof Object.getOwnPropertyDescriptor(W[c].prototype, n).value === 'function' && n !== 'constructor').map((n) => { const f = W[c].prototype[n]; return [n, (on, ...a) => Reflect.apply(f, on, a)]; }))]));
  const made = (W) => Object.fromEntries(Object.keys(kinds).map((k) => [k, { Map: new W.Map(), Set: new W.Set(), WeakMap: new W.WeakMap(), WeakSet: new W.WeakSet() }]));
  // The first half of the keys put in by the collection's own window, as it is made; the rest by the other one.
  const fill = (all, m, from, to) => {
    for (const [kind, key] of Object.entries(kinds)) for (let i = from; i < to; i++) {
      const k = key(i); m.Map.set(all[kind].Map, k, i); m.Set.add(all[kind].Set, k);
      if (kind === 'object' || kind === 'symbol') { m.WeakMap.set(all[kind].WeakMap, k, i); m.WeakSet.add(all[kind].WeakSet, k); }
    }
  };
  const compare = (what, all, own, other) => {
    fill(all, other, N / 2, N);
    for (const [kind, key] of Object.entries(kinds)) {
      const { Map: map, Set: set, WeakMap: weakMap, WeakSet: weakSet } = all[kind], count = kind === 'special' ? 8 : N, weak = kind === 'object' || kind === 'symbol';
      check(`${what}, ${kind}, map size`, map.size, count); check(`${what}, ${kind}, set size`, set.size, count);
      for (let i = 0; i < count; i++) for (const [who, m] of [['own', own], ['other', other]]) {
        const k = key(i), at = `${what}, ${kind} ${i}, ${who} `;
        check(at + 'map has', m.Map.has(map, k), true); check(at + 'map get', m.Map.get(map, k), kind === 'special' ? i + N - 8 : i); check(at + 'set has', m.Set.has(set, k), true);
        if (weak) { check(at + 'weak map has', m.WeakMap.has(weakMap, k), true); check(at + 'weak map get', m.WeakMap.get(weakMap, k), i); check(at + 'weak set has', m.WeakSet.has(weakSet, k), true); }
      }
      for (let i = 0; i < count; i++) { own.Map.set(map, key(i), 'own'); other.Map.set(map, key(i), 'other'); own.Set.add(set, key(i)); other.Set.add(set, key(i)); }
      check(`${what}, ${kind}, map size after the same keys`, map.size, count); check(`${what}, ${kind}, set size after the same keys`, set.size, count);
      // Taken out by one or the other in turn, then gone for both.
      for (let i = 0; i < count; i++) {
        const k = key(i), m = i % 2 ? own : other, at = `${what}, ${kind} ${i}, `;
        check(at + 'map delete', m.Map.delete(map, k), true); check(at + 'set delete', m.Set.delete(set, k), true);
        if (weak) { check(at + 'weak map delete', m.WeakMap.delete(weakMap, k), true); check(at + 'weak set delete', m.WeakSet.delete(weakSet, k), true); }
        for (const n of [own, other]) { check(at + 'map has it no more', n.Map.has(map, k), false); check(at + 'set has it no more', n.Set.has(set, k), false); }
      }
      check(`${what}, ${kind}, map size at the end`, map.size, 0); check(`${what}, ${kind}, set size at the end`, set.size, 0);
    }
  };
  const page = methods(window);
  const before = await frame(), beforeMethods = methods(before.contentWindow);
  const pages = [0, 1, 2].map(() => made(window)); for (const all of pages) fill(all, page, 0, N / 2);
  const after = await frame(), afterMethods = methods(after.contentWindow);
  compare("the page's, by an iframe made before", pages[0], page, beforeMethods);
  compare("the page's, by an iframe made after", pages[1], page, afterMethods);
  for (const [what, f, m, others] of [['an iframe\'s, by the page', before, beforeMethods, page], ['an iframe\'s, by another', after, afterMethods, beforeMethods]]) {
    const all = made(f.contentWindow); fill(all, m, 0, N / 2); compare(what, all, m, others);
  }
  // An iframe that is gone: its methods, taken before, on the page's; the page's on what it had made.
  const left = made(before.contentWindow); fill(left, beforeMethods, 0, N / 2); before.remove(); await new Promise((r) => setTimeout(r, 60));
  compare("the page's, by a removed iframe", pages[2], page, beforeMethods);
  compare("a removed iframe's, by the page", left, beforeMethods, page);
  return `${checks} checks, ${wrong.length} wrong${wrong.length ? ': ' + wrong.slice(0, 5).join('; ') : ''}`;
})
