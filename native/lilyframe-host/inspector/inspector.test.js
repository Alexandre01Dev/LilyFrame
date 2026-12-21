// The inspector's UI (inspector.js) under Node, on a page made up around it: each run loads the UI in a context of its
// own, answers its requests as a host of a given kind would (a page, a bundle, an application's embedded document) and
// reads what the side panes say. Run by inspect_panels_tests.rs (`node inspector.test.js`); prints "inspector.js: all
// passed" and exits 0 when everything holds.
'use strict';
const assert = require('assert');
const fs = require('fs');
const path = require('path');
const vm = require('vm');

const source = fs.readFileSync(path.join(__dirname, 'inspector.js'), 'utf8');

// An element: what the UI reads and calls on one, and nothing else. `querySelector` gives the same element for the
// same selector, so a pane the UI drew into can be read back by its selector.
function makeElement(name, find) {
  return {
    name, innerHTML: '', textContent: '', className: '', id: '', value: '', title: '', disabled: false, hidden: false,
    style: {}, dataset: {}, children: [], childNodes: [],
    classList: { add() {}, remove() {}, toggle() { return false; }, contains() { return false; } },
    addEventListener() {}, removeEventListener() {}, appendChild(c) { return c; }, insertBefore(c) { return c; },
    removeChild(c) { return c; }, remove() {}, append() {}, prepend() {}, replaceChildren() {},
    setAttribute() {}, getAttribute() { return null; }, removeAttribute() {}, hasAttribute() { return false; },
    querySelector: (sel) => find(`${name} ${sel}`), querySelectorAll: () => [],
    closest: () => null, contains: () => false, matches: () => false,
    focus() {}, blur() {}, scrollIntoView() {}, scrollTo() {}, click() {}, select() {}, setSelectionRange() {},
    getBoundingClientRect: () => ({ x: 0, y: 0, left: 0, top: 0, right: 0, bottom: 0, width: 0, height: 0 }),
    offsetWidth: 0, offsetHeight: 0, offsetLeft: 0, offsetTop: 0, clientWidth: 0, clientHeight: 0,
    scrollWidth: 0, scrollHeight: 0, scrollTop: 0, scrollLeft: 0,
    parentElement: null, parentNode: null, firstChild: null, lastChild: null, firstElementChild: null,
    nextSibling: null, previousSibling: null,
  };
}

// A context of its own for one run (the UI defines its globals once), with a document of made-up elements.
function makeContext() {
  const elements = new Map();
  const find = (sel) => {
    if (!elements.has(sel)) elements.set(sel, makeElement(sel, find));
    return elements.get(sel);
  };
  const later = (f, ms) => { const t = setTimeout(f, ms); t.unref(); return t; };
  const document = {
    title: '', activeElement: null,
    querySelector: find, querySelectorAll: () => [], getElementById: (id) => find(`#${id}`),
    createElement: (tag) => makeElement(`<${tag}>`, find),
    addEventListener() {}, removeEventListener() {},
  };
  document.body = find('body');
  document.documentElement = find('html');
  const context = {
    document, console, elements,
    window: {
      addEventListener() {}, removeEventListener() {}, innerWidth: 460, innerHeight: 720, devicePixelRatio: 2,
      matchMedia: () => ({ matches: false, addEventListener() {}, removeEventListener() {} }),
    },
    navigator: { platform: 'MacIntel', userAgent: 'test' },
    localStorage: { getItem: () => null, setItem() {}, removeItem() {} },
    performance: { now: () => 0 },
    getComputedStyle: () => ({ getPropertyValue: () => '' }),
    ResizeObserver: class { observe() {} unobserve() {} disconnect() {} },
    MutationObserver: class { observe() {} disconnect() {} },
    setTimeout: later, clearTimeout, setInterval: () => 0, clearInterval() {},
    requestAnimationFrame: (f) => later(f, 0), cancelAnimationFrame: clearTimeout,
    queueMicrotask,
  };
  return vm.createContext(context);
}

// Rows of the tree as hosts send them.
const row = (node, tag, label, children) => ({ node, tag, kind: 'element', attrs: label ? [['label', label]] : [], children, shown: true });

// A host of a kind: its hello, its tree (a root, a window, a button) and what it says of the button.
const HOSTS = {
  // A page: a button with no rule of its own still has the Styles pane's rules editor.
  page: {
    hello: { kind: 'page', features: ['tree', 'overlay', 'pick', 'describe', 'paint', 'rules', 'edit', 'prefs'] },
    describe: { node: 'n2', tag: 'button', label: 'Apply', rules: [], computed: {}, inline: [], classes: [], editable: true },
  },
  // A bundle (the core, read-only): its nodes carry no tag.
  bundle: {
    hello: { kind: 'core', document: false, features: ['tree', 'overlay', 'pick', 'describe', 'paint', 'prefs'] },
    describe: { node: 'n2', label: 'Apply', rules: [], computed: {}, editable: false },
  },
  // An application's document (inspect_document.rs): the core, its nodes tagged with their role.
  document: {
    hello: { kind: 'core', document: true, features: ['tree', 'overlay', 'pick', 'describe', 'paint', 'stats', 'prefs', 'query', 'performance'] },
    describe: { node: 'n2', label: 'Apply', tag: 'button', rules: [], computed: { width: '160px' }, editable: false },
  },
};

