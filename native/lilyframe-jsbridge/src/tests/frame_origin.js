// What an iframe's about:blank and about:srcdoc pages take from the page that made them: their origin, whatever their
// `<base>` names (whose images a canvas gives back, what a blob: address says), and their base URL, as it was when they
// were made. Each case is run in a page of its own, served at an address of the web; Chromium gives what the test expects.
// `other`: another site, whose images CORS lets nobody read. Addresses are written `site`, `other`, and from the page's folder.
({
  parts() {
    const log = [], wait = (ms = 60) => new Promise((r) => setTimeout(r, ms)), own = location.href, folder = own.replace(/[^/]*$/, ''), site = new URL(own).origin;
    const short = (url) => { url = String(url); return url.startsWith(own) ? 'page' + url.slice(own.length) : url.startsWith(folder) ? './' + url.slice(folder.length) : url.replaceAll(other, 'other').replaceAll(site, 'site'); };
    const base = (href, into) => { const b = document.createElement('base'); b.setAttribute('href', href); if (into) into.append(b); return b; };
    const say = (what, doc = document) => { const a = doc.createElement('a'); a.setAttribute('href', 'x'); log.push(`${what}: ${short(doc.baseURI)} ${short(a.href ?? '-')}`); };
    const made = async (srcdoc, doc = document) => { const f = doc.createElement('iframe'); if (srcdoc !== null) f.srcdoc = srcdoc; doc.body.append(f); await wait(); return f.contentDocument; };
    const image = (doc, src) => new Promise((r) => { const i = new doc.defaultView.Image(); i.onload = i.onerror = () => r(i); i.src = src; });
    // What a canvas of `doc` gives back once `i` is drawn into it.
    const back = (doc, i) => {
      const c = doc.createElement('canvas'), x = c.getContext('2d'), out = []; x.fillRect(0, 0, 1, 1); x.drawImage(i, 0, 0);
      for (const f of [() => c.toDataURL(), () => c.toBlob(() => {}), () => x.getImageData(0, 0, 1, 1)]) try { f(); out.push('read'); } catch (e) { out.push(e.name); }
      return [...new Set(out)].join();
    };
    // The images of the other site, by its whole address and by the page's base, the page's own site's, and its own bytes'.
    const images = async (what, doc) => {
      const w = doc.defaultView, png = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==';
      const blob = w.URL.createObjectURL(new w.Blob([Uint8Array.from(atob(png), (c) => c.charCodeAt(0))], { type: 'image/png' }));
      for (const [name, src] of [['other', other + '/a.png'], ['a.png', 'a.png'], ['site', site + '/b.png'], ['data', 'data:image/png;base64,' + png], ['blob', blob]]) {
        const i = await image(doc, src);
        log.push(`${what}, ${name}${name === 'a.png' ? ' ' + short(i.src) : ''}: ${back(doc, i)}${doc === document ? '' : ' ' + back(document, i)}`);
      }
    };
    return { log, wait, short, site, base, say, made, image, back, images };
  },
  cases: {
    async a_srcdocs_base({ made, images }) { await images('another site', await made(`<base href="${other}/"><p>x`)); },
    async a_srcdoc_without({ made, images }) { await images('no base', await made('<p>x')); },
    async a_blank_pages_base({ made, images }) { const d = await made(null); d.head.innerHTML = `<base href="${other}/">`; await images('another site', d); },
    async the_pages_own_base({ base, images }) { base(other + '/', document.head); await images('another site', document); },
    async the_makers_base({ base, made, images }) { base(other + '/', document.head); await images('srcdoc', await made('<p>x')); await images('blank', await made(null)); },
    async a_srcdoc_in_a_srcdoc({ made, images }) { const d = await made(`<base href="${other}/"><p>x`); await images('within', await made('<p>x', d)); },
    async a_base_that_goes({ made, image, back, log }) {
      const d = await made(`<base href="${other}/"><p>x`), i = await image(d, 'a.png'); d.querySelector('base').remove(); log.push('removed', back(d, i), back(document, i)); d.head.innerHTML = `<base href="${location.origin}/">`; log.push('put back', back(d, i));
    },
    async a_script_in_it({ short, log, wait }) {
      const f = document.createElement('iframe'); document.body.append(document.createElement('p'));
      onmessage = (e) => log.push(short(e.data), 'from ' + short(e.origin));
      f.srcdoc = `<base href="${other}/"><script>const c = document.createElement('canvas'), x = c.getContext('2d'), i = new Image(); i.onload = i.onerror = () => { x.drawImage(i, 0, 0); let said; try { c.toDataURL(); said = 'read'; } catch (e) { said = e.name; } parent.postMessage(document.baseURI + ' ' + i.src + ' ' + said, '*'); }; i.src = 'a.png';<\/script>`;
      document.body.append(f); await wait(200);
    },
    async its_blobs({ made, log, short }) {
      for (const [name, d] of [['srcdoc', await made(`<base href="${other}/">`)], ['blank', await made(null)]]) {
        const w = d.defaultView, u = w.URL.createObjectURL(new w.Blob(['x'])); log.push(`${name}: ${short(u).replace(/[0-9a-f-]{36}/, 'id')} ${short(new URL(u).origin)} ${short(w.location.origin)}`);
      }
    },
    async its_channels({ made, log, short, wait }) {
      const w = (await made(`<base href="${other}/">`)).defaultView, a = new w.BroadcastChannel('c'), b = new w.BroadcastChannel('c'); b.onmessage = (e) => log.push('channel from ' + short(e.origin)); a.postMessage(1); await wait(); a.close(); b.close();
    },
    async its_messages({ made, log, short, wait, site }) {
      const w = (await made(`<base href="${other}/">`)).defaultView; w.onmessage = (e) => log.push(`${e.data} from ${short(e.origin)}`);
      w.postMessage('to site', site); w.postMessage('to other', other); w.postMessage('to any', '*'); await wait(); log.push('done');
    },
    async a_frames_document({ base, say, made }) {
      const s = await made('<base href="framed/"><p>x'), b = await made(null);
      say('srcdoc', s); say('about:blank', b); base('blank/', b.head); say('about:blank with one', b); base('page/', document.head); say('the page has one: srcdoc', s); say('about:blank', b);
      s.querySelector('base').remove(); say('srcdoc without', s); document.head.append(b.querySelector('base')); say('brought to the page'); say('about:blank', b);
    },
    async as_it_was_when_made({ base, say, made, image, log, short }) {
      const one = base('one/', document.head), s = await made('<p>x'), b = await made(null); say('srcdoc', s); say('blank', b); one.href = 'two/'; say('the page'); say('srcdoc', s); say('blank', b);
      one.remove(); say('srcdoc', s); say('blank', b); log.push(short((await image(s, 'a.png')).src)); say('made after', await made('<p>x')); const n = await made('<p>x', s); say('made by it', n);
      base('three/', s.head); say('it has one', s); say('made by it before', n); say('and after', await made(null, s));
    },
    async frames_cloned({ base, say, made }) {
      base('page/', document.head); const s = await made('<p>x'), b = await made(null); say('srcdoc', s); say('blank', b); say('srcdoc cloned', s.cloneNode(true)); say('blank cloned', b.cloneNode(true));
      document.head.replaceChildren(); say('the page none', b); document.querySelectorAll('iframe')[1].remove(); say('its frame gone', b);
    },
    async documents_it_makes({ base, say, made }) {
      base('page/', document.head); for (const [name, d] of [['srcdoc', await made('<base href="framed/"><p>x')], ['blank', await made(null)]]) {
        say(name + ', createHTMLDocument', d.implementation.createHTMLDocument('')); say(name + ', DOMParser', new d.defaultView.DOMParser().parseFromString('<p>x', 'text/html')); say(name + ', new Document', new d.defaultView.Document());
      }
    },
  },
})
