'use strict';
// Pages whose requests say, or not, where they come from: what each server hears of the page, by the policy the page, the
// element, the redirect or the style sheet has. Two servers a case: the page's and another site's.
const http = require('node:http');

const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64');
const POLICIES = ['no-referrer', 'no-referrer-when-downgrade', 'same-origin', 'origin', 'strict-origin', 'origin-when-cross-origin', 'strict-origin-when-cross-origin', 'unsafe-url'];

const meta = (content, name = 'referrer') => `<meta name="${name}" content="${content}">`;
const after = (ms, script) => `<script>setTimeout(()=>{${script}},${ms})</script>`;
/** The page's own requests, then another site's: a picture, a script, a sheet, a fetch, an iframe. */
const everything = (C) =>
  `<img src="/own.png"><script src="/own.js"></script><img src="${C}/img.png"><script src="${C}/script.js"></script><link rel=stylesheet href="${C}/sheet.css">` +
  `<script>fetch('/own.txt');fetch('${C}/fetch.txt')</script><iframe src="${C}/frame.html"></iframe>`;
/** An attribute on each element that has it. */
const elements = (C, more) =>
  `<img src="${C}/img.png" ${more}><img srcset="${C}/srcset.png 1x" ${more}><script src="${C}/script.js" ${more}></script><script type=module src="${C}/module.js" ${more}></script>` +
  `<link rel=stylesheet href="${C}/sheet.css" ${more}><link rel=modulepreload href="${C}/modulepreload.js" ${more}><iframe src="${C}/frame.html" ${more}></iframe>` +
  `<img src="/own.png" ${more}><iframe src="/own.html" ${more}></iframe>`;
/** The same, made by a script, the policy given by its property. */
const made = (C, policy) =>
  `<body><script>for(const [tag,at,more] of [['img','/img.png'],['script','/script.js'],['script','/module.js',{type:'module'}],['link','/sheet.css',{rel:'stylesheet'}],['iframe','/frame.html']]){` +
  `const e=document.createElement(tag);e.referrerPolicy='${policy}';Object.assign(e,more);e[tag==='link'?'href':'src']='${C}'+at;document.body.append(e)}</script>`;
const to = (address, policy) => `/to?${policy ? `policy=${encodeURIComponent(policy)}&` : ''}at=${encodeURIComponent(address)}`;
const link = (attributes, tag = 'a') => (tag === 'area' ? `<img usemap="#m" src="data:,"><map name=m><area id=go shape=default ${attributes}></map>` : `<a id=go ${attributes}>go</a>`) + after(200, 'go.click()');

/** What the page of an iframe does to go elsewhere, or to send the window (`/goer.html?act=…`), `C` the other site's origin. */
const ACTS = {
  location: (C) => `location.href='${C}/next.html'`,
  'location, here': () => "location.href='/next.html'",
  link: (C) => `const a=document.createElement('a');a.href='${C}/next.html';a.referrerPolicy='origin';document.body.append(a);a.click()`,
  form: (C) => `const f=document.createElement('form');f.method='post';f.action='${C}/next.html';document.body.append(f);f.submit()`,
  reload: () => "if(sessionStorage.seen)location.href='/next.html';else{sessionStorage.seen=1;location.reload()}",
  top: (C) => `top.location.href='${C}/next.html'`,
  'a link to the top': (C) => `const a=document.createElement('a');a.href='${C}/next.html';a.target='_top';a.rel='noreferrer';document.body.append(a);a.click()`,
};
const goer = (act, say = '', policy = null) => `/goer.html?act=${encodeURIComponent(act)}&say=${say}${policy === null ? '' : `&policy=${policy}`}`;
const framed = (more, script) => `<iframe id=i name=f src="/empty.html" ${more}></iframe><a id=go></a>${after(400, script)}`;

