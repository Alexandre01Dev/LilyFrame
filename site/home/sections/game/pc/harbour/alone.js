// Not part of the marsh's page. LilyFrame gives every page it shows inside a program the object `lilyframe`; a browser does not.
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

  /** Opened in a tab of its own, without a game: one lamp is lit, the water rises, and the friends answer. */
  async function example() {
    const { set } = window.program, { MAP, LAMPS } = await import('../world.js'), { strings } = await import('../strings.js'), { calls } = strings[/lang=fr/.test(location.search) ? 'fr' : 'en'].game;
    const ALL = 150, step = 0.1; let time = 40, asked = 0;
    set('ground', MAP); set('lamps', LAMPS.map((l, i) => [l.x + 0.5, l.z + 0.5, i === 0])); set('place', [26, 34, 0.5]);
    const pass = () => {
      time = time < ALL ? time + step : 0; set('water', Math.round(time / ALL * 200) / 200); set('left', Math.ceil(ALL - time));
      set('pads', LAMPS.map(({ from: [x, z], stop }, i) => (i ? [x + 3 * Math.cos(time * 0.05 + i * 1.7), z + 3 * Math.sin(time * 0.05 + i * 1.7)] : stop)));
    };
    pass(); setInterval(pass, step * 1000);
    window.program.define('share', set);
    window.program.define('call', (who) => setTimeout(() => set('said', { ...known.said, [who]: calls[who] }), 700));
    window.program.define('seek', (n) => { clearTimeout(asked); set('sought', -1); requestAnimationFrame(() => set('sought', n)); asked = setTimeout(() => set('sought', -1), 5200); });
  }
})();
