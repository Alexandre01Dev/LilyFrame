// Every way an iframe is sent elsewhere: by its own page, by the pages around it, by a link or a form of either. Each case
// is a page of this machine's server that holds an iframe `f`; what is kept of it: the documents asked for (with what the
// request says of who asked) and what the pages say, in the order the server heard them. chromium.json has what Chromium
// 152 did of the same (chrome-headless-shell 152.0.7977.30, a new profile, three runs).
const { onLoopbacks } = require('../loopbacks.cjs');

/** In every page: what it says to the server, with its case; when it has loaded; what it hears. */
const SAYS = (c, who) => `<script>
  const c = ${JSON.stringify(c)}, who = '${who}';
  const say = (what) => navigator.sendBeacon('/note?c=' + c + '&who=' + who, what);
  const safe = (f) => { try { return String(f()); } catch (e) { return e.name; } };
</script>`;
/** The first page of the iframe: what it does (`act`), once it has loaded and its own timer is over, but for `now`. */
const first = (c, act, now, wait = 60) => `<!doctype html><title>first</title>${SAYS(c, 'first')}<body>
  <a id=a>a link</a><form id=form><input name=field value="a b"></form>
  <script>
    const END = '/end?c=' + c;
    ${now ? act : `addEventListener('load', () => setTimeout(() => { ${act} }, ${wait}));`}
  </script>`;
/** Where it goes: says that it came, and from where. */
const end = (c, more = '') => `<!doctype html><title>end</title>${SAYS(c, 'end')}<body><script>
    say('came ' + location.pathname + location.hash + ', referrer ' + document.referrer + ', length ' + history.length + ', name ' + name + ', top ' + (top === window));
    ${more}
  </script>`;
/** The page around: `f` and its own script; each `load` of the iframe said, with what is reached of it. */
const top = (c, src, attributes, script, more) => `<!doctype html><title>top</title>${SAYS(c, 'top')}<body>
  <a id=out target=f>a link into it</a><form id=form target=f><input name=field value="a b"></form>
  <script>
    let loads = 0;
    const END = '/end?c=' + c;
    const heard = (f) => say('load ' + ++loads + ', length ' + history.length + ', there ' + safe(() => f.contentWindow.location.pathname) + ', src ' + f.getAttribute('src'));
    addEventListener('message', (e) => say('message ' + e.data + ', from it ' + (e.source === f.contentWindow)));
  </script>
  <iframe id=f name=f ${attributes} onload="heard(this)" ${src === null ? '' : `src="${src}"`} style="width: 300px; height: 200px"></iframe>${more || ''}
  <script>const f = document.getElementById('f'); ${script}</script>`;

/** Once the iframe has loaded: what the page around does. */
const then = (act) => `f.addEventListener('load', () => setTimeout(() => { ${act} }, 60), { once: true });`;
/** A real click at the middle of the iframe, on what covers it. */
const COVER = (act) => `document.body.style.margin = 0; document.body.innerHTML = '<div id=cover style="height: 200px; background: #ddd"></div>'; document.getElementById('cover').onclick = () => { ${act} };`;

/** A link of the page's whose address gives the text of a page, which says that it is there. */
const WRITES = `a.href = "javascript:'<p>written</p><script>parent.postMessage(document.body.textContent.slice(0, 7), \`*\`)</" + "script>'"; a.click()`;

/**
 * The cases: `own` and `other` are the two sites. `act`: what the iframe's page does; `now`: as it is read, `soon`: right
 * after its load; `at`: its site; `attributes`: the iframe's; `around`: the script of the page around; `click`: a real click
 * in it; `src`: in place of its page.
 */
