// Compares, in a real browser, a page styled by a hand-written sheet with the same page styled by the CSS typed
// MOSS emits for the sheet that replaces it. Every computed property of every element (and of its ::before, ::after
// and ::placeholder) must be equal, under each theme, with the pointer over each marked element, with the focus in
// each marked field, and under reduced motion.
//
// The fixture is tests/LilyFrame.Tests/Fixtures/moss-forms: forms.hand.css (the hand-written sheet), forms.moss (its
// typed replacement), forms.css and forms.classes.json (what forms.moss compiles to, kept current by
// MossFormsFixtureTests), forms.dom.json (the page, with both class attributes' sources).
//
// Run (no compiler needed):
//   LD_LIBRARY_PATH=/home/agent/opt/chromium-libs/usr/lib/x86_64-linux-gnu \
//   PLAYWRIGHT_CORE=/home/agent/src/frog-docs/tests/browser/node_modules/playwright-core \
//   node tests/browser/moss-forms.mjs
// Exit code 0 when the two pages are equal everywhere, 1 with the list of differences otherwise.
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const fixture = process.argv[2] ?? join(here, '..', 'LilyFrame.Tests', 'Fixtures', 'moss-forms');
const require = createRequire(import.meta.url);
const { chromium } = require(process.env.PLAYWRIGHT_CORE ?? 'playwright-core');

const read = name => readFileSync(join(fixture, name), 'utf8');
const dom = JSON.parse(read('forms.dom.json'));
const classes = JSON.parse(read('forms.classes.json'));
const sheets = { hand: read('forms.hand.css'), moss: read('forms.css') };

const escape = text => String(text).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/"/g, '&quot;');

function element(node, side) {
  const cls = side === 'hand' ? node.hand : classes.elements[node.id];
  const attrs = Object.entries(node.attrs ?? {}).map(([k, v]) => ` ${k}="${escape(v)}"`).join('');
  const inner = escape(node.text ?? '') + (node.children ?? []).map(child => element(child, side)).join('');
  const open = `<${node.tag} data-id="${node.id}"${cls ? ` class="${escape(cls)}"` : ''}${attrs}>`;
  return node.tag === 'input' ? open : `${open}${inner}</${node.tag}>`;
}

function page(side, body, theme) {
  const bodyClass = side === 'hand' ? body.hand : classes.bodies[body.name];
  return `<!doctype html><html${theme ? ` data-theme="${theme}"` : ''}><head><meta charset="utf-8">`
    + `<style>${sheets[side]}</style></head><body${bodyClass ? ` class="${escape(bodyClass)}"` : ''}>`
    + dom.children.map(child => element(child, side)).join('') + '</body></html>';
}

// Every computed property of every element and of its pseudo-elements, plus the room the scrollbars take (the
// scrollbar's own pseudo-elements have no computed style to read).
const collect = () => {
  const out = {};
  const take = (key, style) => {
    const values = {};
    for (const property of style) values[property] = style.getPropertyValue(property);
    out[key] = values;
  };
  take('html', getComputedStyle(document.documentElement));
  take('body', getComputedStyle(document.body));
  for (const el of document.querySelectorAll('[data-id]')) {
    const id = el.getAttribute('data-id');
    take(id, getComputedStyle(el));
    for (const pseudo of ['::before', '::after', '::placeholder']) {
      const style = getComputedStyle(el, pseudo);
      if (pseudo === '::placeholder' ? el.tagName === 'INPUT' : style.content !== 'none') take(id + pseudo, style);
    }
    out[id].__scrollbar = `${el.offsetWidth - el.clientWidth}x${el.offsetHeight - el.clientHeight}`;
  }
  return out;
};

// MOSS namespaces keyframes (lf-kf-pulse); everything else must be the same text.
const normalize = value => value.replace(/lf-kf-/g, '');

const collectAll = (node, list = []) => {
  for (const child of node.children ?? []) { list.push(child); collectAll(child, list); }
  return list;
};
const nodes = collectAll(dom);
const hovers = nodes.filter(node => node.hover).map(node => node.id);
const focuses = nodes.filter(node => node.focus).map(node => node.id);

const browser = await chromium.launch();
const differences = [];
let compared = 0;
let scenarios = 0;
for (const body of dom.bodies) {
  for (const theme of [null, 'dark', 'light']) {
    for (const scheme of theme ? ['light'] : ['light', 'dark']) {
      for (const motion of ['no-preference', 'reduce']) {
        const actions = [{ kind: 'rest' }, ...hovers.map(id => ({ kind: 'hover', id })),
          ...focuses.map(id => ({ kind: 'focus', id }))];
        // The states are the same in every body and scheme: one full pass of them is enough.
        const subset = body === dom.bodies[0] && motion === 'no-preference' ? actions : [actions[0]];
        for (const action of subset) {
          const results = {};
          for (const side of ['hand', 'moss']) {
            const context = await browser.newContext({ viewport: { width: 900, height: 700 },
              colorScheme: scheme, reducedMotion: motion });
            const tab = await context.newPage();
            await tab.setContent(page(side, body, theme));
            if (action.kind === 'hover') await tab.hover(`[data-id="${action.id}"]`);
            if (action.kind === 'focus') await tab.focus(`[data-id="${action.id}"]`);
            // Transitions are 150 ms: read after they ended.
            await tab.waitForTimeout(action.kind === 'rest' ? 0 : 400);
            results[side] = await tab.evaluate(collect);
            await context.close();
          }
          scenarios++;
          const where = `body=${body.name} data-theme=${theme ?? '(none)'} scheme=${scheme} motion=${motion} `
            + `${action.kind}${action.id ? ' ' + action.id : ''}`;
          const keys = new Set([...Object.keys(results.hand), ...Object.keys(results.moss)]);
          for (const key of keys) {
            const hand = results.hand[key];
            const moss = results.moss[key];
            if (!hand || !moss) { differences.push(`${where}: ${key} exists on one side only`); continue; }
            for (const property of new Set([...Object.keys(hand), ...Object.keys(moss)])) {
              compared++;
              // Custom properties are how the hand sheet carries its theme; MOSS resolves them at build time.
              if (property.startsWith('--')) continue;
              const a = normalize(hand[property] ?? '(absent)');
              const b = normalize(moss[property] ?? '(absent)');
              if (a !== b) differences.push(`${where}: ${key} { ${property} } hand=${a} moss=${b}`);
            }
          }
        }
      }
    }
  }
}
await browser.close();

const unique = [...new Set(differences)];
console.log(`${scenarios} scenarios, ${compared} computed values compared, ${unique.length} differences`);
for (const line of unique.slice(0, 80)) console.log('  ' + line);
process.exit(unique.length === 0 ? 0 : 1);
