// The memory's part of the page: what memory.py measured (memory-data.js, window.MEMORY).
(() => {
'use strict';
const M = window.MEMORY; if (!M) return;
const zone = document.createElement('section'); zone.id = 'memory'; document.body.append(zone);
const say = (b) => (b === null || b === undefined ? '—' : b.toLocaleString('en'));
const table = (title, head, rows, most) => {
  const box = document.createElement('div'); box.innerHTML = `<h3>${title}</h3><table class="g-table p-table"><thead><tr>${head.map((h) => `<th>${h}</th>`).join('')}</tr></thead><tbody></tbody></table>`;
  const body = box.querySelector('tbody');
  for (const [name, bytes, value] of rows) {
    const tr = document.createElement('tr'); tr.dataset.p = name; const cell = (t) => { const td = document.createElement('td'); td.textContent = t; tr.append(td); return td; };
    cell(name); const bar = cell(''); bar.innerHTML = `<span class="g-barre" style="display:inline-block;width:160px;height:7px;border-radius:4px;background:var(--rien);overflow:hidden"><u style="display:block;height:100%;background:var(--bon);width:${Math.max(0, Math.min(100, (bytes || 0) / most * 100))}%"></u></span>`;
    cell(say(bytes)); if (value !== undefined) cell(value); body.append(tr);
  }
  zone.append(box); return body;
};
const sorted = (o) => Object.entries(o || {}).sort((a, b) => (b[1] || 0) - (a[1] || 0));
zone.innerHTML = `<h2>Memory<small>${M.when} — ${say(M.boxes)} boxes</small></h2><p class="p-note">What the engine itself holds, counted to the byte by the engine (not estimated from the process): a page of ${say(M.boxes)} boxes with the thing, less the same page without. Neither the scripts' engine nor the graphics card is in it. An empty page: ${(M.page / 1048576).toFixed(2)} MB; an empty box with its place in the layout: ${say(M.box)} bytes just after loading, less than half of that once the page is at rest.</p>`;
const elements = sorted(M.elements), effects = sorted(M.effects), props = Object.entries(M.properties || {}).map(([n, [v, b]]) => [n, b, v]).sort((a, b) => (b[1] || 0) - (a[1] || 0));
table('Elements', ['element, in a box', '', 'bytes'], elements, elements.length ? elements[0][1] : 1);
table('Effects', ['effect', '', 'bytes a box'], effects, effects.length ? effects[0][1] : 1);
if (props.length) {
  const find = document.createElement('p'); find.className = 'g-outils'; find.innerHTML = '<input type="search" placeholder="filter: a property">';
  const body = table('Properties', ['property', '', 'bytes a box', 'value'], props, props[0][1] || 1); body.closest('div').querySelector('h3').after(find);
  find.firstChild.addEventListener('input', (e) => { for (const row of body.children) row.hidden = !row.dataset.p.includes(e.target.value.trim()); });
}
})();
