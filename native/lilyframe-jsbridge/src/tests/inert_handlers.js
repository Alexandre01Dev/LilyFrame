// Handler attributes of nodes parsed or set without a window, by the way they come to the page.
// The same script in Chromium gives what the test expects.
(() => {
  const said = [], say = (what, ...f) => said.push(what + ': ' + f.join(' '));
  globalThis.ran = 0;
  const make = (n) => document.createElement(n), T = (html) => { const t = make('template'); t.innerHTML = html; return t; };
  const markup = '<a onclick="ran++">x</a>';
  const click = (what, e) => { ran = 0; e.click(); const one = ran; e.dispatchEvent(new Event('click')); say(what, one, ran, typeof e.onclick, e.getAttribute('onclick')); };
  const put = (e) => { document.body.append(e); return document.body.lastElementChild; };
  click('moved', put(T(markup).content.firstChild));
  click('contents appended whole', put(T(markup).content));
  click('cloned then appended', put(T(markup).content.cloneNode(true)));
  click('imported', put(document.importNode(T(markup).content, true)));
  click('adopted by adoptNode', put(document.adoptNode(T(markup).content.firstChild)));
  click('adopted, never connected', document.adoptNode(T(markup).content.firstChild));
  { const e = put(T(markup).content.firstChild); e.setAttribute('onclick', 'ran += 5'); click('moved, attribute set again', e); }
  { const e = put(T(markup).content.firstChild), c = e.cloneNode(true); click('a clone of one moved', put(c)); }
  { const t = make('template'), e = make('a'); t.content.append(e); e.setAttribute('onclick', 'ran++'); click('set while inert, then moved', put(e)); }
  { const t = make('template'), e = make('a'); e.setAttribute('onclick', 'ran++'); t.content.append(e); click('set in the page, moved in', e); click('and out', put(e)); }
  { const t = make('template'), e = make('a'); e.addEventListener('click', () => ran++); t.content.append(e); click('listener, moved in', e); click('listener, out', put(e)); }
  { const t = make('template'), e = make('a'); t.content.append(e); e.onclick = () => ran++; click('property set while inert', e); click('property, out', put(e)); }
  { const e = new DOMParser().parseFromString(markup, 'text/html').body.firstChild; click('DOMParser, moved', put(e)); }
  { const e = document.importNode(new DOMParser().parseFromString(markup, 'text/html').body.firstChild, true); click('DOMParser, imported', put(e)); }
  { const d = document.implementation.createHTMLDocument(''); d.body.innerHTML = markup; click('createHTMLDocument, moved', put(d.body.firstChild)); }
  { const d = make('div'); d.innerHTML = `<template>${markup}</template>`; click('template in markup, moved', put(d.firstChild.content.firstChild)); }
  { const d = make('div'); d.innerHTML = `<template>${markup}</template>`; click('template in markup, cloned', put(d.firstChild.content.cloneNode(true))); }
  return said.join('\n');
})()