/** The cases: their markup, `C` the other site's origin, or { headers, page }. `goes`: the page is left for another. */
const CASES = {
  'nothing said': (C) => everything(C),
  ...Object.fromEntries([...POLICIES, '', 'never', 'default', 'always', 'origin-when-crossorigin', 'nonsense', 'No-Referrer', ' no-referrer ', 'origin, no-referrer'].map((p) => [`a meta, "${p}"`, (C) => meta(p) + everything(C)])),
  ...Object.fromEntries([...POLICIES, 'nonsense', 'origin, nonsense', 'No-Referrer'].map((p) => [`the page's header, "${p}"`, (C) => ({ headers: { 'Referrer-Policy': p }, page: everything(C) })])),
  'a header, then a meta that says more': (C) => ({ headers: { 'Referrer-Policy': 'no-referrer' }, page: meta('unsafe-url') + everything(C) }),
  'a header, then a meta that says less': (C) => ({ headers: { 'Referrer-Policy': 'unsafe-url' }, page: meta('no-referrer') + everything(C) }),
  'a header, then a meta of no policy': (C) => ({ headers: { 'Referrer-Policy': 'no-referrer' }, page: meta('nonsense') + meta('') + everything(C) }),
  'two metas': (C) => meta('unsafe-url') + meta('no-referrer') + everything(C),
  'two metas, the last of no policy': (C) => meta('no-referrer') + meta('nonsense') + everything(C),
  'a meta after a picture and a script': (C) => `<img src="${C}/before.png"><script src="${C}/before.js"></script>${meta('no-referrer')}<img src="${C}/after.png"><script src="${C}/after.js"></script>`,
  'a meta in the body, of another case': (C) => `<body>${meta('no-referrer', 'ReFerrer')}<img src="${C}/img.png">`,
  'a meta in a template': (C) => `<template>${meta('no-referrer')}</template><img src="${C}/img.png">`,
  'a meta of a name with spaces': (C) => `${meta('no-referrer', ' referrer ')}<img src="${C}/img.png">`,
  'a meta a script puts in': (C) => `<script>{const m=document.createElement('meta');m.name='referrer';m.content='no-referrer';document.head.append(m);new Image().src='${C}/img.png';fetch('${C}/fetch.txt')}</script>`,
  'a meta a script changes, then takes out': (C) => `${meta('origin')}<script>{const m=document.querySelector('[name=referrer]'),ask=(n)=>fetch('/'+n+'.txt');ask('first');m.content='no-referrer';ask('changed');m.content='';ask('emptied');m.content='unsafe-url';ask('more');m.name='other';ask('named-otherwise');m.name='referrer';ask('named-again');m.remove();ask('gone')}</script>`,
  'a meta taken out, and put in again': () => `${meta('origin')}<script>{const m=document.querySelector('[name=referrer]'),ask=(n)=>fetch('/'+n+'.txt');m.remove();ask('gone');document.head.append(m);const o=m.cloneNode();o.content='no-referrer';ask('made');document.head.append(o);ask('second');m.remove();document.head.append(m);ask('first-again')}</script>`,
  'a lazy image, asked for after a meta of a script': (C) => `<body><div style="height:20000px"></div><img id=i loading=lazy src="${C}/img.png">${after(200, "const m=document.createElement('meta');m.name='referrer';m.content='no-referrer';document.head.append(m);i.scrollIntoView()")}`,
  "a policy said before the page's meta": (C) => ({ headers: { 'Referrer-Policy': 'no-referrer' }, page: `<img src="${C}/before.png"><script>fetch('${C}/before.txt')</script>${meta('unsafe-url')}<img src="${C}/after.png"><script>fetch('${C}/after.txt')</script>` }),
  ...Object.fromEntries([...POLICIES, '', 'nonsense', 'No-Referrer', ' no-referrer ', 'never'].map((p) => [`the elements' own, "${p}"`, (C) => elements(C, `referrerpolicy="${p}"`)])),
  "the elements' own says more than the page's": (C) => meta('no-referrer') + elements(C, 'referrerpolicy=unsafe-url'),
  "the elements' own says less than the page's": (C) => meta('unsafe-url') + elements(C, 'referrerpolicy=no-referrer'),
  "the elements' own, of no policy, in a page that says none": (C) => meta('no-referrer') + elements(C, 'referrerpolicy=nonsense'),
  'elements a script makes': (C) => made(C, 'no-referrer'),
  'elements a script makes, of the page that says less': (C) => meta('no-referrer') + made(C, 'origin'),
  "an img's own, given later": (C) => `<img id=i src="${C}/img.png">${after(300, "i.referrerPolicy='no-referrer'")}`,
  "an img's own, given later, the same": (C) => `<img id=i src="${C}/img.png">${after(300, "i.referrerPolicy='nonsense'")}`,
  'two imgs of one picture': (C) => `<img src="${C}/img.png" referrerpolicy=no-referrer><img src="${C}/img.png">`,
  "a module's imports": (C) => `<script type=module src="/importer.js" referrerpolicy=no-referrer></script><script type=module>import '${C}/inline.js'</script>`,
  "a module's imports, nothing said": () => `<script type=module src="/importer.js"></script>`,
  "a module's imports, of a page that says none": () => `${meta('no-referrer')}<script type=module src="/importer.js"></script>`,
  'import()': (C) => `${meta('origin')}<script>import('/dynamic.js').catch(()=>{})</script><script referrerpolicy=no-referrer>import('/dynamic2.js').catch(()=>{})</script>`,
  ...Object.fromEntries(['', 'no-referrer', 'same-origin', 'origin', 'unsafe-url'].map((p) => [`a style's picture, of a page of "${p}"`, (C) => `${meta(p)}<style>div{height:9px;background:url(${C}/style.png)}</style><div></div>`])),
  ...Object.fromEntries(['', 'no-referrer', 'unsafe-url'].map((p) => [`a picture asked for ahead, "${p}"`, (C) => `<link rel=preload as=image href="${C}/preload.png" referrerpolicy="${p}">`])),
  "a sheet's own files": (C) => `<link rel=stylesheet href="/files.css"><link rel=stylesheet href="${C}/files-there.css"><div class=a></div><div class=b></div>`,
  "a sheet's own files, its answer's policy": () => `<link rel=stylesheet href="/files.css?policy=no-referrer"><div class=a></div>`,
  "a sheet's own files, its answer says more": () => `${meta('no-referrer')}<link rel=stylesheet href="/files.css?policy=unsafe-url"><div class=a></div>`,
  "a sheet's own files, its link's policy": () => `<link rel=stylesheet href="/files.css" referrerpolicy=no-referrer><div class=a></div>`,
  "a sheet's own files, its page's policy": () => `${meta('no-referrer')}<link rel=stylesheet href="/files.css"><div class=a></div>`,
  ...Object.fromEntries(['', 'no-referrer', 'origin', 'unsafe-url', 'nonsense', 'unsafe-url, no-referrer'].map((p) => [`sent on, "${p}" said on the way`, (C, own) =>
    ['img.png', 'script.js', 'sheet.css', 'frame.html'].map((f, i) => `<${['img', 'script', 'link rel=stylesheet', 'iframe'][i]} ${i === 2 ? 'href' : 'src'}="${to(`${C}/${f}`, p)}">${['', '</script>', '', '</iframe>'][i]}`).join('') +
    `<img src="${C}${to(`${own}/back.png`, p)}"><script>fetch('${to(`${C}/fetch.txt`, p)}')</script>`])),
  "sent on, more said on the way than the img's own": (C) => `<img src="${to(`${C}/img.png`, 'unsafe-url')}" referrerpolicy=no-referrer>`,
  "sent on, less said on the way than the img's own": (C) => `<img src="${to(`${C}/img.png`, 'no-referrer')}" referrerpolicy=unsafe-url>`,
  'a meta that is put before its table, after one in it': (C) => `<table><tr><td>${meta('unsafe-url')}<img src="${C}/within.png"></td></tr>${meta('no-referrer')}</table><img src="${C}/after.png">`,
  'a meta that is put before its table, and says nothing': (C) => `<table><tr><td>${meta('unsafe-url')}</td></tr>${meta('nonsense')}</table><img src="${C}/after.png">`,
  "fetch's own": (C) =>
    `${meta('origin')}<script>for(const [n,o] of Object.entries({none:{referrerPolicy:'no-referrer'},whole:{referrerPolicy:'unsafe-url'},empty:{referrerPolicy:''},nobody:{referrer:''},client:{referrer:'about:client'},` +
    `elsewhere:{referrer:'/other/page?of=mine'},'elsewhere-whole':{referrer:'/other/page?of=mine',referrerPolicy:'unsafe-url'},foreign:{referrer:'${C}/x'}})){fetch('${C}/'+n+'.txt',o).catch(()=>{});fetch(new Request('/'+n+'.txt',o)).catch(()=>{})}</script>`,
  "XMLHttpRequest and sendBeacon": (C) => `${meta('origin')}<script>{const x=new XMLHttpRequest();x.open('GET','/xhr.txt');x.send();navigator.sendBeacon('/beacon.txt','b')}</script>`,
  ...Object.fromEntries(['', 'no-referrer', 'same-origin', 'origin', 'unsafe-url'].map((p) => [`posts, of a page of "${p}"`, (C) =>
    `${meta(p)}<script>for(const at of ['','${C}'])for(const mode of ['cors','no-cors'])fetch(at+'/'+mode+'.txt',{method:'POST',mode,body:'b'}).catch(()=>{});navigator.sendBeacon('${C}/beacon.txt','b')</script>`])),
  'a worker and what it asks for': () => `${meta('origin')}<script>new Worker('/worker.js')</script>`,
  ...Object.fromEntries(['', 'no-referrer', 'unsafe-url'].map((p) => [`a worker that asks another site, of a page of "${p}"`, () => `${meta(p)}<script>new Worker('/worker-there.js?policy=');new Worker('/worker-said.js?policy=no-referrer')</script>`])),
  'XMLHttpRequest to another site, of a page of "no-referrer"': (C) => `${meta('no-referrer')}<script>{const x=new XMLHttpRequest();x.open('GET','${C}/xhr.txt');x.send()}</script>`,
  "an iframe's own page, whose answer says none": (C) => `${meta('unsafe-url')}<iframe src="/inside.html?policy=no-referrer"></iframe><iframe src="${C}/inside-there.html"></iframe>`,
  "an iframe of the page's text": (C) => `${meta('origin')}<iframe srcdoc="<img src='/inner.png'><img src='${C}/inner.png'>"></iframe>`,
  "an iframe of the page's text, with a meta of its own": (C) => `${meta('origin')}<iframe srcdoc="<meta name=referrer content=no-referrer><img src='/inner.png'>"></iframe><img src="/outer.png">`,
  ...Object.fromEntries(
    Object.entries({
      'a link': (C) => link(`href="${C}/next.html"`),
      'a link of the same site': () => link('href="/next.html"'),
      ...Object.fromEntries([...POLICIES, 'nonsense'].map((p) => [`a link, "${p}"`, (C) => link(`href="${C}/next.html" referrerpolicy="${p}"`)])),
      'an area, "no-referrer"': (C) => link(`href="${C}/next.html" referrerpolicy=no-referrer`, 'area'),
      'an area, rel=noreferrer': (C) => link(`href="${C}/next.html" rel=noreferrer`, 'area'),
      'a link, rel=noreferrer': () => link('href="/next.html" rel=noreferrer'),
      'a link, rel=noreferrer and a policy that says more': () => link('href="/next.html" rel="nofollow NoReferrer" referrerpolicy=unsafe-url'),
      'a link, rel=noopener': () => link('href="/next.html" rel=noopener'),
      'a link of a page that says less': (C) => meta('no-referrer') + link(`href="${C}/next.html"`),
      'a link that says more than its page': (C) => meta('no-referrer') + link(`href="${C}/next.html" referrerpolicy=unsafe-url`),
      'a link, sent on with "no-referrer"': (C) => link(`href="${to(`${C}/next.html`, 'no-referrer')}"`),
      'a link, sent on with "unsafe-url"': (C) => link(`href="${to(`${C}/next.html`, 'unsafe-url')}"`),
      'location, of a page that says less': (C) => meta('no-referrer') + after(200, `location.href='${C}/next.html'`),
      'a form': (C) => `<form id=f action="${C}/next.html"></form>${after(200, 'f.submit()')}`,
      'a form that posts': () => `<form id=f method=post action="/next.html"></form>${after(200, 'f.submit()')}`,
      'a form that posts to another site': (C) => `<form id=f method=post action="${C}/next.html"></form>${after(200, 'f.submit()')}`,
      ...Object.fromEntries(['no-referrer', 'same-origin', 'origin'].flatMap((p) => [[`a form that posts, of a page of "${p}"`, () => `${meta(p)}<form id=f method=post action="/next.html"></form>${after(200, 'f.submit()')}`],
        [`a form that posts to another site, of a page of "${p}"`, (C) => `${meta(p)}<form id=f method=post action="${C}/next.html"></form>${after(200, 'f.submit()')}`]])),
      'location.reload(), of a page that says less': () => meta('origin') + after(200, "if(sessionStorage.seen)location.href='/next.html';else{sessionStorage.seen=1;location.reload()}"),
      'location.replace(), of a page that says less': (C) => meta('no-referrer') + after(200, `location.replace('${C}/next.html')`),
      'a form of a page that says less': (C) => `${meta('no-referrer')}<form id=f action="${C}/next.html"></form>${after(200, 'f.submit()')}`,
      'a form, "no-referrer"': () => `<form id=f referrerpolicy=no-referrer action="/next.html"></form>${after(200, 'f.requestSubmit()')}`,
      ...Object.fromEntries(['no-referrer', 'unsafe-url'].flatMap((p) => [['here', 'here'], ['here', 'there'], ['there', 'here'], ['there', 'there']].map(([first, then]) => [`a form that posts ${first}, sent on ${then} with "${p}"`,
        (C, own) => `<form id=f method=post action="${first === 'here' ? '' : C}${to(`${then === 'here' ? own : C}/next.html`, p)}&status=307"></form>${after(200, 'f.submit()')}`]))),
      'a form that posts to another site, rel=noreferrer': (C) => `<form id=f method=post rel=noreferrer action="${C}/next.html"></form>${after(200, 'f.requestSubmit()')}`,
      ...Object.fromEntries(['', 'no-referrer', 'unsafe-url'].map((p) => [`an iframe sent elsewhere by its page, of "${p}"`, (C) => meta(p) + framed('', `f.location.href='${C}/next.html'`)])),
      'an iframe of "no-referrer", sent elsewhere by its page': (C) => framed('referrerpolicy=no-referrer', `f.location.href='${C}/next.html'`),
      'an iframe of "no-referrer", its src written again': (C) => framed('referrerpolicy=no-referrer', `i.src='${C}/next.html'`),
      'an iframe, its src written again, of a page that says less': (C) => meta('no-referrer') + framed('', `i.src='${C}/next.html'`),
      'a link aimed at an iframe, that says more than its page': (C) => meta('no-referrer') + framed('', `go.href='${C}/next.html';go.target='f';go.referrerPolicy='unsafe-url';go.click()`),
      'a link aimed at an iframe that says none': (C) => framed('referrerpolicy=no-referrer', `go.href='${C}/next.html';go.target='f';go.click()`),
      'a link aimed at an iframe, rel=noreferrer': () => framed('', "go.href='/next.html';go.target='f';go.rel='noreferrer';go.click()"),
      ...Object.fromEntries(Object.keys(ACTS).flatMap((act) => [['no-referrer', 'unsafe-url'], ['unsafe-url', 'no-referrer'], ['unsafe-url', '']].map(([page, say]) => [`an iframe's page of "${say}" in one of "${page}": ${act}`, () => `${meta(page)}<iframe src="${goer(act, say)}"></iframe>`]))),
      "an iframe's page, whose answer says none: location": () => `<iframe src="${goer('location', '', 'no-referrer')}"></iframe>`,
      "an iframe's page, whose answer says none: top": () => `<iframe src="${goer('top', '', 'no-referrer')}"></iframe>`,
      "an iframe of the page's text, of a page of \"origin\": location": (C) => `${meta('origin')}<iframe srcdoc="${after(100, `location.href='${C}/next.html'`)}"></iframe>`,
      "an iframe of the page's text, with a meta of its own: location": () => `${meta('origin')}<iframe srcdoc="${meta('no-referrer').replaceAll('"', '')}${after(100, "location.href='/next.html'")}"></iframe>`,
      'a form, rel=noreferrer': () => `<form id=f rel=noreferrer action="/next.html"></form>${after(200, 'f.requestSubmit()')}`,
    }).map(([name, page]) => [name, (C, own) => ({ goes: true, page: page(C, own) })]),
  ),
};

