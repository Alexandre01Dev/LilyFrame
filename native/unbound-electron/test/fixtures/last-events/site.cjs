// The events a page left gets, in it and in its iframes, as each of them tells this machine's server by a beacon: their order, what they say of themselves, what of a page still runs after them, how much it may send.
// last-events.test.cjs has what Chromium 152 did of the same (chrome-headless-shell 152.0.7977.30, a new profile).
const { onLoopbacks } = require('../loopbacks.cjs');

const TYPES = ['beforeunload', 'pagehide', 'visibilitychange', 'unload'];
/** The frames of a page, each with those in it; `other`: of another site. */
const FRAMES = { top: ['a', 'b', 'c'], a: ['a1'], a1: [], b: [], c: [] };

// (`nth`: the how manieth of its site's frames together, in Chromium, where they share their `top`; those of another site,
// in another process, are told in no order with these.)
const tell = `const tell = (what, more) => {
    let counts = window;
    try { if (top.location.href) counts = top; } catch {}
    counts.told = (counts.told || 0) + 1;
    navigator.sendBeacon('/said?' + new URLSearchParams({ nth: counts.told, frame, what, ...more }));
  };`;

/** Its script at an end, the frame is there. (A window's `load` does not wait for its iframes here, as Chromium's does.) */
const here = `navigator.sendBeacon('/here?' + frame);`;
/** Who is there before a page is left. */
const THERE = { frames: Object.keys(FRAMES), much: ['top', 'a'] };

/** The page of the frame `name`: each of its events told, once by a listener and once by its attribute. */
const framed = (name, own, other) => `<!doctype html><title>${name}</title><body>
  ${FRAMES[name].map((f) => `<iframe name="${f}" src="${f === 'c' ? other : own}/frame?name=${f}"></iframe>`).join('')}
  <script>const frame = '${name}'; ${tell}
    const heard = (how) => (e) => tell(e.type, { how, persisted: String(e.persisted), cancelable: e.cancelable, bubbles: e.bubbles, target: e.target === document ? 'document' : e.target === window ? 'window' : 'other', state: document.visibilityState });
    for (const type of ${JSON.stringify(TYPES)}) {
      (type === 'visibilitychange' ? document : window).addEventListener(type, heard('listener'));
      (type === 'visibilitychange' ? document : window)['on' + type] = heard('attribute');
    }
    ${here}
  </script>`;

const PAGES = {
  // Its frames, one within the other and of another site.
  frames: (own, other) => framed('top', own, other),
  // What it asks for later, in each of its events.
  after: () => `<!doctype html><title>after</title><body><script>const frame = 'top'; ${tell}
    for (const type of ['pagehide', 'unload']) addEventListener(type, () => {
      tell(type);
      Promise.resolve().then(() => tell(type + ', a promise')).then(() => tell(type + ', the next'));
      queueMicrotask(() => tell(type + ', a microtask'));
      setTimeout(() => tell(type + ', a timer'));
      requestAnimationFrame(() => tell(type + ', a frame'));
      const { port1, port2 } = new MessageChannel();
      port1.onmessage = () => tell(type + ', a message');
      port2.postMessage(1);
    });</script>`,
  // How much of it goes: its own bodies, and those of a frame of its site.
  much: (own) => `<!doctype html><title>much</title><body><iframe src="${own}/much?name=a"></iframe><script>const frame = 'top'; ${tell}
    const body = 'x'.repeat(30 * 1024);
    addEventListener('pagehide', () => {
      for (const n of [1, 2, 3]) navigator.sendBeacon('/said?' + new URLSearchParams({ frame, what: 'beacon ' + n }), body);
      for (const n of [1, 2, 3]) fetch('/said?' + new URLSearchParams({ frame, what: 'small ' + n }), { method: 'POST', body: 'x'.repeat(1500), keepalive: true }).catch(() => {});
    });
    ${here}</script>`,
  // How many of them: a thousand without a body.
  many: () => `<!doctype html><title>many</title><body><script>const frame = 'top'; ${tell}
    addEventListener('pagehide', () => {
      for (let n = 0; n < 1000; n++) navigator.sendBeacon('/said?' + new URLSearchParams({ frame, what: 'empty', n }));
    });</script>`,
  // Its last handler never ends.
  endless: () => `<!doctype html><title>endless</title><body><script>const frame = 'top'; ${tell}
    addEventListener('pagehide', () => { tell('pagehide'); for (;;); });
    addEventListener('unload', () => tell('unload'));</script>`,
  // It would stay.
  stays: () => `<!doctype html><title>stays</title><body><script>const frame = 'top'; ${tell}
    addEventListener('beforeunload', (e) => { tell('beforeunload'); e.preventDefault(); e.returnValue = 'stay'; });
    addEventListener('pagehide', () => tell('pagehide'));</script>`,
};

async function site() {
  let own;
  let other;
  let said = [];
  let there = new Set();
  let last = 0;
  const port = await onLoopbacks((req, res) => {
    const url = new URL(req.url, own);
    if (url.pathname === '/said') {
      last = Date.now();
      req.resume().on('end', () => {
        said.push({ search: url.search, ...Object.fromEntries(url.searchParams) });
        res.writeHead(204).end();
      });
      return;
    }
    if (url.pathname === '/here') {
      there.add(url.search.slice(1));
      req.resume();
      res.writeHead(204).end();
      return;
    }
    res.writeHead(200, { 'content-type': 'text/html', 'cache-control': 'no-store' });
    const name = url.searchParams.get('name');
    if (url.pathname === '/frame') res.end(framed(name, own, other));
    else if (url.pathname === '/much' && name) res.end(PAGES.much(own).replace(/<iframe.*?<\/iframe>/, '').replace("frame = 'top'", `frame = '${name}'`));
    else if (PAGES[url.pathname.slice(1)]) res.end(PAGES[url.pathname.slice(1)](own, other));
    else res.end(`<!doctype html><title>${url.pathname}</title><body>`);
  });
  own = `http://127.0.0.1:${port}`;
  other = `http://localhost:${port}`;
  const later = (ms) => new Promise((ok) => setTimeout(ok, ms));
  /** `go(url)`: the window goes there and has loaded it; `asked`: what it asked for in order, for a browser that says it. By
   *  page: what the server was told, in the order it was said, and how long the next page took. */
  const run = async (go, asked = null) => {
    const out = {};
    for (const name of Object.keys(PAGES)) {
      said = [];
      there = new Set();
      await go(`${own}/${name}`);
      for (let n = 0; n < 200 && (THERE[name] || []).some((f) => !there.has(f)); n++) await later(40);
      last = Date.now();
      await go(`${other}/next`);
      const took = Date.now() - last;
      while (Date.now() - last < 900) await later(50);
      const at = asked ? (one) => asked.indexOf(one.search) : (one) => one.nth;
      out[name] = { took, said: said.sort((a, b) => at(a) - at(b)).map(({ nth, search, ...one }) => one) };
    }
    return out;
  };
  return { run };
}

module.exports = { site };
