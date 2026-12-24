'use strict';
// `window.location` written by a page of the web: where its window goes, what of the page still runs, and what an iframe may
// not do with it. Each case is a page of this machine's server; what is kept of it: the documents asked for, then what the
// pages said. chromium-site.json has what Chromium 152 did of the same (chrome-headless-shell 152.0.7977.30, a new
// profile, two runs alike).
const { onLoopbacks } = require('../loopbacks.cjs');

const SAYS = (c) => `<script>
  const c = ${JSON.stringify(c)}, END = '/end?c=' + encodeURIComponent(c);
  const say = (what) => navigator.sendBeacon('/note?c=' + encodeURIComponent(c), what);
  const safe = (f) => { try { return String(f()); } catch (e) { return e.name; } };
</script>`;
/** An iframe that writes the `location` of the pages around it. */
const OUT = `say('parent ' + safe(() => { parent.location = END; return 'written'; })); say('top ' + safe(() => { top.location = END; return 'written'; }))`;

/** What the page's script does (`script`), or its whole body; or the iframe it holds (`src` its site, its attributes, its script). */
const CASES = {
  'window.location, once it is read': { script: `addEventListener('load', () => setTimeout(() => { window.location = END; }, 50))` },
  'in a function': { script: `(function () { function go(address) { location = address; } go(END); })()` },
  'a var at the top': { script: `var location = END;` },
  'a var never written': { script: `var location; say('still ' + (location === window.location))` },
  'itself, a reload': { script: `const n = Number(sessionStorage.n || 0); sessionStorage.n = n + 1;
      if (n === 0) { sessionStorage.length0 = history.length; setTimeout(() => { window.location = window.location; }, 300); } else say('again, ' + (history.length - sessionStorage.length0) + ' steps more');` },
  'its address with a fragment': { script: `addEventListener('hashchange', () => say('hashchange ' + location.hash)); window.location = window.location.href + '#part'; say('now ' + location.hash)` },
  // The rest of its script runs on, and what it set going; nothing else of the page is read, and it never loads.
  'as it is read': { body: `<script>const told = []; for (const e of ['readystatechange', 'DOMContentLoaded']) document.addEventListener(e, () => told.push(e + ' ' + document.readyState));
      window.location = END + '&slow'; say('the rest of the script, ' + document.readyState + ', ' + told.join()); setTimeout(() => say('a timer, ' + told.join()), 50);</script><p id="after"></p>
      <script>say('the next script, ' + (document.getElementById('after') !== null)); addEventListener('load', () => say('load'));</script>` },
  // (Nor where there turns out to be nothing to show, no content: the page stays as it is.)
  'as it is read, to nothing': { body: `<script>window.location = '/nothing?c=' + encodeURIComponent(c); addEventListener('load', () => say('load')); setTimeout(() => say('a timer, ' + document.readyState), 100);</script><p id="after"></p>
      <script>say('the next script, ' + (document.getElementById('after') !== null));</script>` },
  'in DOMContentLoaded': { script: `document.addEventListener('DOMContentLoaded', () => { window.location = END + '&slow'; say('DOMContentLoaded, ' + document.readyState); }); addEventListener('load', () => say('load'));` },
  'in DOMContentLoaded, a picture on its way': { body: `<img src="/nothing?c=none">`, script: `document.addEventListener('DOMContentLoaded', () => { window.location = '/nothing?c=' + encodeURIComponent(c); say('DOMContentLoaded, ' + document.readyState); }); addEventListener('load', () => say('load')); setTimeout(() => say('a timer, ' + document.readyState), 700);` },
  'by a link as it is read': { body: `<a href="" id="a"></a><script>document.getElementById('a').href = END + '&slow'; document.getElementById('a').click(); say('clicked, ' + document.readyState);</script><script>say('the next script');</script>` },
  'a reload as it is read': { body: `<script>const n = Number(sessionStorage.m || 0); sessionStorage.m = n + 1; if (n === 0) { location.reload(); say('asked, ' + document.readyState); }</script><script>say('the next script ' + n);</script>` },
  'as it is read, by a deferred script': { body: `<script defer src="/deferred.js?c=a"></script><script defer src="/then.js?c=a"></script><script>addEventListener('DOMContentLoaded', () => say('DOMContentLoaded')); addEventListener('load', () => say('load'));</script>` },
  'twice': { script: `window.location = '/never?c=' + encodeURIComponent(c) + '&slow'; window.location = END;` },
  // A javascript: address runs in the page it is written for.
  'a script': { script: `window.location = "javascript:say('ran in ' + document.title)"; say('written')` },
  'a script for another site’s page': { frame: { of: 'other', script: `document.title = 'inner'; say('inner')` }, script: `addEventListener('load', () => say(safe(() => {
      document.getElementById('f').contentWindow.location = "javascript:say('ran in ' + document.title)"; return 'written'; })))` },
  // An iframe's words for the pages around it.
  'from another site’s iframe': { frame: { of: 'other', script: OUT } },
  'from a sandboxed one': { frame: { of: 'own', attributes: 'sandbox="allow-scripts"', script: OUT } },
  'from a sandboxed one of our origin': { frame: { of: 'own', attributes: 'sandbox="allow-scripts allow-same-origin"', script: OUT } },
  'to a script, from another site’s iframe': { frame: { of: 'other', script: `say('parent ' + safe(() => { parent.location = "javascript:say('ran in ' + document.title)"; return 'written'; }))` } },
};

