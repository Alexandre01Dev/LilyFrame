// The document of a template's contents, and what moves between it and the page's. The same script in Chromium gives what
// the test expects.
(() => {
  const said = [], say = (what, ...facts) => said.push(`${what}: ${facts.map((f) => f === undefined ? 'undefined' : f === null ? 'null' : typeof f === 'object' ? f.nodeName : String(f)).join(' ')}`);
  const make = (name) => document.createElement(name), where = (n) => (n.ownerDocument === document ? 'page' : n.ownerDocument === inert ? 'inert' : 'other');
  const t = make('template'), inert = t.content.ownerDocument;
  say('document', inert !== document, inert.defaultView, inert instanceof HTMLDocument, inert.nodeType, inert.childNodes.length, inert.documentElement, inert.body, inert.URL, inert.contentType, inert.compatMode, inert.readyState, inert.characterSet, inert.doctype);
  say('template', where(t), where(t.content), t.content.ownerDocument === make('template').content.ownerDocument);
  t.innerHTML = '<p>a<b>b</b></p><!--c--><template><i>d</i></template><img src="/x.png">';
  const inner = t.content.querySelector('template');
  say('parsed', where(t.content.firstChild), where(t.content.firstChild.firstChild), where(t.content.childNodes[1]), where(inner), where(inner.content), where(inner.content.firstChild));
  say('of inert', inert.createElement('template').content.ownerDocument === inert, where(inert.createElement('p')));
  const img = t.content.querySelector('img');
  say('image', img.src, img.getAttribute('src'), img.complete, img.baseURI, img.isConnected);
  const d = make('div');
  t.content.append(d);
  say('put in', where(d));
  d.innerHTML = '<u>x</u>';
  say('its markup', where(d.firstChild));
  document.body.append(d);
  say('taken out', where(d), where(d.firstChild), where(d.firstChild.firstChild));
  const copy = t.content.cloneNode(true), whole = t.cloneNode(true), brought = document.importNode(t.content, true), shallow = t.cloneNode(false);
  say('cloned', where(copy), where(copy.firstChild), where(copy.querySelector('template')), where(copy.querySelector('template').content.firstChild));
  say('template cloned', where(whole), where(whole.content), where(whole.content.firstChild), whole.content.childNodes.length, shallow.content.childNodes.length);
  say('imported', where(brought), where(brought.firstChild), where(brought.querySelector('template')), where(brought.querySelector('template').content), where(brought.querySelector('template').content.firstChild));
  const host = make('div');
  host.append(copy);
  say('appended', where(copy), where(host.firstChild), where(host.querySelector('template')), where(host.querySelector('template').content));
  const adopted = document.adoptNode(t.content.firstChild);
  say('adopted', where(adopted), where(adopted.lastChild.firstChild), adopted.parentNode);
  const other = document.implementation.createHTMLDocument(''), moved = make('template');
  moved.innerHTML = '<s>e</s>';
  other.body.append(moved);
  const theirs = moved.content.ownerDocument;
  say('moved', where(moved), theirs !== document && theirs !== inert && theirs !== other, moved.content.firstChild.ownerDocument === theirs, other.createElement('template').content.ownerDocument === theirs);
  document.body.append(moved);
  say('moved back', where(moved), where(moved.content), where(moved.content.firstChild));
  let made = [];
  customElements.define('x-inert', class extends HTMLElement {
    constructor() { super(); made.push('made'); }
    connectedCallback() { made.push('connected'); }
    adoptedCallback() { made.push('adopted'); }
  });
  t.innerHTML = '<x-inert></x-inert>';
  say('custom', made.join() || 'none', t.content.firstChild.constructor.name); made = [];
  t.content.cloneNode(true);
  say('custom cloned', made.join() || 'none'); made = [];
  const imported = document.importNode(t.content, true);
  say('custom imported', made.join() || 'none', imported.firstChild.constructor.name === 'HTMLElement'); made = [];
  host.append(t.content.cloneNode(true));
  say('custom appended out of the page', made.join() || 'none'); made = [];
  document.body.append(t.content.cloneNode(true));
  say('custom appended to the page', made.join() || 'none'); made = [];
  document.body.append(imported);
  say('custom imported appended', made.join() || 'none'); made = [];
  const live = make('x-inert');
  t.content.append(live);
  say('custom put in', made.join() || 'none', where(live)); made = [];
  document.body.append(live);
  say('custom taken out', made.join() || 'none', where(live));
  t.innerHTML = '<a onclick="1">x</a><a onclick="this is no script">y</a>';
  const [a, wrong] = t.content.children;
  const kept = make('a'); kept.setAttribute('onclick', '2'); const itsOwn = kept.onclick;
  say('handler', a.onclick, wrong.onclick);
  a.click();
  document.body.append(a); say('handler moved', typeof a.onclick);
  t.content.append(kept); say('handler put in', kept.onclick === itsOwn, kept.onclick); document.body.append(kept); say('handler taken out', kept.onclick === itsOwn, typeof kept.onclick);
  const listening = make('a'), hears = () => {}; listening.onclick = hears; t.content.append(listening); say('listener put in', listening.onclick === hears, listening.onclick); document.body.append(listening); say('listener taken out', listening.onclick === hears);
  globalThis.ran = 0;
  t.innerHTML = '<a onclick="ran++">x</a>'; t.content.firstChild.click(); t.content.firstChild.dispatchEvent(new Event('click')); say('handler of an inert node', ran);
  document.body.append(t.content.firstChild); document.body.lastChild.click(); say('handler once moved', ran);
  t.innerHTML = '<p>a<table></table><div class=a></div><script>ran = 100</script>';
  say('mode', t.content.querySelector('p table') !== null, t.content.querySelectorAll('.A').length);
  const script = t.content.querySelector('script');
  document.body.append(script); say('parsed script moved', ran);
  const range = document.createRange(); range.selectNodeContents(t.content);
  say('range', where(range.cloneContents()), where(range.createContextualFragment('<q>x</q>')), where(range.extractContents()));
  {
    const deep = make('div'); deep.innerHTML = '<p><b title=x></b></p>';
    const attr = deep.querySelector('b').attributes[0], kept = make('template');
    kept.content.append(deep); say('attribute put in', where(attr), where(attr.ownerElement));
    document.body.append(deep); say('attribute taken out', where(attr), where(attr.ownerElement));
    const host = make('div'), shadow = host.attachShadow({ mode: 'open' }); shadow.innerHTML = '<section><p></p></section>';
    kept.content.append(make('div')); kept.content.lastChild.append(host);
    say('shadow put in deep', where(shadow), where(shadow.firstChild.firstChild)); document.body.append(host); say('shadow taken out', where(shadow), where(shadow.firstChild.firstChild));
  }
  const onTemplate = document.createRange(); onTemplate.selectNodeContents(t);
  say('range of a template', where(onTemplate.createContextualFragment('<q>x</q>')));
  {
    const box = document.createElement('div'), kept = (box.innerHTML = '<template><i></i></template>', box.firstChild.content);
    const elsewhere = document.implementation.createHTMLDocument(''), xml = document.implementation.createDocument('http://www.w3.org/1999/xhtml', 'html', null);
    const facts = () => { const d = kept.ownerDocument; return [d.contentType, d.URL, d.defaultView, d === document, kept.firstChild.nodeName].join(' '); };
    say('kept', facts()); elsewhere.adoptNode(box); say('kept elsewhere', facts()); xml.adoptNode(box); say('kept in xml', facts());
    const own = xml.createElementNS('http://www.w3.org/1999/xhtml', 'template'); say('of xml', own.content.ownerDocument.contentType, own.content.ownerDocument === kept.ownerDocument);
  }
  const root = make('div'); t.content.append(root); const shadow = root.attachShadow({ mode: 'open' }); shadow.innerHTML = '<q>x</q>';
  say('shadow', where(shadow), where(shadow.firstChild)); document.body.append(root); say('shadow moved', where(shadow), where(shadow.firstChild));
  return said.join('\n');
})()
