// Which `<base>` a document's addresses are read against, as bases come, go, move and change: the first in tree order that
// has an `href`, out of templates and shadow trees. Each case is run in a page of its own; Chromium gives what the test
// expects. Addresses are written from the page's folder, `page` for its own.
({
  parts() {
    const log = [], wait = (ms = 60) => new Promise((r) => setTimeout(r, ms)), own = location.href, folder = own.replace(/[^/]*$/, '');
    const short = (url) => (url.startsWith(own) ? 'page' + url.slice(own.length) : url.startsWith(folder) ? './' + url.slice(folder.length) : url);
    const link = document.createElement('a'); link.setAttribute('href', 'x');
    const base = (href, into) => { const b = document.createElement('base'); if (href !== null) b.setAttribute('href', href); if (into) into.append(b); return b; };
    // The document's base and a link's address, out of the tree and in it.
    const say = (what, doc = document) => { const a = doc.createElement('a'); a.setAttribute('href', 'x'); log.push(`${what}: ${short(doc.baseURI)} ${short(a.href ?? '-')}`); };
    return { log, wait, short, link, base, say };
  },
  cases: {
    async come_and_go({ base, say, link, log, short }) {
      say('none'); const b = base('one/', document.head); say('added'); log.push(short(link.href)); b.href = 'two/'; say('changed'); b.setAttribute('href', 'three/'); say('set'); b.removeAttribute('href'); say('without href');
      b.href = 'four/'; say('with it again'); b.remove(); say('removed'); document.head.append(b); say('back'); document.head.replaceChildren(); say('emptied');
    },
    async first_in_tree_order({ base, say }) {
      const a = base('a/', document.body); say('in the body'); const b = base('b/'); document.body.prepend(b); say('one put before'); document.body.append(b); say('moved after');
      document.head.append(b); say('moved to the head'); const c = base(null); document.head.prepend(c); say('one without href first'); c.href = 'c/'; say('given one'); c.target = '_blank'; c.removeAttribute('href'); say('taken'); b.remove(); say('the second removed'); a.remove(); say('only one without href');
    },
    async in_a_subtree({ base, say }) {
      const box = document.createElement('div'), deep = document.createElement('p'); box.append(deep); base('deep/', deep); say('detached'); document.body.append(box); say('its tree put in');
      const other = document.createElement('div'); base('other/', other); document.body.prepend(other); say('another tree before'); document.body.append(other); say('that tree moved after'); box.remove(); say('the first tree out');
      document.body.innerHTML = '<div><base href="written/"></div>'; say('written'); document.body.textContent = ''; say('all out');
      const f = document.createDocumentFragment(); base('f1/', f); base('f2/', f); say('in a fragment'); document.head.append(f); say('the fragment put in'); document.head.querySelector('base').remove(); say('its first out');
    },
    async in_a_template({ base, say }) {
      document.body.innerHTML = '<template><base href="inert/"></template>'; say('written in one'); const t = document.body.firstChild; say('its document', t.content.ownerDocument);
      const b = t.content.firstChild; document.head.append(b); say('taken out'); t.content.append(b); say('put back'); document.head.append(t.content.cloneNode(true)); say('cloned out');
      const d = document.createElement('template'); d.append(base('child/')); document.head.prepend(d); say('a child of the template itself');
    },
    async in_a_shadow_tree({ base, say }) {
      const host = document.createElement('div'); document.body.append(host); const root = host.attachShadow({ mode: 'open' }); const b = base('shadow/', root); say('in one'); const l = document.createElement('a'); root.append(l); say('still');
      host.append(b); say('slotted light child'); root.append(b); say('back in');
    },
    async other_names({ say }) {
      const svg = document.createElementNS('http://www.w3.org/2000/svg', 'base'); svg.setAttribute('href', 'svg/'); document.head.append(svg); say('svg');
      const none = document.createElementNS(null, 'base'); none.setAttribute('href', 'none/'); document.head.append(none); say('no namespace');
      const x = document.createElementNS('http://www.w3.org/1999/xhtml', 'base'); x.setAttributeNS('http://www.w3.org/1999/xlink', 'xlink:href', 'xlink/'); document.head.append(x); say('xlink');
      const p = document.createElementNS('http://www.w3.org/1999/xhtml', 'p:base'); p.setAttribute('href', 'prefixed/'); document.head.append(p); say('prefixed');
    },
    async odd_addresses({ base, say }) {
      const b = base('', document.head); say('empty'); b.setAttribute('href', '  spaced/  '); say('spaces'); b.setAttribute('href', 'http://['); say('invalid'); b.setAttribute('href', 'data:text/html,x'); say('data');
      b.setAttribute('href', 'javascript:1'); say('javascript'); b.setAttribute('href', 'https://site.test/a/b?c#d'); say('absolute'); b.setAttribute('href', '//host.test/p/'); say('scheme relative'); b.setAttribute('href', '#f'); say('fragment'); b.setAttribute('href', 'blob:x'); say('blob'); b.setAttribute('href', 'about:blank'); say('about');
    },
    async an_odd_one_before_a_good_one({ base, say }) {
      const b = base('data:,x', document.head); base('good/', document.head); say('data first'); b.setAttribute('href', 'http://['); say('invalid first'); b.setAttribute('href', ''); say('empty first');
    },
    async a_parsed_document({ base, say }) {
      const d = new DOMParser().parseFromString('<base href="parsed/"><p>x', 'text/html'); say('parsed', d); say('the page'); d.querySelector('base').remove(); say('its base removed', d); base('later/', d.body); say('one added', d);
      base('page/', document.head); say('the page has one', d); say('the page'); const e = new DOMParser().parseFromString('<p>x', 'text/html'); say('parsed then', e); document.head.replaceChildren(); say('the page none', e);
      d.adoptNode(document.body); document.head.append(d.querySelector('base')); say('its base in the page'); say('it', d);
    },
    async a_made_document({ base, say }) {
      const d = document.implementation.createHTMLDocument(''); say('made', d); const b = base('made/', d.head); say('with one', d); say('the page'); document.head.append(b); say('moved to the page', d); say('the page');
      const x = document.implementation.createDocument('http://www.w3.org/1999/xhtml', 'html', null); base('xml/', x.documentElement); say('xml', x);
      const c = d.cloneNode(true); say('cloned', c); base('clone/', c.head); say('cloned, with one', c); const w = document.cloneNode(true); say('the page cloned', w); say('without its nodes', document.cloneNode()); document.head.replaceChildren(); say('the page, none', w); w.querySelector('base').remove(); say('its base removed', w);
      say('imported html', new DOMParser().parseFromString('<base href="u/">', 'text/html').cloneNode(true)); say('of new Document', new Document());
    },
    async what_reads_it({ base, log, short }) {
      const i = document.createElement('img'), f = document.createElement('form'), l = document.createElement('link'); i.src = 'i.png'; f.action = 'f'; l.href = 'l.css'; document.body.append(i, f, l);
      const all = (what) => log.push(`${what}: ${[i.src, f.action, l.href, document.body.baseURI, document.createTextNode('').baseURI, new Range().startContainer.baseURI].map(short).join(' ')}`);
      all('none'); const b = base('b/', document.head); all('one'); b.remove(); all('gone'); log.push(b.href === '' ? 'empty' : short(b.href)); b.href = ''; log.push(short(b.href)); document.head.append(b); b.href = 'q/'; log.push(short(b.href));
    },
    async many({ base, say, log, short, link }) {
      const all = []; for (let i = 0; i < 200; i++) all.push(base(i % 3 ? null : `n${i}/`, document.body)); say('many'); for (let i = 0; i < 100; i++) all[i].remove(); say('half gone'); document.body.append(...all.slice(100, 150)); say('some moved last');
      let seen = ''; for (let i = 150; i < 160; i++) { all[i].remove(); seen += short(link.href) + ' '; } log.push(seen.trim()); document.body.reverse?.(); all[199].href = 'last/'; document.body.prepend(all[199]); say('the last first');
    },
  },
})