const TYPES = { png: 'image/png', js: 'text/javascript', css: 'text/css', html: 'text/html', txt: 'text/plain' };
/** What the file at `name` holds. */
function body(name, C) {
  if (name.endsWith('.png')) return PNG;
  if (name === 'importer.js') return "import '/imported.js'";
  if (name === 'worker.js') return "importScripts('/worker-script.js');fetch('/worker-fetch.txt')";
  if (name.startsWith('worker-') && name !== 'worker-script.js') return `fetch('${C}/${name}.txt')`;
  if (name.startsWith('files')) return `@import "/imported${name.includes('there') ? '-there' : ''}.css";.${name.includes('there') ? 'b' : 'a'}{height:9px;background:url(${name.includes('there') ? '/there.png' : `${C}/here.png`}),url(/same${name.includes('there') ? '-there' : ''}.png)}`;
  if (name.startsWith('inside')) return `<!doctype html><img src="${C}/${name}.png"><script>fetch('/${name}.txt');fetch('${C}/${name}-there.txt')</script>`;
  if (name === 'next.html') return "<!doctype html><script>fetch('/said',{method:'POST',body:JSON.stringify(document.referrer)})</script>";
  return '';
}

const listen = (server, host) => new Promise((resolve) => server.listen(0, host, () => resolve(`http://${host === '127.0.0.1' ? host : 'localhost'}:${server.address().port}`)));

