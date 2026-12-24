'use strict';
// A page that writes its `location` while it is read: whether the rest of it is still read, for each kind of address.
// Each case's page, of this machine's server, says once what it heard: when it is left, or 700 ms after. chromium-stays.json
// has Chromium 152's (chrome-headless-shell 152.0.7977.30, a new profile, two runs alike).
const http = require('node:http');

const END = (n) => `'/end?n=${n}&c=' + encodeURIComponent(c)`;
const CASES = {
  'nothing written': '',
  // The same page: nothing stops.
  'a fragment': `location = '#part';`,
  'the hash': `location.hash = 'part';`,
  'its address with a fragment': `location = location.href + '#part';`,
  'a script': `location = 'javascript:void 0';`,
  // Refused.
  'a data address': `location = 'data:text/html,<title>data</title>';`,
  'a file': `location = 'file:///nowhere';`,
  'no address': `try { location = 'http://['; } catch (e) { told.push(e.name); }`,
  // Another program's, or nobody's.
  mailto: `location = 'mailto:a@unbound.test';`,
  tel: `location = 'tel:123';`,
  'a scheme nobody handles': `location = 'nobody-handles:x';`,
  // Pages of no server.
  'about:blank': `location = 'about:blank';`,
  'a blob': `location = URL.createObjectURL(new Blob(['<!doctype html><title>blob</title>'], { type: 'text/html' }));`,
  // Answered with nothing to show: the page stays as it was when it went.
  'no content': `location = '/nothing?c=' + encodeURIComponent(c);`,
  // Not answered: an empty page takes its place.
  'refused by nobody there': `location = 'http://127.0.0.1:' + CLOSED + '/';`,
  'a host not found': `location = 'http://unbound-test.invalid/';`,
  'a port never asked': `location = 'http://127.0.0.1:1/';`,
  // Two in a row.
  'a page, then a page': `location = ${END(1)}; location = ${END(2)};`,
  'a page, then a fragment': `location = ${END(1)}; location = '#part';`,
  'a page, then a data address': `location = ${END(1)}; location = 'data:text/html,x';`,
  'a page, then mailto': `location = ${END(1)}; location = 'mailto:a@unbound.test';`,
  'mailto, then a page': `location = 'mailto:a@unbound.test'; location = ${END(2)};`,
  'a fragment, then a page': `location = '#part'; location = ${END(2)};`,
};
/** What the app decides, not the browser: main.cjs keeps the page, or loads the address itself. */
const APP = {
  'kept by the app': `location = '/end?app=keeps&n=1&c=' + encodeURIComponent(c);`,
  'loaded by the app itself': `location = '/end?app=loads&n=1&c=' + encodeURIComponent(c);`,
};

/** The site; `run(open, after)`: each case's page opened by `open(url)`, `after(name)` once it had its time. */
async function stays({ app = false } = {}) {
  const cases = { ...CASES, ...(app ? APP : {}) };
  const seen = {};
  const listen = (server) => new Promise((done) => server.listen(0, '127.0.0.1', () => done(server.address().port)));
  // (A port nobody listens at any more.)
  const none = http.createServer();
  const closed = await listen(none);
  await new Promise((done) => none.close(done));
  const port = await listen(
    http.createServer((req, res) => {
      const url = new URL(req.url, 'http://x'), c = url.searchParams.get('c');
      const mine = (seen[c] ||= []);
      if (url.pathname === '/note') {
        let body = '';
        req.on('data', (d) => (body += d)).on('end', () => { mine.push(body); res.writeHead(204).end(); });
        return;
      }
      if (url.pathname === '/nothing') { mine.push('asked for nothing'); res.writeHead(204).end(); return; }
      const html = (text) => res.writeHead(200, { 'content-type': 'text/html; charset=utf-8', 'cache-control': 'no-store' }).end(`<!doctype html>${text}`);
      if (url.pathname === '/end') {
        const n = url.searchParams.get('n');
        mine.push(`asked for ${n}`);
        setTimeout(() => html(`<title>end</title><script>navigator.sendBeacon('/note?c=${encodeURIComponent(c)}', 'came ${n}')</script>`), 200);
        return;
      }
      if (url.pathname !== '/page') { res.writeHead(404).end(); return; }
      html(`<title>page</title><body><script>
        const c = ${JSON.stringify(c)}, CLOSED = ${closed}, told = [];
        let said = false;
        const say = (how) => { if (!said) navigator.sendBeacon('/note?c=' + encodeURIComponent(c), how + ': ' + told.concat(document.readyState).join(', ')); said = true; };
        document.addEventListener('DOMContentLoaded', () => told.push('DOMContentLoaded'));
        addEventListener('load', () => told.push('load'));
        addEventListener('pagehide', () => say('left'));
        setTimeout(() => say('there'), 700);
        ${cases[c]}
        told.push('the rest, ' + document.readyState);
      </script><p id="after"></p><script>told.push('the next script' + (document.getElementById('after') ? '' : ' without its text'));</script>`);
    }),
  );
  return {
    async run(open, after = async () => {}) {
      for (const c of Object.keys(cases)) {
        open(`http://127.0.0.1:${port}/page?c=${encodeURIComponent(c)}`);
        // (Until the page it ends at has said so; after it left, two seconds for none asked for, ten for one asked for that a
        // busy machine has not run yet; twelve at most.)
        let left = 0;
        for (let i = 0; i < 240; i++) {
          await new Promise((done) => setTimeout(done, 50));
          const said = seen[c] || [], last = said.at(-1) || '';
          const most = said.some((s) => /^asked for \d/.test(s)) ? 200 : 40;
          if (/^(there|came)/.test(last) || (last.startsWith('left') && ++left > most)) break;
        }
        await after(c);
      }
      return Object.fromEntries(Object.keys(cases).map((c) => [c, seen[c] || []]));
    },
  };
}
module.exports = { stays };
