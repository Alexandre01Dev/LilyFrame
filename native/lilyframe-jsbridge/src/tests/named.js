// What a form and a document give by the names of the page's elements (HTML's named properties): each case makes its page in
// the page's body, then says what it reads. Run in Chromium 152 (named.json beside it) and in the bridge's tests.
(() => {
  const body = document.body;
  const d = (x) => {
    if (x === null || x === undefined) return String(x);
    if (x === window) return 'window';
    if (x === document) return 'document';
    if (typeof x === 'function') return 'function ' + x.name;
    if (typeof x !== 'object') return typeof x === 'string' ? JSON.stringify(x) : String(x);
    if (x.nodeType === 1) return x.localName + (x.title ? '.' + x.title : '');
    if (Array.isArray(x)) return '[' + x.map(d).join(' ') + ']';
    const kind = Object.prototype.toString.call(x).slice(8, -1);
    return typeof x.length === 'number' && x !== x.window ? `${kind}(${Array.from(x, d).join(' ')})` : kind;
  };
  const of = (o, k) => { const p = Object.getOwnPropertyDescriptor(o, k); return p ? `${'value' in p ? d(p.value) : 'accessor'}${p.writable ? ' writable' : ''}${p.enumerable ? ' enumerable' : ''}${p.configurable ? ' configurable' : ''}` : 'none'; };
  const strict = (f) => { try { return d(f()); } catch (e) { return e.name; } };
  const make = (tag, more = {}, html = '') => { const e = document.createElement(tag); for (const k in more) e.setAttribute(k, more[k]); e.innerHTML = html; return e; };
  const input = (more) => make('input', more);
  const CASES = {
    // A form's.
    'a field': ['<form><input name=q title=1></form>', (f) => [f.q, document.forms[0].q === f.elements.q, f.nothing, f['']]],
    'by its id': ['<form><input id=q title=1><input id=r name=s title=2></form>', (f) => [f.q, f.r, f.s]],
    'each kind': ['<form><button name=a title=1></button><fieldset name=b title=2></fieldset><input name=c title=3><object name=d title=4></object><output name=e title=5></output><select name=f title=6></select><textarea name=g title=7></textarea></form>', (f) => [...'abcdefg'].map((k) => f[k])],
    'what is no field': ['<form><img name=a title=1><img id=b title=2><input type=image name=c title=3><a name=d title=4></a><label name=e title=5></label><p id=g title=6></p><iframe name=h title=7></iframe><meter name=i title=8></meter></form>', (f) => [...'abcdeghi'].map((k) => f[k])],
    'an image beside a field': ['<form><img name=a title=1><input name=a title=2></form>', (f) => [f.a]],
    'images alike': ['<form><img name=a title=1><img id=a title=2></form>', (f) => [f.a]],
    'an image outside': ['<form></form><img name=a title=1>', (f) => [f.a]],
    'several': ['<form><input type=radio name=r value=1 title=1><input type=radio name=r value=2 title=2 checked><input id=r title=3></form>', (f) => [f.r, f.r.value, f.r.length, f.r === f.r, f.r[1], f.r === f.elements.r, f.r === f.elements.namedItem('r')]],
    'several, one gone': ['<form><input name=r title=1><input name=r title=2></form>', (f) => { const had = f.r, a = d(had); f.firstChild.remove(); return [a, had, f.r]; }],
    'outside, by form=': ['<form id=x></form><input form=x name=q title=1><div><input name=q title=2></div>', (f) => [f.q, f.length, f[0]]],
    'inside, of another': ['<form id=y></form><form id=x><input form=y name=q title=1></form>', () => [document.forms[1].q, document.forms[0].q]],
    'over its own properties': ['<form action=/a method=post><input name=action title=1><input name=method title=2><input name=submit title=3><input name=length title=4><input name=elements title=5><input name=id title=6><input name=style title=7></form>', (f) => [f.action, f.method, f.submit, f.length, f.elements, f.id, f.style, f.getAttribute('action')]],
    'over a node\'s': ['<form><input name=parentNode title=1><input name=nodeName title=2><input name=children title=3><input name=appendChild title=4><input name=constructor title=5><input name=toString title=6><input name=hasOwnProperty title=7><input name=__proto__ title=8><input name=addEventListener title=9><input name=onsubmit title=10></form>', (f) => [f.parentNode, f.nodeName, f.children, f.appendChild, f.constructor, f.toString, f.hasOwnProperty, f.__proto__, f.addEventListener, f.onsubmit]],
    'its real parts, asked otherwise': ['<form><input name=parentNode title=1><input name=nodeName title=2></form>', (f) => [Object.getOwnPropertyDescriptor(Node.prototype, 'parentNode').get.call(f), Object.getOwnPropertyDescriptor(Node.prototype, 'nodeName').get.call(f), f.firstChild.parentNode === f, body.firstChild === f]],
    'in': ['<form><input name=q title=1><input name=length></form>', (f) => ['q' in f, 'z' in f, 'action' in f, 0 in f, 1 in f, 2 in f, Object.hasOwn(f, 'q'), Object.hasOwn(f, 'z'), Object.hasOwn(f, 'action'), Object.hasOwn(f, 0), Reflect.has(f, 'q')]],
    'its keys': ['<form id=x><input name=q><input id=r name=s><input></form>', (f) => { const all = []; for (const k in f) all.push(k); return [Object.keys(f), Object.getOwnPropertyNames(f), all.slice(0, 4), all.includes('q'), all.includes('action'), JSON.stringify(f), Object.keys({ ...f })]; }],
    'its keys, repeated': ['<form><input name=q id=q><input name=q><img name=i><img id=i><input name=0></form>', (f) => [Object.getOwnPropertyNames(f)]],
    'descriptors': ['<form><input name=q title=1><input name=action title=2></form>', (f) => ['q', 'action', '0', '5', 'method'].map((k) => of(f, k))],
    'by place': ['<form><input title=1><img title=2><input type=image title=3><button title=4></button></form>', (f) => [f[0], f[1], f[2], f['0'], f['00'], f[-1], f.length, [...f], Array.from(f), [].slice.call(f)]],
    'a name that is a place': ['<form><input name=1 title=1><input name=7 title=2></form>', (f) => [f[1], f[7], f['7']]],
    'a value given': ['<form><input name=q title=1></form>', (f) => { f.q = 5; return [f.q, strict(() => { 'use strict'; f.q = 6; return 'set'; }), f.q, of(f, 'q')]; }],
    'a value given to a place': ['<form><input title=1></form>', (f) => { f[0] = 5; return [f[0], strict(() => { 'use strict'; f[0] = 6; return 'set'; }), strict(() => { 'use strict'; f[3] = 6; return 'set'; }), f[3]]; }],
    'a value of its own, then a field': ['<form></form>', (f) => { f.q = 5; f.append(input({ name: 'q', title: 1 })); const a = d(f.q); f.q = 6; const b = d(f.q); f.firstChild.remove(); return [a, b, f.q, of(f, 'q')]; }],
    'a property set where a field has its name': ['<form><input name=action title=1></form>', (f) => { f.action = '/b'; return [f.getAttribute('action'), f.action]; }],
    'defined': ['<form><input name=q title=1></form>', (f) => [strict(() => { Object.defineProperty(f, 'q', { value: 5, configurable: true }); return 'defined'; }), f.q, Reflect.defineProperty(f, 'z', { value: 5, configurable: true }), f.z]],
    'deleted': ['<form><input name=q title=1></form>', (f) => [delete f.q, strict(() => { 'use strict'; delete f.q; return 'deleted'; }), f.q, delete f[0], delete f.nothing, f[0]]],
    'frozen': ['<form><input name=q title=1></form>', (f) => [strict(() => Object.freeze(f)), strict(() => Object.preventExtensions(f) && 'done'), f.q]],
    // As the page changes.
    'renamed': ['<form><input name=q title=1></form>', (f) => { const i = f.q; i.name = 'r'; return [f.q, f.r, 'q' in f, Object.getOwnPropertyNames(f), of(f, 'q')]; }],
    'renamed, never asked by its name': ['<form><input name=q title=1></form>', (f) => { f.firstChild.name = 'r'; return [f.q, f.r]; }],
    'renamed, asked by `in`': ['<form><input name=q title=1></form>', (f) => { const had = 'q' in f; f.firstChild.name = 'r'; return [had, f.q]; }],
    'renamed, asked by elements': ['<form><input name=q title=1></form>', (f) => { const had = f.elements.q; had.name = 'r'; return [f.q, f.elements.q]; }],
    'renamed, another takes it': ['<form><input name=q title=1><input title=2></form>', (f) => { f.q; f[0].name = 'r'; const a = d(f.q); f[1].name = 'q'; const b = d(f.q); f[1].name = ''; return [a, b, f.q]; }],
    'renamed twice': ['<form><input name=q title=1></form>', (f) => { f.q.name = 'r'; f.r.name = 's'; return [f.q, f.r, f.s, Object.getOwnPropertyNames(f)]; }],
    'renamed, several': ['<form><input name=q title=1><input name=q title=2></form>', (f) => { f.q; f[0].name = f[1].name = 'r'; return [f.q]; }],
    'renamed, then out': ['<form><input name=q title=1></form>', (f) => { const i = f.q; i.name = 'r'; i.remove(); const a = d(f.q); f.append(i); return [a, f.q, f.r]; }],
    'renamed, out in what holds it': ['<form><div><input name=q title=1></div></form>', (f) => { const i = f.q; i.name = 'r'; f.firstChild.remove(); return [f.q, f.r]; }],
    'renamed, given to another': ['<form id=x><input name=q title=1></form><form id=y></form>', (f) => { const i = f.q; i.name = 'r'; i.setAttribute('form', 'y'); return [f.q, document.forms[1].q, document.forms[1].r]; }],
    'renamed, an image': ['<form><img name=q title=1></form>', (f) => { const i = f.q; i.name = 'r'; const a = d(f.q); i.remove(); return [a, f.q]; }],
    'a past name over its own': ['<form><input name=action title=1></form>', (f) => { f.action.name = 'z'; return [f.action, f.z]; }],
    'moved': ['<form id=x><input name=q title=1></form><form id=y></form>', (f) => { const i = f.q; document.forms[1].append(i); return [f.q, document.forms[1].q]; }],
    'put in, taken out': ['<form></form>', (f) => { const i = input({ name: 'q', title: 1 }), a = d(f.q); f.append(i); const b = d(f.q); i.remove(); return [a, b, f.q, 'q' in f]; }],
    'a type changed': ['<form><input name=q title=1></form>', (f) => { const i = f.firstChild; i.type = 'image'; const a = d(f.q); i.type = 'text'; return [a, f.q]; }],
    'its id changed': ['<form><input id=q title=1></form>', (f) => { const i = f.firstChild; i.id = 'r'; const a = d(f.r); i.removeAttribute('id'); return [a, f.q, f.r]; }],
    'out of the page': ['', () => { const f = make('form', {}, '<input name=q title=1><p><input name=r title=2></p>'); return [f.q, f.r, f[1], f.length]; }],
    'in a shadow tree': ['<div></div>', () => { const r = body.firstChild.attachShadow({ mode: 'open' }); r.innerHTML = '<form><input name=q title=1></form>'; return [r.firstChild.q]; }],
    'copied': ['<form><input name=q title=1></form>', (f) => { f.q; f[0].name = 'r'; const c = f.cloneNode(true); return [c.q, c.r]; }],
    'nested by a script': ['<form id=x></form>', (f) => { const g = make('form', { id: 'y' }, '<input name=q title=1>'); f.append(g); return [f.q, g.q]; }],
    'a table\'s': ['<table><form><tr><td><input name=q title=1></td></tr></form></table>', () => [document.forms[0].q, document.forms[0].length]],
    'a handler\'s scope': ['<form><input name=q title=1><button onclick="window.saw = q"></button></form>', (f) => { f[1].click(); return [window.saw]; }],
    'a name with an upper case': ['<form><input name=Q title=1></form>', (f) => [f.Q, f.q]],
    'a symbol': ['<form><input name="Symbol(a)" title=1></form>', (f) => [f[Symbol('a')], f[Symbol.toStringTag]]],
    'what it is': ['<form><input name=q></form>', (f) => [f instanceof HTMLFormElement, Object.prototype.toString.call(f), Object.getPrototypeOf(f) === HTMLFormElement.prototype, f === document.querySelector('form'), new WeakMap([[f, 1]]).get(document.forms[0]), typeof f, Object.isExtensible(f), strict(() => structuredClone(f)), f === f.firstChild.form]],
    'by a class of the page\'s': ['<form is=x-form><input name=q title=1></form>', () => { if (!customElements.get('x-form')) customElements.define('x-form', class extends HTMLFormElement { get mine() { return this.q; } get me() { return this === document.forms[0]; } }, { extends: 'form' }); const f = document.forms[0]; return [f.mine, f.me, f.q]; }],
    'by a class of the page\'s, made by a script': ['', () => { if (!customElements.get('y-form')) customElements.define('y-form', class extends HTMLFormElement { get mine() { return this.q; } get me() { return this === document.forms[0]; } }, { extends: 'form' }); const f = document.createElement('form', { is: 'y-form' }); f.innerHTML = '<input name=q title=1>'; body.append(f); return [f.mine, f.me, f.q, [...f].length]; }],
    'its prototype\'s own': ['<form><input name=added title=1></form>', (f) => { HTMLFormElement.prototype.added = 5; HTMLFormElement.prototype.self = function () { return this === f; }; const r = [f.added, f.self()]; delete HTMLFormElement.prototype.added; delete HTMLFormElement.prototype.self; return r; }],
    // The list of its fields.
    'the list, renamed': ['<form><input name=q title=1></form>', (f) => [f.elements.q, f.elements.nothing, 'q' in f.elements, Object.getOwnPropertyNames(f.elements), Object.keys(f.elements), of(f.elements, 'q')]],
    'the list, several': ['<form><input name=q title=1><input id=q title=2></form>', (f) => [f.elements.q, f.elements.namedItem('q')]],
    'a set\'s list': ['<form><fieldset><input name=q title=1></fieldset></form>', (f) => [f[0].elements.q, 'q' in f[0].elements, Object.keys(f[0].elements)]],
    'a choice\'s list': ['<select><option id=q title=1><option name=r title=2></select>', () => { const o = body.firstChild.options; return [o.q, o.r, o.z, 'q' in o, Object.keys(o)]; }],
    'members of a form with fields of those names': ['<form action=/a><input name=reset title=1><input name=method><input name=matches><input name=innerHTML><input name=closest><input name=getAttribute><input name=scrollLeft><input name=length value=5><button type=reset></button></form>', (f) => {
      f.length.value = 6;
      f.lastChild.click();
      const { webkitMatchesSelector, checkVisibility, scrollBy, scrollTo } = f;
      scrollBy.call(f, 1, 1), scrollTo.call(f, 0, 0);
      return [f.length.value, webkitMatchesSelector.call(f, 'form'), checkVisibility.call(f), new FormData(f).get('length')];
    }],
    // The document's.
    'document: each kind': ['<form name=a title=1></form><img name=b title=2><embed name=c title=3><object name=e title=4></object><input name=g title=6><a name=h title=7></a><div name=i title=8></div>', () => [...'abceghi'].map((k) => document[k])],
    'document: an iframe': ['<iframe name=fr title=5></iframe>', () => [document.fr === frames[0], document.fr === window]],
    'document: by an id': ['<form id=a title=1></form><img id=b title=2><img id=c name=x title=3><embed id=e title=4><object id=g title=5></object><iframe id=h title=6></iframe><p id=i title=7></p>', () => [...'abceghi'].map((k) => document[k])],
    'document: several': ['<form name=a title=1></form><img name=a title=2>', () => { const had = document.a, s = d(had); document.images[0].remove(); return [s, had, document.a]; }],
    'document: several, an iframe among them': ['<iframe name=a title=1></iframe><img name=a title=2>', () => [document.a, document.a.length]],
    'document: over its own': ['<img name=body title=1><img name=title title=2><form name=createElement title=3></form>', () => [body, document.title, document.createElement, of(document, 'title')]],
    'document: `in` and its keys': ['<form name=qf title=1></form><img id=qi name=qn title=2>', () => ['qf' in document, 'qi' in document, 'zz' in document, Object.keys(document).filter((k) => /^q/.test(k)), Object.getOwnPropertyNames(document).filter((k) => /^q/.test(k)), of(document, 'qf')]],
    'document: as the page changes': ['', () => { const f = make('form', { name: 'qf', title: 1 }), a = d(document.qf); body.append(f); const b = d(document.qf); f.name = 'qg'; const c = [document.qf, document.qg].map(d); f.remove(); return [a, b, c.join(), document.qg, 'qg' in document]; }],
    'document: a value given': ['<form name=qf title=1></form>', () => { document.qf = 5; const a = d(document.qf), b = strict(() => { 'use strict'; document.qf = 6; return 'set'; }); return [a, b, of(document, 'qf'), delete document.qf, document.qf]; }],
    'document: a value of its own, then a form': ['', () => { document.qv = 5; body.innerHTML = '<form name=qv title=1></form>'; const a = d(document.qv); body.innerHTML = ''; const r = [a, document.qv]; delete document.qv; return r; }],
    'document: not in its tree': ['<template><form name=qf></form></template>', () => { make('div', {}, '<form name=qg></form>'); return [document.qf, document.qg]; }],
    'document: an object with an object in it': ['<object name=a title=1><object name=b title=2></object></object>', () => [document.a, document.b]],
    'document: another one': ['', () => { const o = document.implementation.createHTMLDocument(''); o.body.innerHTML = '<form name=qf title=1><input name=q title=2></form>'; return [o.qf, o.forms[0].q, document.qf]; }],
    'document.forms': ['<form name=a title=1></form><form id=b title=2></form>', () => [document.forms.a, document.forms.b, document.forms['b'], document.forms.namedItem('a')]],
    'a field of a form of a name': ['<form name=login><input name=user title=1></form>', () => [document.login.user, login.user]],
  };
  const out = {};
  for (const [name, [html, read]] of Object.entries(CASES)) {
    body.innerHTML = html;
    try { out[name] = read(document.forms[0]).map(d).join(' | '); } catch (e) { out[name] = `${e.name}: ${e.message}`; }
  }
  body.innerHTML = '';
  return JSON.stringify(out, null, 1);
})()