const CASES = (own, other) => ({
  // By its own script.
  href: { act: `location.href = END` },
  'href as it is read': { act: `location.href = END`, now: true },
  assign: { act: `location.assign(END)` },
  replace: { act: `location.replace(END)` },
  reload: { act: `location.reload()` },
  hash: { act: `addEventListener('hashchange', () => say('hashchange ' + location.hash + ', length ' + history.length)); location.hash = 'there'` },
  'window.location': { act: `window.location = END + '#part'` },
  'to another site': { act: `location.href = '${other}' + END` },
  'from another site': { at: other, act: `location.href = END` },
  'from another site to ours': { at: other, act: `location.href = '${own}' + END` },
  'through another site': { act: `location.href = '${other}/round?c=' + c + '&to=' + encodeURIComponent('${own}' + END)` },
  'twice at once': { act: `location.href = '/slow?c=' + c; location.href = END` },
  'then taken out': { act: `location.href = '/slow?c=' + c; parent.postMessage('going', '*')`, around: `addEventListener('message', () => f.remove());` },
  'its last events': { act: `for (const e of ['beforeunload', 'pagehide', 'unload']) addEventListener(e, () => say(e)); location.href = '/slow?c=' + c; setTimeout(() => say('still there'), 100)` },
  'its name': { act: `name = 'another'; location.href = END` },
  // By a link in it.
  'a link': { act: `a.href = END; a.click()` },
  'a link that says nothing': { act: `a.href = END; a.rel = 'noreferrer'; a.click()` },
  'a link to _self': { act: `a.href = END; a.target = '_self'; a.click()` },
  'a link to _parent': { act: `a.href = END; a.target = '_parent'; a.click()` },
  'a link to _top': { act: `a.href = END; a.target = '_top'; a.click()` },
  'a link to a name': { act: `a.href = END; a.target = 'g'; a.click()`, more: `<iframe name=g></iframe>` },
  'a link, clicked': { act: `a.href = END; a.style = 'position: fixed; inset: 0; display: block'; say('ready')`, click: true },
  'a javascript: link': { act: `a.href = "javascript:say('ran in ' + who)"; a.click()` },
  // By a form of it.
  'a form': { act: `form.action = END; form.innerHTML += '<input name=c value="' + c + '">'; form.submit()` },
  'a form, posted': { act: `form.action = END; form.method = 'post'; form.submit()` },
  'a form, posted to another site': { act: `form.action = '${other}' + END; form.method = 'post'; form.submit()` },
  // (On its way before the page around has taken its turn to look at it: each page asked for once all the same.)
  'a link, its page just loaded': { act: `a.href = END; a.click()`, soon: true },
  'a form, its page just loaded': { act: `form.action = END; form.method = 'post'; form.submit()`, soon: true },
  'a form, in parts': { act: `form.action = END; form.method = 'post'; form.enctype = 'multipart/form-data'; form.submit()` },
  "a form's own policy": { act: `form.action = END; form.method = 'post'; form.setAttribute('referrerpolicy', 'no-referrer'); form.submit()` },
  'a form to _top': { act: `form.action = END; form.method = 'post'; form.target = '_top'; form.submit()` },
  // By a meta.
  'a refresh': { html: `<meta http-equiv=refresh content="0; url=/end?c=CASE">` },
  'a refresh, later': { html: `<meta http-equiv=refresh content="0.3; url=${other}/end?c=CASE">` },
  // Back and forward.
  back: { act: `if (!sessionStorage.back) { sessionStorage.back = 1; location.href = '/end?c=' + c + '&then=back'; } else say('back, length ' + history.length)` },
  forward: { act: `if (!sessionStorage.forward) { sessionStorage.forward = 1; location.href = '/end?c=' + c + '&then=back'; } else history.forward()` },
  // (Its form is not sent again: there is nothing to show there.)
  'back to a form posted': { act: `form.action = '/end?then=away&c=' + c; form.method = 'post'; form.submit()` },
  'a form posted, then reloaded': { act: `form.action = '/end?then=again&c=' + c; form.method = 'post'; form.submit()` },
  'back, by the page around': { act: `if (!sessionStorage.around) { sessionStorage.around = 1; location.href = END; } else say('back, length ' + history.length)`, around: `setTimeout(() => history.back(), 700);` },
  // By the page around.
  src: { around: then(`f.src = END`) },
  'the same src': { around: then(`f.src = f.src`) },
  'src as it is read': { around: `f.src = END` },
  srcdoc: { around: then(`f.srcdoc = '<script>parent.postMessage("srcdoc, " + location.href, "*")</' + 'script>'`) },
  'its location': { around: then(`f.contentWindow.location = END`) },
  'its location.href': { around: then(`f.contentWindow.location.href = END`) },
  'its location.replace': { around: then(`f.contentWindow.location.replace(END)`) },
  'its location.reload': { around: then(`f.contentWindow.location.reload()`) },
  'the location of another site\'s': { at: other, around: then(`f.contentWindow.location = END`) },
  'the location.replace of another site\'s': { at: other, around: then(`f.contentWindow.location.replace(END)`) },
  'the location of an empty one': { src: null, around: `f.contentWindow.location = END` },
  'the same window': { at: other, around: `const held = f.contentWindow; ` + then(`f.contentWindow.location = END; f.addEventListener('load', () => say('the same window ' + (held === f.contentWindow)))`) },
  'the same window, ours': { around: `const held = f.contentWindow; ` + then(`f.contentWindow.location = END; f.addEventListener('load', () => say('the same window ' + (held === f.contentWindow)))`) },
  'a link into it': { around: then(`out.href = END; out.click()`) },
  'a form into it': { around: then(`form.action = '${other}' + END; form.method = 'post'; form.submit()`) },
  'a page put in it goes on': { src: null, attributes: `srcdoc="<script>setTimeout(() => { location.href = '${own}/end?c=CASE'; }, 100)</script>"` },
  // Another window of the page's, from another site's page.
  'the page around, from ours': { act: `top.location.href = END` },
  'the page around, from another site': { at: other, act: `say(safe(() => { top.location.href = '${other}' + END; return 'set'; }))` },
  'the page around, from another site to its own': { at: other, act: `say(safe(() => { top.location.href = '${own}' + END; return 'set'; }))` },
  'the page around, from another site, clicked': { at: other, act: COVER(`top.location.href = '${other}' + END`) + `say('ready')`, click: true },
  'a frame beside, from another site': { at: other, act: `say(safe(() => { parent.frames.g.location = END; return 'set'; }))`, more: `<iframe name=g src="${own}/plain?c=CASE"></iframe>` },
  // In a sandbox.
  'sandboxed: itself': { attributes: 'sandbox="allow-scripts"', act: `location.href = END` },
  'sandboxed: a form': { attributes: 'sandbox="allow-scripts"', act: `form.action = END; form.submit(); say('went on')` },
  'sandboxed: a form, allowed': { attributes: 'sandbox="allow-scripts allow-forms"', act: `form.action = END; form.method = 'post'; form.submit()` },
  'sandboxed: the page around': { attributes: 'sandbox="allow-scripts allow-same-origin"', act: `say(safe(() => { top.location.href = END; return 'set'; }))` },
  'sandboxed: the page around, allowed': { attributes: 'sandbox="allow-scripts allow-same-origin allow-top-navigation"', act: `top.location.href = END` },
  'sandboxed: the page around, allowed, no origin': { attributes: 'sandbox="allow-scripts allow-top-navigation"', act: `say(safe(() => { top.location.href = '${own}' + END; return 'set'; }))` },
  'sandboxed: the page around, by the user': { attributes: 'sandbox="allow-scripts allow-same-origin allow-top-navigation-by-user-activation"', act: `say(safe(() => { top.location.href = END; return 'set'; }))` },
  'sandboxed: the page around, by the user, clicked': { attributes: 'sandbox="allow-scripts allow-same-origin allow-top-navigation-by-user-activation"', act: COVER(`top.location.href = END`) + `say('ready')`, click: true },
  'sandboxed: a link to _top': { attributes: 'sandbox="allow-scripts allow-same-origin"', act: `a.href = END; a.target = '_top'; a.click(); say('went on')` },
  'sandboxed: no script, a refresh': { attributes: 'sandbox=""', html: `<meta http-equiv=refresh content="0; url=/end?c=CASE">` },
  // Addresses that are none of the web's.
  'javascript: of its own': { act: `location.href = "javascript:say('ran in ' + who)"` },
  'javascript: from around': { around: then(`f.src = "javascript:parent.postMessage('ran in ' + who, '*')"`) },
  'javascript: that writes': { around: then(`f.src = "javascript:'<p>written</p>'"; setTimeout(() => say('text ' + safe(() => f.contentDocument.body.textContent.trim())), 300)`) },
  'javascript: in another site\'s': { at: other, around: then(`say(safe(() => { f.contentWindow.location = "javascript:parent.postMessage('ran', '*')"; return 'set'; }))`) },
  'javascript: that writes, by its own link': { act: WRITES },
  'javascript: that writes, by its own link, of another site': { at: other, act: WRITES },
  'sandboxed: no script, a javascript: link': { attributes: 'sandbox="allow-same-origin"', html: `<style>a { position: fixed; inset: 0; background: #ddd }</style><a href="javascript:'<p>written</p>'">kept</a>`, around: then(`say('ready'); setTimeout(() => say('text ' + f.contentDocument.body.textContent.trim()), 600)`), click: true },
  'data: in it': { act: `location.href = 'data:text/html,<script>parent.postMessage("data, " + origin, "*")</' + 'script>'` },
  'data: around it': { act: `top.location.href = 'data:text/html,<p>data'; setTimeout(() => say('still there'), 300)` },
  // Addresses over 2 MB.
  'data: in it, over 2 MB': { act: `location.href = 'data:text/html,<p>' + 'a'.repeat(3e6)` },
  'an address over 2 MB': { act: `location.href = END + '&' + 'a'.repeat(3e6)` },
  'written over 2 MB': { act: `history.pushState(1, '', '#' + 'a'.repeat(3e6)); const long = location.hash.length; say('wrote ' + long + ', length ' + history.length); onpopstate = () => say('back, ' + location.hash.length + ', length ' + history.length); history.back()` },
  'about:blank': { act: `location.href = 'about:blank'` },
  'a scheme of nobody': { act: `location.href = 'nowhere://at/all'; setTimeout(() => say('still there'), 300)` },
  // What may not be shown, or is nothing to show.
  'refused by its answer': { act: `location.href = '/denied?c=' + c` },
  'refused by its policy': { act: `location.href = '${other}/ancestors?c=' + c` },
  'sent to one that refuses': { act: `location.href = '/round?c=' + c + '&to=' + encodeURIComponent('/denied?c=' + c)` },
  'nothing to show': { act: `location.href = '/nothing?c=' + c; setTimeout(() => say('still there'), 300)` },
  'cut': { act: `location.href = '/cut?c=' + c` },
  'nobody there': { act: `location.href = 'http://127.0.0.1:1/'` },
  // An iframe in it.
  'the one in it, to _parent': { act: `document.body.innerHTML = '<iframe srcdoc="<a href=/end?c=' + encodeURIComponent(c) + ' target=_parent>x</a><script>document.links[0].click()</' + 'script>"></iframe>'` },
});

