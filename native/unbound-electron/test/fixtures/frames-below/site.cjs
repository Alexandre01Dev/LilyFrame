// A page taller and wider than its window, of 400 by 300, with an iframe in each place there is (`PLACES`): in view, under
// its edge, far from it, not shown. Each iframe's page runs a script, has a picture and iframes of its own, whose pages have
// the same; all of it asks this machine's server, which keeps what was asked for (`run`). frames-below.test.cjs has what
// Chromium 152 asked for of the same page (chrome-headless-shell 152.0.7977.30, a new profile, a window of that size).
const { onLoopbacks } = require('../loopbacks.cjs');

/** Each iframe's attributes and its box: its left and its top (null: not shown), of 100 by 50. */
const PLACES = {
  'in view': ['', 10, 10],
  'just below': ['', 10, 310],
  below: ['', 10, 1000],
  'far below': ['', 10, 20000],
  beside: ['', 900, 10],
  above: ['', 10, -500],
  'not shown': ['', null],
  "of another site's, just below": ['', 120, 310],
  "of another site's, far below": ['', 120, 20000],
  'srcdoc, just below': ['', 230, 310],
  'srcdoc, far below': ['', 230, 20000],
  'added later, just below': ['', 10, 370],
  'added later, far below': ['', 10, 20100],
  'lazy, in view': ['loading="lazy"', 120, 10],
  'lazy, just below': ['loading="lazy"', 120, 370],
  'lazy, far below': ['loading="lazy"', 120, 20100],
  'lazy, not shown': ['loading="lazy"', null],
};
const PICTURE = Buffer.from('R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7', 'base64');

/** The server; `run(go)` has the window go (`go(url)`) to the page, and resolves to what was asked for, by the place. */
async function site() {
  const asked = new Set();
  let last = Date.now();
  let here;
  let there;
  // (`of`: the place, then the way from there: `its iframe`.)
  const inside = (origin, of, deeper) =>
    `<body style="margin: 0"><script>fetch(${JSON.stringify(`${origin}/asked?${encodeURIComponent(`${of}: ran`)}`)}, { mode: 'no-cors' });</script>` +
    `<img src="${origin}/asked?${encodeURIComponent(`${of}: picture`)}" width="5" height="5">` +
    (deeper ? `<iframe width="40" height="20" src="${origin}/iframe?${encodeURIComponent(`${of}: its iframe`)}"></iframe><iframe loading="lazy" width="40" height="20" src="${origin}/iframe?${encodeURIComponent(`${of}: its lazy iframe`)}"></iframe>` : '');
  const iframe = ([place, [attributes, left, top]]) => {
    const from = place.startsWith('of another') ? there : here;
    const page = place.startsWith('srcdoc') ? `srcdoc="${inside(here, place, true).replaceAll('&', '&amp;').replaceAll('"', '&quot;')}"` : `src="${from}/iframe?${encodeURIComponent(place)}"`;
    return `<iframe ${attributes} style="${left === null ? 'display: none' : `position: absolute; left: ${left}px; top: ${top}px; width: 100px; height: 50px; border: 0`}" ${page}></iframe>`;
  };
  const places = (later) => Object.entries(PLACES).filter(([place]) => place.startsWith('added') === later).map(iframe).join('');
  const port = await onLoopbacks((req, res) => {
    const url = new URL(req.url, here);
    const of = decodeURIComponent(url.search.slice(1));
    const html = (body) => res.writeHead(200, { 'content-type': 'text/html', 'cache-control': 'no-store' }).end(`<!doctype html>${body}`);
    last = Date.now();
    if (url.pathname === '/page') {
      const later = JSON.stringify(places(true)).replaceAll('<', '\\u003c');
      return void html(`<body style="margin: 0"><div style="width: 2000px; height: 21000px"></div>${places(false)}<script>onload = () => setTimeout(() => document.body.insertAdjacentHTML('beforeend', ${later}), 200);</script>`);
    }
    if (url.pathname === '/iframe') return void html(inside(`http://${req.headers.host}`, of, !of.includes(':')));
    if (url.pathname !== '/asked') return void res.writeHead(404).end();
    asked.add(of);
    res.writeHead(200, { 'content-type': 'image/gif' }).end(PICTURE);
  });
  here = `http://127.0.0.1:${port}`;
  there = `http://localhost:${port}`;
  const run = async (go) => {
    await go(`${here}/page`);
    // (Until a second and a half goes by without a request: nothing tells of those that never come.)
    while (Date.now() - last < 1500) await new Promise((ok) => setTimeout(ok, 100));
    return Object.fromEntries(Object.keys(PLACES).map((place) => [place, [...asked].filter((of) => of.startsWith(`${place}: `)).map((of) => of.slice(place.length + 2)).sort()]));
  };
  return { run };
}

module.exports = { site };
