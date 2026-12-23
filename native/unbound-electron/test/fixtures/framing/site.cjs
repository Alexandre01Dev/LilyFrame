// Documents that say by whom they may be framed (`SAID`), each in an iframe held in one of the ways a page has (`WAYS`), of
// two sites of one server of this machine: `here` (http://127.0.0.1:PORT), whose page is the window's, and `there`
// (http://localhost:PORT). One that is shown runs its script, which tells the server. framing.test.cjs has what Chromium
// 152 showed of the same (chrome-headless-shell 152.0.7977.30, a new profile).
const { onLoopbacks } = require('../loopbacks.cjs');

const X = 'X-Frame-Options';
const C = 'Content-Security-Policy';
/** What a document's answer says, by name; HERE and THERE: the two origins. */
const SAID = {
  nothing: [],
  DENY: [X, 'DENY'],
  SAMEORIGIN: [X, 'SAMEORIGIN'],
  'in conflict': [X, 'DENY, SAMEORIGIN'],
  'no word of it': [X, 'NOTHING'],
  "'self'": [C, "frame-ancestors 'self'"],
  "'none'": [C, "frame-ancestors 'none'"],
  '*': [C, 'frame-ancestors *'],
  HERE: [C, 'frame-ancestors HERE'],
  THERE: [C, 'frame-ancestors THERE'],
  'HERE THERE': [C, 'frame-ancestors HERE THERE'],
  'DENY, and HERE': [X, 'DENY', C, 'frame-ancestors HERE'],
};

const quoted = (html) => html.replaceAll('&', '&amp;').replaceAll('"', '&quot;');
const frame = (src, attributes = '') => `<iframe width="30" height="30" ${attributes} src="${src}"></iframe>`;
/** The iframe that holds a document of `here` or `there` at `query`, by the way it is held. */
const WAYS = {
  "another site's": (here, there, query) => frame(`${there}/framed${query}`),
  "its own site's": (here, there, query) => frame(`${here}/framed${query}`),
  "its own site's, in another's page": (here, there, query) => frame(`${there}/between${query}`),
  "its own site's, in a srcdoc": (here, there, query) => `<iframe width="30" height="30" srcdoc="${quoted(frame(`${here}/framed${query}`))}"></iframe>`,
  "its own site's, sandboxed": (here, there, query) => frame(`${here}/framed${query}`, 'sandbox="allow-scripts"'),
  "its own site's, in a sandboxed page": (here, there, query) => frame(`${here}/between${query}`, 'sandbox="allow-scripts"'),
  "its own site's, in a sandboxed srcdoc": (here, there, query) => `<iframe width="30" height="30" sandbox="allow-scripts" srcdoc="${quoted(frame(`${here}/framed${query}`))}"></iframe>`,
  "its own site's, in a data:": (here, there, query) => frame(`data:text/html,${encodeURIComponent(frame(`${here}/framed${query}`))}`),
  'one sent on by a page that says it': (here, there, query) => frame(`${there}/moved${query}`),
  'one sent on to': (here, there, query) => frame(`${there}/moved-to${query}`),
};

/** The server of both sites; `run(go)` has a window go (`go(url)`) to a page of each way, and resolves to what was shown. */
async function site() {
  const shown = new Set();
  const asked = new Set();
  let here;
  let there;
  const port = await onLoopbacks((req, res) => {
    const url = new URL(req.url, here);
    const [way, said] = [url.searchParams.get('way'), url.searchParams.get('said')];
    const key = `${way} | ${said}`;
    const lines = (SAID[said] || []).map((line) => line.replaceAll('HERE', here).replaceAll('THERE', there).replaceAll(`T${here}`, there));
    const html = (body, more = []) => res.writeHead(200, ['content-type', 'text/html', 'cache-control', 'no-store', ...more]).end(`<!doctype html>${body}`);
    if (url.pathname === '/shown') {
      shown.add(key);
      return void res.writeHead(204).end();
    }
    const tells = `<script>fetch(${JSON.stringify(`/shown${url.search}`)}, { mode: 'no-cors' });</script>`;
    if (url.pathname === '/page') return void html(Object.keys(SAID).map((name) => WAYS[way](here, there, `?${new URLSearchParams({ way, said: name })}`)).join(''));
    if (url.pathname === '/between') return void html(frame(`${here}/framed${url.search}`));
    if (url.pathname === '/moved') return void res.writeHead(302, ['location', `/after${url.search}`, ...lines]).end();
    if (url.pathname === '/moved-to') return void res.writeHead(302, ['location', `/framed${url.search}`]).end();
    if (url.pathname === '/framed') asked.add(key);
    if (url.pathname === '/framed' || url.pathname === '/after') return void html(tells, url.pathname === '/framed' ? lines : []);
    res.writeHead(404).end();
  });
  here = `http://127.0.0.1:${port}`;
  there = `http://localhost:${port}`;
  const run = async (go) => {
    const out = {};
    for (const way of Object.keys(WAYS)) {
      await go(`${here}/page?${new URLSearchParams({ way })}`);
      // (Until all that this page may show was: nothing tells of what it does not.)
      for (let still = 0, before = -1; still < 12; still++) {
        await new Promise((ok) => setTimeout(ok, 100));
        if (shown.size + asked.size !== before) still = 0;
        before = shown.size + asked.size;
      }
      out[way] = Object.keys(SAID).filter((said) => shown.has(`${way} | ${said}`));
    }
    return out;
  };
  return { run };
}

module.exports = { site };
