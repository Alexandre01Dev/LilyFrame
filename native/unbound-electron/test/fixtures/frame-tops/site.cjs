// Pages two and three iframes in, and the top page: what each finds of the other (`top`, `parent.parent`, `event.source`)
// and what of their messages gets through, by whose pages are around (`NESTS`). Each page tells this machine's server what
// it saw. frame-tops.test.cjs has what Chromium 152 says of the same pages (chrome-headless-shell 152.0.7977.30).
const { onLoopbacks } = require('../loopbacks.cjs');

/** The pages from the top one's iframe in: the page's own site, another, or a srcdoc its sandbox gives no origin. */
const NESTS = {
  'own, own': ['own', 'own'],
  'other, other': ['other', 'other'],
  'other, own': ['other', 'own'],
  'own, other': ['own', 'other'],
  'no origin, other': ['none', 'other'],
  'other, own, other': ['other', 'own', 'other'],
};

/** A page: `says` posts what it found of the windows around it, then what it hears. */
const inner = `<script>
  const read = (g) => { try { const v = g(); return typeof v === 'object' && v !== null ? 'object' : String(v); } catch (e) { return e.name; } };
  const heard = [];
  const say = () => fetch('/said?NEST', { method: 'POST', body: JSON.stringify({
    'top is parent': top === parent, 'top from its parent': parent.top === top, 'parent.parent is top': parent.parent === top, 'the page out from there': parent.parent.parent === top,
    'top.length': read(() => top.length), 'top[0] is parent': top[0] === parent, 'a frame of top by name': read(() => top.frames.beside === top[1]), 'a page around there': read(() => top[1].parent === top),
    'heard': heard }) });
  addEventListener('message', (e) => { heard.push([e.data, e.source === top ? 'top' : e.source === parent ? 'parent' : 'another', e.origin].join(' ')); say(); });
  top.postMessage('to all', '*');
  top.postMessage('to its site', 'OWN');
  top.postMessage('to another site', 'OTHER');
  top.postMessage('to mine', '/');
  top[1].postMessage('to the one beside', '*');
  say();
</script>`;

async function site() {
  const said = {};
  let last = Date.now();
  let own;
  let other;
  const link = (nest, depth) => {
    const kinds = NESTS[nest];
    const query = `${encodeURIComponent(nest)}&${depth}`;
    if (kinds[depth] === 'none') return `sandbox="allow-scripts" srcdoc="${page(nest, depth).replaceAll('&', '&amp;').replaceAll('"', '&quot;')}"`;
    return `src="${kinds[depth] === 'own' ? own : other}/in?${query}"`;
  };
  const page = (nest, depth) =>
    depth === NESTS[nest].length - 1
      ? inner.replace('NEST', () => encodeURIComponent(nest)).replaceAll('OWN', () => own).replaceAll('OTHER', () => other)
      : `<script>addEventListener('message', (e) => parent.postMessage('the page between heard ' + e.data, '*'));</script><iframe width="200" height="60" ${link(nest, depth + 1)}></iframe>`;
  const top = (nest) => `<iframe id="f" width="300" height="100" ${link(nest, 0)}></iframe><iframe name="beside" width="100" height="50" src="${other}/beside?${encodeURIComponent(nest)}"></iframe><script>
    const f = document.getElementById('f'), heard = [];
    addEventListener('message', (e) => {
      heard.push([e.data, e.source === f.contentWindow ? 'from its iframe' : e.source.parent === f.contentWindow ? 'from an iframe of it' : e.source.parent.parent === f.contentWindow ? 'from one in that' : 'from another', e.source.top === window, e.origin].join(' '));
      if (e.data === 'to all') { e.source.postMessage('back to all', '*'); e.source.postMessage('back to it', e.origin === 'null' ? '*' : e.origin); e.source.postMessage('back to another', 'http://127.0.0.1:1'); }
      fetch('/heard?${encodeURIComponent(nest)}', { method: 'POST', body: JSON.stringify(heard) });
    });
  </script>`;
  const port = await onLoopbacks((req, res) => {
    const url = new URL(req.url, own);
    const [nest, depth] = url.search.slice(1).split('&').map(decodeURIComponent);
    const html = (body) => res.writeHead(200, { 'content-type': 'text/html', 'cache-control': 'no-store' }).end(`<!doctype html>${body}`);
    last = Date.now();
    if (url.pathname === '/top') return void html(top(nest));
    if (url.pathname === '/in') return void html(page(nest, Number(depth)));
    if (url.pathname === '/beside') return void html(`<script>addEventListener('message', (e) => fetch('/besides?${encodeURIComponent(nest)}', { method: 'POST', body: JSON.stringify(e.data + ' ' + (e.source === parent) + ' ' + (e.source.top === top) + ' ' + e.origin) }));</script>`);
    let body = '';
    req.on('data', (d) => (body += d)).on('end', () => {
      res.writeHead(204).end();
      if (!body) return;
      const who = { '/said': 'the page in', '/heard': 'the top page heard', '/besides': 'the one beside heard' }[url.pathname];
      // (Two of a page's on their way at once come in any order: the one that says the most is its last.)
      const of = (said[nest] ||= {});
      if (body.length >= JSON.stringify(of[who] ?? '').length) of[who] = JSON.parse(body);
    });
  });
  own = `http://127.0.0.1:${port}`;
  other = `http://localhost:${port}`;
  const run = async (go) => {
    for (const nest of Object.keys(NESTS)) {
      await go(`${own}/top?${encodeURIComponent(nest)}`);
      last = Date.now();
      while (Date.now() - last < 1200) await new Promise((ok) => setTimeout(ok, 50));
    }
    return JSON.parse(JSON.stringify(said).replaceAll(own, 'OWN').replaceAll(other, 'OTHER'));
  };
  return { run };
}

module.exports = { site };
