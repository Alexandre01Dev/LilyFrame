// Who hears the `load` and the `error` of what an element asked for, by where the listener is and how it was added. Each
// case is run in a page of its own (a listener of one is not to be known in another); Chromium gives what the test expects.
// (An image that loads and one that does not are not asked for together: which one comes first is not fixed there.)
({
  parts() {
    const log = [], wait = (ms = 60) => new Promise((r) => setTimeout(r, ms));
    const good = 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEElEQVR4nGP4z8AARAwQCgAf7gP9i18U1AAAAABJRU5ErkJggg==';
    const bad = 'data:image/png;base64,AAAA';
    const image = (src, id, into = document.body) => { const i = document.createElement('img'); i.id = id; into.append(i); i.src = src; return i; };
    const hears = (name) => (e) => log.push(`${name}:${e.type}@${e.target.id || e.target.nodeName}/${e.eventPhase}`);
    const shadowed = () => { const h = document.createElement('div'); h.id = 'host'; document.body.append(h); return [h, h.attachShadow({ mode: 'open' })]; };
    const framed = async () => { const f = document.createElement('iframe'); f.srcdoc = '<p>x'; document.body.append(f); await wait(); return f.contentWindow; };
    return { log, wait, good, bad, image, hears, shadowed, framed };
  },
  cases: {
    async handler_properties({ log, wait, good, bad, image, hears }) {
      image(good, 'a').onload = hears('own'); image(bad, 'b').onerror = hears('own');
      image(good, 'c').onerror = hears('wrong'); image(bad, 'd').onload = hears('wrong');
      const e = image(good, 'e'); e.onload = hears('gone'); e.onload = null;
      const f = image(good, 'f'); f.onload = hears('first'); f.onload = hears('second');
      await wait();
    },
    async handler_attributes({ log, wait, good, bad, image }) {
      globalThis.tell = (what, e) => log.push(what + ':' + e.type);
      const d = document.createElement('div'); document.body.append(d);
      d.innerHTML = `<img src="${good}" onload="tell('markup', event)"><p onload="tell('parent', event)"><img src="${good}"></p>`; await wait();
      d.innerHTML = `<img src="${bad}" onerror="tell('markup', event)">`; await wait();
      const i = image(good, 'late'); i.setAttribute('onload', "tell('set', event)");
      const r = image(good, 'removed'); r.setAttribute('onload', "tell('removed', event)"); r.removeAttribute('onload');
      const t = document.createElement('template'); t.innerHTML = `<img src="${good}" onload="tell('cloned', event)">`; document.body.append(t.content.cloneNode(true));
      await wait();
    },
    async body_forwarded({ log, wait, good, bad, image, hears }) {
      await wait();
      document.body.onload = hears('body property'); document.body.onerror = () => log.push('body error');
      image(good, 'a'); image(bad, 'b'); await wait(); log.push('attributes');
      document.body.setAttribute('onload', 'void 0'); document.body.setAttribute('onerror', 'void 0');
      addEventListener('load', hears('window')); addEventListener('error', hears('window')); document.addEventListener('load', hears('document'));
      image(good, 'c').parentNode.addEventListener('load', hears('parent')); image(bad, 'd'); await wait();
    },
    async captured_by_window({ log, wait, good, bad, image, hears }) {
      addEventListener('load', hears('window'), true); addEventListener('error', hears('window'), { capture: true });
      image(good, 'a'); image(bad, 'b').onerror = hears('own'); await wait();
    },
    async captured_by_document({ log, wait, good, bad, image, hears }) {
      document.addEventListener('load', hears('document'), true); image(good, 'a').onload = hears('own'); image(bad, 'b'); await wait();
    },
    async captured_by_an_ancestor({ log, wait, good, image, hears }) {
      const d = document.createElement('div'), other = document.createElement('div'); document.body.append(d, other); d.addEventListener('load', hears('ancestor'), true);
      image(good, 'in', d); image(good, 'out', other); await wait();
    },
    async captured_by_a_shadow_root({ log, wait, good, image, hears, shadowed }) {
      const [host, root] = shadowed(); root.addEventListener('load', hears('root'), true); host.addEventListener('load', hears('host'), true); document.addEventListener('load', hears('document'), true);
      image(good, 'inside', root); await wait(); image(good, 'outside'); await wait();
    },
    async captured_by_a_slot({ log, wait, good, image, hears, shadowed }) {
      const [host, root] = shadowed(); root.innerHTML = '<section><slot></slot></section>';
      root.querySelector('section').addEventListener('load', hears('section'), true); root.querySelector('slot').addEventListener('load', hears('slot bubbling'));
      image(good, 'slotted', host); await wait();
    },
    async added_while_it_loads({ log, wait, good, bad, image, hears }) {
      const a = image(good, 'a'); a.addEventListener('load', hears('own')); await wait();
      image(good, 'b'); Promise.resolve().then(() => document.addEventListener('load', hears('document'), true)); await wait();
      image(bad, 'c'); addEventListener('error', hears('window'), true); await wait();
    },
    async removed_before({ log, wait, good, image, hears }) {
      const f = hears('document'); document.addEventListener('load', f, true); image(good, 'a'); document.removeEventListener('load', f, true); await wait();
      const stop = new AbortController(); document.addEventListener('load', hears('aborted'), { capture: true, signal: stop.signal }); image(good, 'b'); stop.abort(); await wait();
      document.addEventListener('load', hears('once'), { capture: true, once: true }); image(good, 'c'); await wait(); image(good, 'd'); await wait(); log.push('end');
    },
    async added_through_a_frame({ log, wait, good, bad, image, hears, framed }) {
      const child = await framed(), add = child.EventTarget.prototype.addEventListener;
      add.call(image(good, 'a'), 'load', hears('own')); await wait();
      add.call(document, 'load', hears('document'), true); image(good, 'b'); await wait();
      child.eval("parent.addEventListener('error', () => parent.heard = 'by the frame', true)"); image(bad, 'c'); await wait(); log.push(globalThis.heard);
    },
    async in_a_frames_document({ log, wait, good, image, hears, framed }) {
      const child = await framed(), body = child.document.body;
      child.document.addEventListener('load', hears('its document'), true); document.addEventListener('load', hears('page'), true);
      const i = child.document.createElement('img'); i.id = 'its'; body.append(i); i.src = good; await wait();
      const j = child.document.createElement('img'); j.id = 'moved'; j.onload = hears('own'); j.src = good; await wait(); document.body.append(j); await wait();
    },
    async a_frames_load({ log, wait, hears }) {
      const f = document.createElement('iframe'); f.id = 'f'; f.srcdoc = 'x'; f.onload = hears('own'); document.body.append(f); await wait();
      const g = document.createElement('iframe'); g.id = 'g'; g.srcdoc = 'x'; document.body.append(g); document.addEventListener('load', hears('document'), true); await wait();
      const h = document.createElement('div'); h.innerHTML = '<iframe id="h" srcdoc="x" onload="log2 = \'attribute\'"></iframe>'; document.body.append(h); await wait(); log.push(globalThis.log2);
    },
    async a_scripts_load({ log, wait, hears }) {
      const script = (src, id) => { const s = document.createElement('script'); s.id = id; s.src = src; document.body.append(s); return s; };
      script('lib.js', 'a').onload = hears('own'); await wait(); script('no.js', 'b').onerror = hears('own'); await wait(); script('lib.js', 'quiet'); await wait();
      const c = script('lib.js', 'c'); document.addEventListener('load', hears('document'), true); await wait(); addEventListener('error', hears('window'), true); script('no.js', 'd'); await wait();
    },
    async a_sheets_load({ log, wait, hears }) {
      const link = (href, id) => { const l = document.createElement('link'); l.id = id; l.rel = 'stylesheet'; l.href = href; document.head.append(l); return l; };
      link('a.css', 'a').onload = hears('own'); await wait(); link('a.css', 'quiet'); await wait();
      link('a.css', 'b'); document.addEventListener('load', hears('document'), true); await wait();
    },
    async observed({ log, wait, good, image, hears }) {
      if (!EventTarget.prototype.when) return log.push('no when()');
      image(good, 'a').when('load').subscribe(hears('own')); await wait(); document.when('load', { capture: true }).subscribe(hears('document')); image(good, 'b'); await wait();
    },
    async stopped_on_the_way({ log, wait, good, image, hears }) {
      image(good, 'a').onload = hears('own'); document.addEventListener('load', (e) => { log.push('stopped'); e.stopPropagation(); }, true); await wait();
    },
    async the_event({ log, wait, good, image }) {
      const i = image(good, 'a');
      i.onload = function (e) { log.push(e.constructor.name, e.isTrusted, e.bubbles, e.cancelable, e.composed, this === i, e.currentTarget === i, window.event === e, e.composedPath().map((n) => n.nodeName || 'window').join('>')); }; await wait();
    },
    async their_order({ log, wait, good, image, hears }) {
      const said = (n) => () => log.push(n);
      image(good, 'a').onload = said('a'); image(good, 'quiet'); image(good, 'b').onload = said('b'); setTimeout(said('timer'), 30); image(good, 'quiet2');
      image(good, 'c').addEventListener('load', () => { log.push('c'); Promise.resolve().then(said('microtask of c')); }); image(good, 'd').onload = said('d'); await wait(100);
      const late = image(good, 'e'); late.onload = () => { log.push('e'); document.addEventListener('load', hears('document'), true); }; image(good, 'f'); await wait();
    },
  },
})
