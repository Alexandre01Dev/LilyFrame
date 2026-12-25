'use strict';
// Pages that hold themselves in an iframe, straight, by a fragment, one by the other, by a redirect, by a script: how often each
// address is asked of the server, and which `load` each page hears, its own (`window`) and its iframe's, by its depth.
const { onLoopbacks } = require('../loopbacks.cjs');

const HOLDS = { '/self': () => '/self', '/hash': (n) => `/hash#${n}`, '/two': () => '/one', '/one': () => '/two', '/in': () => '/x', '/x': () => '/x', '/turn': () => '/turned', '/goes': () => 'about:blank' };
const page = (src, more = '') => `<!doctype html><body><script>
    const say = (what) => fetch('/say?' + encodeURIComponent(location.ancestorOrigins.length + ' ' + what), { keepalive: true });
    addEventListener('load', () => say('window'));</script>
  <iframe src="${src}" onload="say('iframe ' + this.contentDocument.URL.replace(/^http:..[^/]*/, ''))"></iframe>${more}`;

/** `run(open)`: each page opened by `open(url)`, what its server was asked and what its pages said, once nothing came for 2 s. */
async function site() {
  let asked, said, last, n;
  const port = await onLoopbacks((req, res) => {
    const { pathname, search } = new URL(req.url, 'http://any');
    last = Date.now();
    if (pathname === '/say') { said.push(decodeURIComponent(search.slice(1))); return res.writeHead(204).end(); }
    if (pathname !== '/favicon.ico') asked[pathname] = (asked[pathname] || 0) + 1;
    if (pathname === '/turned') return res.writeHead(302, { location: '/turn' }).end();
    const src = HOLDS[pathname];
    // (Without an end of its own, a page would go on for as long as it is let.)
    if (!src || Object.values(asked).reduce((a, b) => a + b, 0) > 20) return res.writeHead(404).end();
    res.writeHead(200, { 'content-type': 'text/html', 'cache-control': 'no-store' });
    return res.end(page(src(++n), pathname === '/goes' ? "<script>addEventListener('load', () => setTimeout(() => { frames[0].location = '/goes'; }, 50));</script>" : ''));
  });
  return {
    async run(open) {
      const report = {};
      for (const name of ['self', 'hash', 'two', 'in', 'turn', 'goes']) {
        [asked, said, last, n] = [{}, [], Date.now() + 2000, 0];
        open(`http://127.0.0.1:${port}/${name}`);
        // (The first window of an app on a busy machine: until its page is heard, 20 s at most.)
        const end = Date.now() + 20000;
        while (Date.now() - last < 2000 || (!said.includes('0 window') && Date.now() < end)) await new Promise((done) => setTimeout(done, 100));
        report[name] = { asked, said: said.sort() };
      }
      return report;
    },
  };
}
module.exports = { site };