/** The servers of the case `name`: { url (its page's), row(): its line of chromium.txt, once the page has asked for it all }. */
async function serve(name) {
  const heard = {};
  let own = '';
  let other = '';
  let said;
  const end = new Promise((resolve) => (said = resolve));
  const whole = () => `${own}/in/page?whole`;
  const from = (referer) => (referer === undefined ? 'nobody' : referer === whole() ? 'the page' : referer.replaceAll(own, 'OWN').replaceAll(other, 'OTHER'));
  const answer = (req, res) => {
    const { pathname, searchParams } = new URL(req.url, 'http://x'); // NOSONAR: the base only lets URL parse a path
    const there = req.headers.host === other.slice(7);
    if (pathname === '/said') {
      let text = '';
      req.on('data', (d) => (text += d));
      req.on('end', () => (res.end('ok'), said(JSON.parse(text))));
      return;
    }
    if (pathname === '/in/page') {
      const page = CASES[name](other, own);
      const { headers = {}, goes } = page;
      res.writeHead(200, { 'Content-Type': 'text/html', ...headers });
      const over = goes ? '' : "<script>addEventListener('load',()=>setTimeout(()=>fetch('/said',{method:'POST',body:'null'}),900))</script>";
      return res.end(`<!doctype html><meta charset=utf-8><link rel=icon href="data:,">${over}${page.page || page}`);
    }
    if (pathname === '/favicon.ico') return res.writeHead(404).end();
    // (An `Origin` says where the page is from too.)
    (heard[`${there ? 'OTHER' : 'OWN'}${pathname}`] ||= []).push(from(req.headers.referer) + (req.headers.origin ? `, origin ${from(req.headers.origin)}` : ''));
    const policy = searchParams.get('policy');
    const headers = { 'Access-Control-Allow-Origin': '*', ...(policy === null ? {} : { 'Referrer-Policy': policy }) };
    if (pathname === '/to') return res.writeHead(Number(searchParams.get('status') || 302), { ...headers, Location: searchParams.get('at') }).end();
    res.writeHead(200, { ...headers, 'Content-Type': TYPES[pathname.split('.').pop()] || 'text/plain' });
    return res.end(pathname === '/goer.html' ? `<!doctype html>${meta(searchParams.get('say'))}<body>${after(100, ACTS[searchParams.get('act')](other))}` : body(pathname.slice(1), other));
  };
  const [pages, others] = [http.createServer(answer), http.createServer(answer)];
  other = await listen(others, '127.0.0.1');
  own = await listen(pages, 'localhost');
  const row = async (most = 20000) => {
    const told = await Promise.race([end, new Promise((resolve) => setTimeout(resolve, most, undefined))]);
    for (const server of [pages, others]) (server.closeAllConnections(), server.close());
    // (Each file's in the order they were asked for, the files by name: nothing orders one file's request and another's.)
    const all = Object.keys(heard).sort().map((path) => `${path} ${heard[path].join(' + ')}`).join('; ');
    return `${name} | ${all || 'nothing asked'}${told === undefined ? ' | it did not end' : typeof told === 'string' ? ` | document.referrer ${from(told || undefined)}` : ''}`;
  };
  return { url: whole(), row };
}

module.exports = { CASES, serve };