/**
 * The site, served by this machine. `run`: each case's page opened by `open(address)`, `together` of them at a time, and once
 * it says it is ready the click made by `click(x, y, what `open` gave)`; `wait` ms each; what each did.
 */
async function site(only) {
  const asked = [], told = [];
  const ready = new Map(), seen = new Map();
  const port = await onLoopbacks((req, res) => {
    const url = new URL(req.url, `http://${req.headers.host}`);
    const c = url.searchParams.get('c'), h = req.headers;
    const spec = CASES(own, other)[c];
    const html = (body, headers = {}) => res.writeHead(200, { 'content-type': 'text/html', 'cache-control': 'no-store', 'set-cookie': ['lax=1; SameSite=Lax', 'strict=1; SameSite=Strict'], ...headers }).end(body);
    let body = '';
    req.on('data', (d) => (body += d)).on('end', () => {
      if (url.pathname === '/note') {
        told.push([c, `${url.searchParams.get('who')}: ${body}`]);
        if (body === 'ready') ready.get(c)?.();
        return res.writeHead(204).end();
      }
      if (!spec || url.pathname === '/favicon.ico') return res.writeHead(404).end();
      if (url.pathname !== '/top') {
        const parts = /boundary=(.*)/.exec(h['content-type'] || '');
        const what = parts ? body.replaceAll(parts[1], 'PART').replace(/\r\n/g, '|') : body;
        const said = [c, [req.method, (h.host === new URL(own).host ? 'own' : 'other') + url.pathname + (url.searchParams.has('field') ? `?field=${url.searchParams.get('field')}` : ''), `from ${h['sec-fetch-site']}`, `as ${h['sec-fetch-dest']}`, h['sec-fetch-user'] ? 'by the user' : '', `referrer ${h.referer || ''}`, h.origin ? `origin ${h.origin}` : '', `cookies ${(h.cookie || '').split('; ').map((k) => k.split('=')[0]).sort().join('+')}`, what && `body ${what}`].filter(Boolean).join(', ')];
        // (One cut is asked for again, twice or more.)
        if (url.pathname !== '/cut' || !asked.some(([, what]) => what === said[1])) asked.push(said);
      }
      const { pathname } = url;
      if (pathname === '/top') return html(top(c, spec.src === undefined ? `${spec.at || own}/first?c=${encodeURIComponent(c)}` : spec.src, (spec.attributes || '').replaceAll('CASE', encodeURIComponent(c)), spec.around || '', (spec.more || '').replaceAll('CASE', encodeURIComponent(c))));
      if (pathname === '/first') {
        const times = (seen.get(c) || 0) + 1;
        seen.set(c, times);
        if (spec.html) return html(`<!doctype html>${spec.html.replaceAll('CASE', encodeURIComponent(c))}first`);
        return html(times > 1 && /reload|same src/.test(c) ? end(c) : first(c, spec.act || '', spec.now, spec.soon ? 0 : 60));
      }
      if (pathname === '/end') return html(end(c, url.searchParams.get('then') === 'away' ? `addEventListener('load', () => setTimeout(() => { location.href = '/end?then=back&c=' + c; }, 60));`
        : url.searchParams.get('then') === 'again' ? `if (!sessionStorage.again) { sessionStorage.again = 1; addEventListener('load', () => setTimeout(() => { location.reload(); setTimeout(() => say('still there'), 300); }, 60)); }`
        : url.searchParams.get('then') === 'back' ? `if (!sessionStorage.gone) { sessionStorage.gone = 1; addEventListener('load', () => setTimeout(() => history.back(), 60)); }` : ''));
      if (pathname === '/plain') return html('plain');
      if (pathname === '/slow') return setTimeout(() => html(end(c)), 300);
      if (pathname === '/round') return res.writeHead(302, { location: url.searchParams.get('to') }).end();
      if (pathname === '/denied') return html(end(c), { 'x-frame-options': 'DENY' });
      if (pathname === '/ancestors') return html(end(c), { 'content-security-policy': "frame-ancestors 'self'" });
      if (pathname === '/nothing') return res.writeHead(204).end();
      if (pathname === '/cut') return req.socket.destroy();
      res.writeHead(404).end();
    });
  });
  const own = `http://127.0.0.1:${port}`, other = `http://localhost:${port}`;
  const plain = (text) => text.replaceAll(own, 'OWN').replaceAll(other, 'OTHER');
  return {
    async run(open, click, wait = 1500, together = 1, close = () => {}) {
      const names = Object.keys(CASES(own, other)).filter((name) => !only || only.includes(name));
      const report = Object.fromEntries(names.map((name) => [name, null]));
      const one = async (name) => {
        const clicked = new Promise((done) => ready.set(name, done));
        const page = await open(`${own}/top?c=${encodeURIComponent(name)}`);
        if (CASES(own, other)[name].click) clicked.then(() => setTimeout(() => click(150, 100, page), 150));
        const of = (list) => list.filter(([c]) => c === name).map(([, what]) => plain(what));
        // (Until nothing more is heard of it for `wait` ms: over a time of its own, a busy machine's last words were cut off.)
        let heard = 0, since = Date.now();
        for (const end = since + 5 * wait; (heard === 0 || Date.now() - since < wait) && Date.now() < end; await new Promise((done) => setTimeout(done, 50))) {
          const now = of(asked).length + of(told).length;
          if (now !== heard) [heard, since] = [now, Date.now()];
        }
        report[name] = { asked: of(asked), said: of(told) };
        close(page);
      };
      await Promise.all(Array.from({ length: together }, async () => {
        while (names.length) await one(names.shift());
      }));
      return report;
    },
  };
}
module.exports = { site };
