// Run in every page, and in its iframes' pages, before their own scripts.
(() => {
  'use strict';
  const G = globalThis, apply = Reflect.apply, now = Date.now;
  const slice = Function.prototype.call.bind(String.prototype.slice);

  // The engine's own object, handed out once, opens the system's file dialogs: they are the application's to open.
  try { void G.lilyframe; } catch {}
  delete G.lilyframe;

  // A page that writes to its console without end fills neither the application's events nor its memory.
  const log = G.console;
  const say = log.warn;
  let lines = 0, all = 0, since = 0;
  for (const name of ['log', 'info', 'debug', 'warn', 'error', 'trace', 'dir', 'table', 'group', 'groupCollapsed', 'assert']) {
    const own = log[name];
    if (typeof own !== 'function') continue;
    log[name] = (...given) => {
      const t = now();
      if (!(t - since < 100)) { since = t; lines = 0; }
      if (lines >= 200 || all > 20000) return;
      lines++;
      if (++all > 20000) return apply(say, log, ['this page has written 20000 lines: its console is closed']);
      for (let i = 0; i < given.length; i++) if (typeof given[i] === 'string' && given[i].length > 4096) given[i] = slice(given[i], 0, 4096) + '…';
      return apply(own, log, given);
    };
  }
})();
