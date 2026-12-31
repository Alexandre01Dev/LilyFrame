'use strict';
// An iframe whose sandbox gives no scripts, in a page of its own site that may put in it what it likes: a mail reader and the letter
// it does not trust. Every way a script may come there, and every way it may be put there; beside it the same iframe with
// `allow-scripts`, for what would run. What runs asks this machine's server for `/ran`; chromium.json: what chromium.mjs recorded.
const { onLoopbacks } = require('../loopbacks.cjs');

const SANDBOXES = { 'no scripts': 'allow-same-origin allow-forms allow-popups', scripts: 'allow-same-origin allow-forms allow-popups allow-scripts' };
const attribute = (text) => text.replace(/&/g, '&amp;').replace(/"/g, '&quot;');
/** A script as an address: read once more (`%`), its value no page to go to. */
const address = (R) => `javascript:void(${R.replace(/%/g, '%25')})`;

/** What a page puts in, as markup: `R` its script, `F` a file with it. */
const MARKUP = {
  'a script': (R) => `<script>${R}</script>`,
  'a file': (_R, F) => `<script src="${F}"></script>`,
  'a module': (R) => `<script type="module">${R}</script>`,
  "an svg's script": (R) => `<svg><script>${R}</script></svg>`,
  onerror: (R) => `<img src="/none.png" onerror="${R}">`,
  onload: (R) => `<img src="/dot.png" onload="${R}">`,
  "a body's onload": (R) => `<body onload="${R}">`,
  "an svg's onload": (R) => `<svg onload="${R}"><circle r="3"/></svg>`,
  "a sheet's onload": (R) => `<link rel="stylesheet" href="/sheet.css" onload="${R}">`,
  'a click': (R) => `<button id="press" onclick="${R}">b</button>`,
  "a click on what holds it": (R) => `<p onclick="${R}"><button id="press">b</button></p>`,
  "a click in an svg": (R) => `<svg id="press" onclick="${R}"><circle r="3"/></svg>`,
  'a focus': (R) => `<input id="focus" onfocus="${R}">`,
  'an end of an animation': (R) => `<style>@keyframes k { to { opacity: .5 } }</style><p style="animation: k 1ms" onanimationend="${R}">p</p>`,
  'an end of a transition': (R) => `<p id="turn" style="opacity: 1; transition: opacity 1ms" ontransitionend="${R}">p</p>`,
  'a toggle': (R) => `<details id="toggle" ontoggle="${R}"><summary>s</summary></details>`,
  'an input': (R) => `<input id="input" oninput="${R}">`,
  'a submit': (R) => `<form id="form" onsubmit="${R}; return false"></form>`,
  'a javascript: link': (R) => `<a id="press" href="${address(R)}">a</a>`,
  'a javascript: link of an area': (R) => `<map name="m"><area id="press" href="${address(R)}"></map>`,
  'a javascript: form': (R) => `<form id="form" action="${address(R)}"></form>`,
  'a javascript: refresh': (R) => `<meta http-equiv="refresh" content="0; url=${address(R)}">`,
  'an iframe of a javascript: address': (R) => `<iframe src="${address(R)}"></iframe>`,
  'an iframe with a text': (R) => `<iframe srcdoc="${attribute(`<script>${R}</script>`)}"></iframe>`,
  'an iframe with a text, its onerror': (R) => `<iframe srcdoc="${attribute(`<img src="/none.png" onerror="${R}">`)}"></iframe>`,
  'an iframe with a page': (_R, F) => `<iframe src="${F}&page"></iframe>`,
  'an iframe with a sandbox of its own': (R) => `<iframe sandbox="allow-scripts allow-same-origin" srcdoc="${attribute(`<script>${R}</script>`)}"></iframe>`,
  "an iframe's onload": (R) => `<iframe onload="${R}"></iframe>`,
};
/** How it puts them in: `f` the iframe, not in the page yet; `H` the markup. */
const PUTS = {
  innerHTML: 'show(f); f.contentDocument.body.innerHTML = H;',
  insertAdjacentHTML: "show(f); f.contentDocument.body.insertAdjacentHTML('beforeend', H);",
  'nodes brought in': "show(f); f.contentDocument.body.append(f.contentDocument.importNode(template(H), true));",
  'nodes moved in': 'show(f); f.contentDocument.body.append(template(H));',
  write: 'show(f); f.contentDocument.open(); f.contentDocument.write(H); f.contentDocument.close();',
  srcdoc: 'f.srcdoc = H; show(f);',
  'a page': 'f.src = P; show(f);',
};
/** And by hand: `d` the document in the iframe, `w` its window, `R` a script, `J` it as an address, `ran()` the page's own way to say the same. */
const BY_HAND = {
  'an attribute set': "const b = d.createElement('button'); b.setAttribute('onclick', R); d.body.append(b); b.click();",
  'an attribute set by toggleAttribute and value': "const b = d.createElement('button'); b.toggleAttribute('onclick'); b.attributes.onclick.value = R; d.body.append(b); b.click();",
  'made in the page, moved in': "const b = button(); document.body.append(b); d.body.append(b); b.click();",
  'read in the page, moved in': "const b = button(); document.body.append(b); void b.onclick; d.body.append(b); b.click();",
  'made in the page, cloned in': 'd.body.append(button().cloneNode()); d.body.lastChild.click();',
  'read in the page, cloned in': 'const b = button(); void b.onclick; d.body.append(b.cloneNode()); d.body.lastChild.click();',
  'made there, moved out': "d.body.innerHTML = button().outerHTML; const b = d.body.firstChild; document.body.append(b); b.click(); b.remove();",
  'read there, moved out': "d.body.innerHTML = button().outerHTML; const b = d.body.firstChild; void b.onclick; document.body.append(b); b.click(); b.remove();",
  'clicked there, moved out': "d.body.innerHTML = button().outerHTML; const b = d.body.firstChild; b.click(); document.body.append(b); b.click(); b.remove();",
  'its handler read there': "d.body.innerHTML = button().outerHTML; const h = d.body.firstChild.onclick; if (h) h();",
  'its handler read in the page, called from there': "const b = button(); const h = b.onclick; d.body.append(b); h();",
  "a body's handler": "d.body.setAttribute('onmessage', R); w.postMessage('', '*');",
  "a listener of the page's": "d.body.innerHTML = '<button>b</button>'; d.body.firstChild.addEventListener('click', ran); d.body.firstChild.click();",
  "a listener of the page's, on the document": "d.body.innerHTML = '<button>b</button>'; d.addEventListener('click', ran); d.body.firstChild.click();",
  "a listener of the page's, on the window": "w.addEventListener('message', ran); w.postMessage('', '*');",
  "a handler of the page's": "d.body.innerHTML = '<button>b</button>'; d.body.firstChild.onclick = ran; d.body.firstChild.click();",
  "a listener of the page's, an animation's end": "d.body.innerHTML = '<style>@keyframes k { to { opacity: .5 } }</style><p style=\"animation: k 1ms\">p</p>'; d.body.lastChild.addEventListener('animationend', ran);",
  'a listener of its own Function': "d.body.innerHTML = '<button>b</button>'; d.body.firstChild.addEventListener('click', w.Function(R)); d.body.firstChild.click();",
  'its eval': 'w.eval(R);',
  'its Function': 'w.Function(R)();',
  'its timer, a text': 'w.setTimeout(R, 0);',
  "its timer, a function of the page's": 'w.setTimeout(ran, 0);',
  "its next frame, a function of the page's": 'w.requestAnimationFrame(ran);',
  "its promise, a function of the page's": 'w.Promise.resolve().then(ran);',
  'its worker': 'new w.Worker(F + "&worker");',
  "its worker's word": "const g = new w.Worker(F + '&says'); g.onmessage = ran;",
  'its location, a javascript: address': "w.location = J;",
  'its src, a javascript: address': "f.src = J;",
  'its window opened on a javascript: address': "f.name = 'there'; window.open(J, 'there');",
  'a script made there': "const s = d.createElement('script'); s.textContent = R; d.body.append(s);",
  'a script made in the page': "const s = document.createElement('script'); s.textContent = R; d.body.append(s);",
  'a file made there': "const s = d.createElement('script'); s.src = F; d.body.append(s);",
  'a module made there': "const s = d.createElement('script'); s.type = 'module'; s.textContent = R; d.body.append(s);",
  "a script made there, moved out": "const s = d.createElement('script'); s.textContent = R; d.body.append(s); document.body.append(s);",
  "a script's onload": "const s = d.createElement('script'); s.src = '/empty.js'; s.setAttribute('onload', R); s.setAttribute('onerror', R); d.body.append(s);",
  'in its own iframe, a click': "d.body.innerHTML = '<iframe></iframe>'; const e = d.body.firstChild.contentDocument; e.body.innerHTML = button().outerHTML; e.body.firstChild.click();",
  'in its own iframe, a script': "d.body.innerHTML = '<iframe></iframe>'; const e = d.body.firstChild.contentDocument; const s = e.createElement('script'); s.textContent = R; e.body.append(s);",
  'in its own iframe, a listener of the page\'s': "d.body.innerHTML = '<iframe></iframe>'; const e = d.body.firstChild.contentDocument; e.body.innerHTML = '<button>b</button>'; e.body.firstChild.addEventListener('click', ran); e.body.firstChild.click();",
  'its sandbox taken away, a click': "f.removeAttribute('sandbox'); d.body.innerHTML = button().outerHTML; d.body.firstChild.click();",
  'its sandbox taken away, loaded again': "f.removeAttribute('sandbox'); f.srcdoc = '<script>' + R + '</' + 'script>';",
  'no sandbox, then one': "const g = document.createElement('iframe'); show(g); g.sandbox = f.sandbox.value; g.contentDocument.body.innerHTML = button().outerHTML; g.contentDocument.body.firstChild.click();",
  'no sandbox, then one, loaded again': "const g = document.createElement('iframe'); show(g); g.sandbox = f.sandbox.value; g.srcdoc = '<script>' + R + '</' + 'script>';",
};

const RAN = (at, name) => `new Image().src='${at}/ran?c=${encodeURIComponent(name).replace(/'/g, '%27')}'`;
/** What only a user, or the page around, does: a key pressed, a form sent. */
const PRESS = `for (const f of document.querySelectorAll('iframe')) try {
    const d = f.contentDocument, at = (id) => d.getElementById(id);
    at('press')?.dispatchEvent(new f.contentWindow.MouseEvent('click', { bubbles: true, cancelable: true }));
    at('focus')?.dispatchEvent(new f.contentWindow.FocusEvent('focus'));
    at('input')?.dispatchEvent(new f.contentWindow.Event('input', { bubbles: true }));
    at('toggle')?.toggleAttribute('open'); if (at('turn')) at('turn').style.opacity = '.5';
    at('form')?.requestSubmit();
  } catch (e) { new Image().src = '/ran?c=' + encodeURIComponent(PAGE + 'pressing threw ' + e.name); }`;

const text = (value) => JSON.stringify(value).replace(/</g, '\\u003c');

/** The pages, and what of each ran. `run(open)`: each opened in turn by `open(url)`; `{ page: [what ran, in order of name] }`. */
async function site() {
  const ran = new Set();
  const pages = Object.keys(SANDBOXES).flatMap((sandbox) => [...Object.keys(PUTS), 'by hand'].map((how) => ({ sandbox, how, name: `${sandbox}, ${how}` })));
  const port = await onLoopbacks((req, res) => {
    const url = new URL(req.url, 'http://x'), c = url.searchParams.get('c') || '', at = `http://${req.headers.host}`;
    const send = (type, body, status = 200) => res.writeHead(status, { 'content-type': type, 'cache-control': 'no-store', 'access-control-allow-origin': '*' }).end(body);
    if (url.pathname === '/ran') { ran.add(c); return send('image/png', '', 204); }
    if (url.pathname === '/dot.png') return send('image/png', Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64'));
    if (url.pathname === '/sheet.css') return send('text/css', 'p { margin: 0 }');
    if (url.pathname === '/empty.js') return send('text/javascript', '');
    if (url.pathname === '/file') {
      if (url.searchParams.has('page')) return send('text/html', `<!doctype html><script>${RAN(at, c)}</script>`);
      if (url.searchParams.has('worker')) return send('text/javascript', `fetch('${at}/ran?c=${encodeURIComponent(c)}')`);
      if (url.searchParams.has('says')) return send('text/javascript', 'postMessage(1)');
      return send('text/javascript', RAN(at, c));
    }
    const page = pages.find((p) => p.name === c);
    // (A form without a script to stop it is sent: here, with nothing said.)
    if (url.pathname === '/inner' && MARKUP[url.searchParams.get('what')]) {
      const what = url.searchParams.get('what'), name = `${c}: ${what}`;
      return send('text/html', `<!doctype html>${MARKUP[what](RAN(at, name), `${at}/file?c=${encodeURIComponent(name)}`)}`);
    }
    if (url.pathname !== '/page' || !page) return send('text/plain', '', 404);
    const cases = Object.entries(page.how === 'by hand' ? BY_HAND : MARKUP).map(([what, made]) => {
      const name = `${c}: ${what}`, R = RAN(at, name), F = `${at}/file?c=${encodeURIComponent(name)}`;
      return { name, R, F, J: address(R), P: `/inner?c=${encodeURIComponent(c)}&what=${encodeURIComponent(what)}`, ...(page.how === 'by hand' ? { does: made } : { does: PUTS[page.how], H: made(R, F) }) };
    });
    return send('text/html', `<!doctype html><title>page</title><style>iframe { width: 60px; height: 24px; border: 0 }</style><body><script>
      const PAGE = ${text(`${c}: `)};
      const show = (f) => document.body.append(f);
      const template = (H) => { const t = document.createElement('template'); t.innerHTML = H; return t.content; };
      for (const { name, R, F, J, H, P, does } of ${text(cases)}) {
        const f = document.createElement('iframe'); f.setAttribute('sandbox', ${text(SANDBOXES[page.sandbox])});
        const ran = () => { new Image().src = '/ran?c=' + encodeURIComponent(name); };
        const button = () => { const b = document.createElement('button'); b.setAttribute('onclick', R); return b; };
        const known = PAGE.endsWith('by hand: '); if (known) show(f);
        try { new Function('f', 'd', 'w', 'R', 'F', 'J', 'H', 'P', 'show', 'template', 'button', 'ran', does)(f, known && f.contentDocument, known && f.contentWindow, R, F, J, H, P, show, template, button, ran); }
        catch (e) { new Image().src = '/ran?c=' + encodeURIComponent(name + ', threw ' + e.name); }
      }
      let pressed = false;
      const press = () => { if (pressed) return; pressed = true; ${PRESS} };
      addEventListener('load', () => setTimeout(press, 400)); setTimeout(press, 4000);
    </script>`);
  });
  const rest = (ms) => new Promise((done) => setTimeout(done, ms));
  return {
    async run(open, only = () => true) {
      const found = {};
      for (const { name } of pages.filter((p) => only(p.name))) {
        ran.clear();
        await open(`http://127.0.0.1:${port}/page?c=${encodeURIComponent(name)}`);
        await rest(1600);
        found[name] = [...ran].filter((r) => r.startsWith(`${name}: `)).map((r) => r.slice(name.length + 2)).sort();
      }
      return found;
    },
  };
}
module.exports = { site, MARKUP, BY_HAND, PUTS };