/** The site, served by this machine; `run(open, expected)`: each case's page opened by `open(url)`, what was asked and said. */
async function site() {
  const seen = {};
  const port = await onLoopbacks((req, res) => {
    const url = new URL(req.url, 'http://x'), c = url.searchParams.get('c');
    const mine = (seen[c] ||= { asked: [], said: [] });
    if (url.pathname === '/note') {
      let body = '';
      req.on('data', (d) => (body += d)).on('end', () => { mine.said.push(body); res.writeHead(204).end(); });
      return;
    }
    const { script, body, frame } = CASES[c] || {};
    const html = (text, after = 0) => setTimeout(() => res.writeHead(200, { 'content-type': 'text/html; charset=utf-8', 'cache-control': 'no-store' }).end(`<!doctype html>${text}`), after);
    if (url.pathname === '/nothing') { mine.asked.push('nothing'); setTimeout(() => res.writeHead(204).end(), 300); return; }
    if (url.pathname === '/deferred.js' || url.pathname === '/then.js') {
      res.writeHead(200, { 'content-type': 'text/javascript' }).end(url.pathname === '/then.js' ? "say('the next one');" : "window.location = END + '&slow'; say('deferred');");
      return;
    }
    if (!['/page', '/end', '/never', '/inner'].includes(url.pathname)) { res.writeHead(404).end(); return; }
    mine.asked.push(url.pathname.slice(1));
    if (url.pathname === '/end') html(`<title>end</title>${SAYS(c)}<script>say('came, referrer ' + new URL(document.referrer).pathname)</script>`, url.searchParams.has('slow') ? 400 : 0);
    else if (url.pathname === '/never') html('<title>never</title>', 400);
    else if (url.pathname === '/inner') html(`<title>inner</title>${SAYS(c)}<script>${frame.script}</script>`);
    else {
      const held = frame ? `<iframe id="f" ${frame.attributes || ''} src="http://${frame.of === 'own' ? '127.0.0.1' : 'localhost'}:${port}/inner?c=${encodeURIComponent(c)}"></iframe>` : '';
      html(`<title>page</title>${SAYS(c)}<body>${body || ''}${script ? `<script>${script}</script>` : ''}${held}`);
    }
  });
  return {
    async run(open, expected = null) {
      const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
      for (const c of Object.keys(CASES)) {
        open(`http://127.0.0.1:${port}/page?c=${encodeURIComponent(c)}`);
        // (As much as `expected` has of it, and the time for what should not come. Twelve seconds at most: two processes
        // begin for a page that goes elsewhere, 1.7 s of a machine with 90 programs waiting for its 8 cores, 3.6 at most of 60.)
        const missing = () => ['asked', 'said'].some((what) => (seen[c]?.[what].length || 0) < expected[c][what].length);
        for (let i = 0; expected && i < 240 && missing(); i++) await sleep(50);
        await sleep(expected ? 500 : 1300);
      }
      return Object.fromEntries(Object.keys(CASES).map((c) => [c, seen[c] || null]));
    },
  };
}
module.exports = { site };