function answer(host, tab, r) {
  switch (r.op) {
    case 'hello':
      return Object.assign({ host: 'test', title: 'Test', url: 'test://', changes: [], selected: 'n2', agents: 0, prefs: tab ? { tab } : {} }, host.hello);
    case 'tree.root':
      return { node: 'n0', children: [row('n1', 'window', 'Window', 1)] };
    case 'tree.children':
      return r.node === 'n1' ? [row('n2', 'button', 'Apply', 0)] : [];
    case 'tree.path':
    case 'node.path':
      return ['n0', 'n1', 'n2'];
    case 'node.describe':
      return host.describe;
    default:
      return {};
  }
}

// The UI loaded for a host of this kind, its requests answered until it has nothing more to ask, then the pane `tab`
// read back.
async function paneOf(kind, tab) {
  const host = HOSTS[kind];
  const context = makeContext();
  vm.runInContext(source, context, { filename: 'inspector.js' });
  const asked = [];
  for (let round = 0; round < 40; round++) {
    await new Promise((resolve) => setImmediate(resolve));
    const text = context.__lilyInspectorOutbox();
    if (!text) continue;
    const answers = JSON.parse(text).map((r) => {
      asked.push(r.op);
      return { id: r.id, result: answer(host, tab, r) };
    });
    context.__lilyInspectorReceive(JSON.stringify(answers));
  }
  assert.ok(asked.includes('node.describe'), `${kind}: the selection was described (${asked.join(', ')})`);
  return context.elements.get(`.pane[data-pane="${tab}"]`).innerHTML;
}

(async () => {
  // Styles: a document's nodes are tagged with their role, yet it keeps no style sheets (was: an empty rules editor).
  const docStyles = await paneOf('document', 'styles');
  assert.ok(docStyles.includes('A document keeps no style sheets: see Computed and Layout.'), docStyles);
  assert.ok(!docStyles.includes('Filter properties'), `no rules editor for a document: ${docStyles}`);
  // A bundle says the same of itself; a page's button has its rules editor.
  const bundleStyles = await paneOf('bundle', 'styles');
  assert.ok(bundleStyles.includes('A bundle keeps no style sheets: see Computed and Layout.'), bundleStyles);
  const pageStyles = await paneOf('page', 'styles');
  assert.ok(pageStyles.includes('Filter properties'), pageStyles);
  assert.ok(!pageStyles.includes('no style sheets'), pageStyles);

  // Paint, before a pixel is picked: the document's pixels, the page's (was: "the page" for a document too).
  const docPaint = await paneOf('document', 'paint');
  assert.ok(docPaint.includes('Pick a pixel of the document:'), docPaint);
  const pagePaint = await paneOf('page', 'paint');
  assert.ok(pagePaint.includes('Pick a pixel of the page:'), pagePaint);

  // The window's pages: a list as soon as there are two, its current one chosen; choosing another asks for it.
  const context = makeContext();
  const pageChange = [];
  context.document.querySelector('#page').addEventListener = (type, f) => { if (type === 'change') pageChange.push(f); };
  vm.runInContext(source, context, { filename: 'inspector.js' });
  const list = context.document.querySelector('#page');
  const options = [];
  list.appendChild = (o) => { options.push([o.value, o.textContent]); return o; };
  const say = (pages, current) => context.__lilyInspectorReceive(JSON.stringify([{ event: 'pages', pages, current, waiting: true }]));
  say([{ id: 3, title: 'Un', url: 'http://un/' }], 3);
  assert.strictEqual(context.elements.get('#page-bar').style.display, 'none');
  options.length = 0;
  say([{ id: 3, title: 'Un', url: 'http://un/' }, { id: 4, title: '', url: 'http://deux/' }], 4);
  assert.strictEqual(context.elements.get('#page-bar').style.display, '');
  assert.deepStrictEqual(options, [['3', 'Un'], ['4', 'http://deux/']]);
  assert.strictEqual(list.value, '4');
  context.__lilyInspectorOutbox();
  list.value = '3';
  for (const f of pageChange) f({ target: list });
  await new Promise((resolve) => setImmediate(resolve));
  const chosen = JSON.parse(context.__lilyInspectorOutbox() || '[]').filter((r) => r.op === 'page.select');
  assert.deepStrictEqual(chosen.map((r) => r.page), [3]);

  console.log('inspector.js: all passed');
  process.exit(0);
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
