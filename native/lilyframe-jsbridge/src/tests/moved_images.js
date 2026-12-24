// An image taken from a document to another one, by the way it goes and by when its address is given: its requests are its
// document's, whichever window made it. Each case is run in a page of its own; Chromium gives what the test expects.
({
  parts() {
    const log = [], wait = (ms = 60) => new Promise((r) => setTimeout(r, ms));
    const good = 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEElEQVR4nGP4z8AARAwQCgAf7gP9i18U1AAAAABJRU5ErkJggg==';
    const other = 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAMAAAACCAIAAAASFvFNAAAAEElEQVR4nGP4z8AAQQxwFgBB0gX7h/C5SAAAAABJRU5ErkJggg==';
    const heard = (i, name) => { i.addEventListener('load', () => log.push(name + ' loaded')); i.addEventListener('error', () => log.push(name + ' failed')); return i; };
    const say = (what, i) => log.push(`${what}: ${i.complete} ${i.naturalWidth}x${i.naturalHeight} ${!i.complete ? 'on its way' : i.currentSrc === '' ? 'none' : i.currentSrc === good ? 'good' : i.currentSrc === other ? 'other' : i.currentSrc.replace(/.*\//, '')} ${i.ownerDocument === document ? 'page' : 'not the page'}`);
    const framed = async (html = '<p>x') => { const f = document.createElement('iframe'); f.srcdoc = html; document.body.append(f); await wait(); return f; };
    const template = (html) => { const t = document.createElement('template'); t.innerHTML = html; return t; };
    return { log, wait, good, other, heard, say, framed, template };
  },
  cases: {
    async made_in_a_frame_then_given_its_address({ wait, good, other, heard, say, framed }) {
      const f = await framed(), i = heard(f.contentDocument.createElement('img'), 'i'); document.body.append(i); say('moved', i); i.src = good; say('asked', i); await wait(); say('later', i); i.src = other; await wait(); say('again', i); i.removeAttribute('src'); await wait(); say('without', i);
    },
    async loaded_in_a_frame_then_moved({ wait, good, heard, say, framed }) {
      const f = await framed(), i = heard(f.contentDocument.createElement('img'), 'i'); f.contentDocument.body.append(i); i.src = good; await wait(); say('there', i); document.body.append(i); await wait(); say('moved', i); f.contentDocument.body.append(i); await wait(); say('back', i);
    },
    async adopted_from_a_frame_out_of_the_tree({ wait, good, heard, say, framed }) {
      const f = await framed(), i = heard(f.contentDocument.createElement('img'), 'i'); document.adoptNode(i); i.src = good; await wait(); say('adopted then asked', i); const j = heard(new f.contentWindow.Image(), 'j'); j.src = good; await wait(); say('made there', j); document.adoptNode(j); await wait(); say('adopted', j);
    },
    async made_in_the_page_moved_to_a_frame({ wait, good, heard, say, framed }) {
      const f = await framed(), i = heard(document.createElement('img'), 'i'); f.contentDocument.body.append(i); i.src = good; await wait(); say('in the frame', i); const j = heard(new Image(), 'j'); j.src = good; f.contentDocument.body.append(j); await wait(); say('asked, then moved', j);
    },
    async from_a_frame_to_another({ wait, good, heard, say, framed }) {
      const f = await framed(), g = await framed(), i = heard(f.contentDocument.createElement('img'), 'i'); g.contentDocument.body.append(i); i.src = good; await wait(); say('in the other', i); document.body.append(i); await wait(); say('in the page', i);
    },
    async its_frame_gone({ wait, good, other, heard, say, framed }) {
      const f = await framed(), i = heard(f.contentDocument.createElement('img'), 'i'); document.body.append(i); f.remove(); i.src = good; await wait(); say('asked after', i);
      const g = await framed(), j = heard(document.createElement('img'), 'j'); g.contentDocument.body.append(j); g.remove(); j.src = other; await wait(); say('in a removed frame', j);
    },
    async by_the_other_windows_methods({ wait, good, heard, say, framed }) {
      const f = await framed(), w = f.contentWindow, i = heard(document.createElement('img'), 'i'); document.body.append(i); w.Element.prototype.setAttribute.call(i, 'src', good); await wait(); say('set by the frame', i);
      const j = heard(w.document.createElement('img'), 'j'); w.document.body.append(j); Element.prototype.setAttribute.call(j, 'src', good); await wait(); say('set by the page', j);
      w.document.body.innerHTML = `<img src="${good}">`; const k = w.document.body.firstChild; document.body.append(k); heard(k, 'k'); await wait(); say('written there, moved', k);
    },
    async decoded({ wait, good, log, framed }) {
      const f = await framed(), i = f.contentDocument.createElement('img'); document.body.append(i); i.src = good; await i.decode().then(() => log.push('decoded'), (e) => log.push(e.name)); await wait();
    },
    async against_its_documents_base({ wait, log, framed }) {
      const f = await framed('<base href="framed/">'), i = f.contentDocument.createElement('img'), from = () => i.currentSrc.replace(/.*\/(?=\w+\/)/, ''); i.src = 'a.png'; await wait(); log.push('there: ' + from());
      const b = document.createElement('base'); b.href = 'page/'; document.head.append(b); document.body.append(i); await wait(); log.push('moved: ' + from());
    },
    async out_of_a_template({ wait, good, heard, say, template }) {
      const html = `<img src="${good}">`; const a = heard(document.adoptNode(template(html).content.firstChild), 'a'); await wait(); say('adoptNode', a);
      const b = heard(template(html).content.firstChild, 'b'); say('inside', b); document.body.appendChild(b); await wait(); say('appendChild', b);
      const c = heard(document.importNode(template(html).content.firstChild), 'c'); await wait(); say('importNode', c); const d = heard(template(html).content.firstChild.cloneNode(), 'd'); await wait(); say('cloned, inert', d); document.body.append(d); await wait(); say('and put in', d);
      const t = template(html), e = heard(t.content.firstChild, 'e'); document.body.append(t.content); await wait(); say('its contents put in', e);
    },
    async out_of_a_template_then_given_its_address({ wait, good, heard, say, template }) {
      const a = heard(document.adoptNode(template('<img>').content.firstChild), 'a'); a.src = good; await wait(); say('adoptNode', a); const b = heard(template('<img>').content.firstChild, 'b'); document.body.appendChild(b); b.src = good; await wait(); say('appendChild', b);
      const c = heard(template('<img>').content.firstChild, 'c'); c.src = good; await wait(); say('given inside', c); document.body.appendChild(c); await wait(); say('then out', c);
      const d = heard(template('<p><img></p>').content.firstChild.firstChild, 'd'); document.adoptNode(d.parentNode); d.src = good; await wait(); say('its parent adopted', d);
    },
    async out_of_a_document_without_a_window({ wait, good, heard, say }) {
      for (const [name, doc] of [['parsed', new DOMParser().parseFromString('<img>', 'text/html')], ['made', document.implementation.createHTMLDocument('')]]) {
        const i = heard(doc.images[0] || doc.createElement('img'), name); i.src = good; await wait(); say(name + ' there', i); document.body.appendChild(i); await wait(); say(name + ' appendChild', i);
        const j = heard(doc.createElement('img'), name + ' 2'); document.adoptNode(j); j.src = good; await wait(); say(name + ' adoptNode', j);
      }
    },
    async into_a_template({ wait, good, other, heard, say, template }) {
      const i = heard(document.createElement('img'), 'i'); document.body.append(i); i.src = good; await wait(); say('in the page', i); const t = template(''); t.content.append(i); say('put in', i); await wait(); say('later', i); i.src = other; await wait(); say('given another', i); document.body.append(i); await wait(); say('out', i);
      const j = heard(document.createElement('img'), 'j'); j.src = good; t.content.append(j); await wait(); say('on its way, put in', j);
    },
  },
})
