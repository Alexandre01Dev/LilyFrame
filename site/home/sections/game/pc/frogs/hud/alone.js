// Not part of the HUD. LilyFrame gives every page it shows inside a program the object `lilyframe`; a browser does not.
// This file stands for it, with the same names (values, watch, provide, app, data-value, data-show, data-call), so that the page
// also opens in a browser. `program` is the other side, what the game holds: set, call, define, style.
if (!window.lilyframe?.watch) (() => {
  const known = {}, watchers = {}, functions = {}, defined = {};
  const show = (name, value) => { for (const e of document.querySelectorAll(`[data-value="${name}"]`)) e.textContent = value ?? ''; for (const e of document.querySelectorAll(`[data-show="${name}"]`)) e.hidden = !value; };
  const store = (name, value) => { known[name] = value; for (const f of watchers[name] || []) f(value); show(name, value); };
  const ask = (name, args) => Promise.resolve(defined[name]?.(...args));
  window.lilyframe = {
    values: new Proxy(known, { set: (_, name, value) => { store(name, value); return true; } }),
    watch(name, f) { (watchers[name] ||= []).push(f); if (name in known) f(known[name]); },
    provide(all) { Object.assign(functions, all); },
    app: new Proxy({}, { get: (_, name) => (...args) => ask(name, args) }),
  };
  window.program = {
    set: store, get: (name) => known[name], call: (name, ...args) => functions[name]?.(...args), define: (name, f) => { defined[name] = f; },
    style: (name, value) => { const s = document.documentElement.style; if (value === '') s.removeProperty(name); else s.setProperty(name, value); },
    /** The pieces that ask for a `backdrop-filter`. A page in a frame cannot see what lies behind the frame, so here the game draws their glass itself. */
    glass: () => { if (!asks) takeOver(); return document.querySelectorAll(asks.where); },
    /** What that filter says for a piece, from its computed style: how soft, in pixels, how bright, how much of the colours stays. */
    filter: (s) => ({ blur: asks.blur * parseFloat(getComputedStyle(document.documentElement).fontSize), light: +(asks.light.startsWith('var') ? s.getPropertyValue(asks.light.slice(4, -1)) : asks.light) || 1, hues: +asks.hues }),
  };
  let asks = null;
  const takeOver = () => {
    // (An older browser leaves out a property it does not know: then what hud.css says is written here once more.)
    const rule = [...document.styleSheets].flatMap((s) => [...s.cssRules]).find((r) => r.style?.backdropFilter), said = rule?.style.backdropFilter ?? 'blur(.8rem) brightness(var(--light)) saturate(.5)';
    asks = { where: rule?.selectorText ?? '.glass' }; [, asks.blur, asks.light, asks.hues] = /blur\((.*?)rem\) brightness\((.*)\) saturate\((.*)\)/.exec(said); if (rule) rule.style.backdropFilter = '';
  };
  document.addEventListener('DOMContentLoaded', () => { for (const name in known) show(name, known[name]); if (top !== window) return; if (location.search.includes('play')) document.body.append(Object.assign(document.createElement('script'), { type: 'module', src: '../window.js' })); /* (the whole game, in this window) */ else example(); });
  document.addEventListener('click', (event) => { const e = event.target.closest?.('[data-call]'); if (e) ask(e.dataset.call, JSON.parse(e.dataset.with || '[]')); });

  /** Opened in a tab of its own, without a game: a few values, so that there is something to see. */
  function example() {
    document.documentElement.style.background = '#0A232B';
    if (!functions.notify) return;
    document.documentElement.style.background = '#0A232B url(../still.jpg) center / cover';
    const land = (z) => [...Array(52)].map((_, x) => (Math.hypot(x - 26, (z - 22) * 1.2) < 6 ? 'g' : x === 26 && z > 22 && z < 40 ? 'p' : z === 22 && x > 26 && x < 44 ? 's' : ' ')).join('');
    const values = { task: 'Light the five lamps', until: 'Under water in', left: 97, water: 0.35, health: 72, ground: [...Array(44)].map((_, z) => land(z)), place: [26, 27, 0.3], lamps: [[27, 20, true], [12, 14, false], [44, 22, false], [30, 4, false], [6, 30, false]], pads: [[31, 25]], bag: [['lantern', 1, 'Lantern'], ['orange', 2, 'Orange'], ['plank', 3, 'Planks'], ['net', 0, 'Net'], ['whistle', 1, 'Whistle']], hand: 0, aim: null, over: null };
    for (const name in values) store(name, values[name]);
    functions.notify({ kind: 'friend', who: 'nour', title: 'Lily is back', text: 'She saw your lamp' });
    functions.notify({ kind: 'message', id: 'orange', who: 'ines', title: 'Moss', text: 'I have oranges. Only oranges. Want one?', answers: ['Yes please', 'Keep them'] });
    document.addEventListener('keydown', (event) => { if (/^[1-5]$/.test(event.key)) store('hand', event.key - 1); if (event.key === 'f') functions.pick(0); if (event.key === 'g') functions.pick(1); });
  }
})();
