// Not part of the harbour's page. LilyFrame gives every page it shows inside a program the object `lilyframe`; a browser does not.
// This file stands for it, as the HUD's own alone.js does, with the same names. `program` is the other side, what the game holds: set, get, call, define, style.
if (!window.lilyframe?.watch) (() => {
  const known = {}, watchers = {}, functions = {}, defined = {};
  const store = (name, value) => { known[name] = value; for (const f of watchers[name] || []) f(value); };
  window.lilyframe = {
    values: new Proxy(known, { set: (_, name, value) => { store(name, value); return true; } }),
    watch(name, f) { (watchers[name] ||= []).push(f); if (name in known) f(known[name]); },
    provide(all) { Object.assign(functions, all); },
    app: new Proxy({}, { get: (_, name) => (...args) => Promise.resolve(defined[name]?.(...args)) }),
  };
  window.program = {
    set: store, get: (name) => known[name], call: (name, ...args) => functions[name]?.(...args), define: (name, f) => { defined[name] = f; },
    style: (name, value) => { const s = document.documentElement.style; if (value === '') s.removeProperty(name); else s.setProperty(name, value); },
  };
  document.addEventListener('DOMContentLoaded', () => { if (top === window) example(); });

  /** Opened in a tab of its own, without a game: one lamp is lit, the tide is rising, and the friends answer. */
  function example() {
    const fr = /lang=fr/.test(location.search), out = [[36, 34], [-9, 38], [-7, -6], [63, -2], [68, 28]], { set } = window.program; let time = 0, asked = 0;
    const lamps = [[28.5, 30.5, true], [7.5, 25.5, false], [15.5, 8.5, false], [38.5, 8.5, false], [43.5, 25.5, false]];
    const answers = fr
      ? { nour: 'Je vous entends.', basile: 'L’ancre tient bien. Un peu trop.', ines: 'J’ai toute une caisse. Où est ma lampe ?', theo: 'Plus un souffle de vent. Je rame.', mint: 'Il pleut ici, et c’est très bien.' }
      : { nour: 'I hear you.', basile: 'The anchor holds. A little too well.', ines: 'I have a whole crate. Where is my lamp?', theo: 'No wind left at all. I am rowing.', mint: 'It is raining here, and it is lovely.' };
    import('../world.js').then((world) => set('ground', world.MAP), () => set('ground', [...Array(44)].map((_, z) => [...Array(52)].map((_, x) => (Math.hypot(x - 26, (z - 22) * 1.2) < 9 ? 'g' : ' ')).join(''))));
    set('lamps', lamps); set('place', [26, 34, 0.5]); set('tide', 0.3); set('said', {}); set('sought', -1);
    const sail = () => { time += 0.1; set('boats', out.map(([x, z], i) => (i ? [x + 3 * Math.cos(time * 0.05 + i), z + 3 * Math.sin(time * 0.05 + i)] : [32.6, 29.4]))); set('tide', 0.3 + 0.7 * Math.min(1, time / 120)); }; sail(); setInterval(sail, 100);
    window.program.define('share', set);
    window.program.define('call', (who) => setTimeout(() => set('said', { ...known.said, [who]: answers[who] }), 700));
    window.program.define('seek', (n) => { clearTimeout(asked); set('sought', -1); requestAnimationFrame(() => set('sought', n)); asked = setTimeout(() => set('sought', -1), 5200); });
  }
})();
