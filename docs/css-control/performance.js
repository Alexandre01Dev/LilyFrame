// What each property costs: the same page with it and without it, in time by element.
// - Style and layout: a rule for 300 boxes is put, then taken away, their last computed style and the page's height asked each
//   time. The time of the property's rule less that of a rule that says nothing (`--y`), by box. Every property of Edge, with the value the
//   generator found for it.
// - Drawing: 448 boxes of 36 px, moved by one pixel at each frame, for 1.5 s; the heavy effects in several sizes. A page sees
//   only how far apart its frames are: what they took of the processor, of the memory and of the graphics card is read from
//   outside, by performance.py, which the page tells when each effect starts and ends (`mark`).
// What performance.py measured is in perf-data.js (window.PERF); `#perf` measures here, now.
(() => {
'use strict';
// (`quick`: a first look in five minutes, each effect once and for a second.)
const quick = /quick/.test(location.hash);
const wait = (ms) => new Promise((r) => setTimeout(r, ms)), frame = () => new Promise((r) => requestAnimationFrame(r));
const median = (list) => { const s = [...list].sort((a, b) => a - b); return s.length ? s[s.length >> 1] : 0; };
const round = (n, k = 100) => Math.round(n * k) / k;

const EFFECTS = [
  ['nothing', ''], ['background-color', 'background:teal'], ['border', 'border:4px solid teal'], ['border-radius', 'background:teal;border-radius:12px'], ['border-radius 50 %', 'background:teal;border-radius:50%'], ['radius and overflow: hidden', 'background:teal;border-radius:12px;overflow:hidden', '<p style="background:gold;height:80px;margin:0">x</p>'], ['overflow: hidden', 'background:teal;overflow:hidden', '<p style="background:gold;height:80px;margin:0">x</p>'],
  ['box-shadow, sharp', 'background:teal;box-shadow:4px 4px #888'], ['box-shadow, 8 px', 'background:teal;box-shadow:0 2px 8px #888'], ['box-shadow, 40 px', 'background:teal;box-shadow:0 4px 40px #888'], ['box-shadow, 3 of them', 'background:teal;box-shadow:0 1px 2px #888,0 4px 8px #888,0 8px 24px #888'], ['box-shadow, inset', 'background:teal;box-shadow:inset 0 0 12px #000'],
  ['text', '', 'Text here'], ['text-shadow, sharp', 'text-shadow:1px 1px #888', 'Text here'], ['text-shadow, 6 px', 'text-shadow:0 0 6px #888', 'Text here'], ['-webkit-text-stroke', '-webkit-text-stroke:1px teal', 'Text here'], ['background-clip: text', 'background:linear-gradient(teal,gold);-webkit-background-clip:text;color:transparent', 'Text here'],
  ['linear-gradient', 'background:linear-gradient(teal,gold)'], ['linear-gradient, 6 stops', 'background:linear-gradient(45deg,red,gold 20%,green 40%,teal 60%,blue 80%,violet)'], ['radial-gradient', 'background:radial-gradient(circle,teal,gold)'], ['conic-gradient', 'background:conic-gradient(teal,gold,teal)'], ['4 backgrounds', 'background:linear-gradient(teal,transparent),linear-gradient(90deg,gold,transparent),linear-gradient(45deg,red,transparent),#eee'],
  ['opacity', 'background:teal;opacity:.5'], ['opacity with children', 'background:teal;opacity:.5', '<p style="background:gold;margin:4px;height:20px">x</p><p style="background:red;margin:4px;height:20px">y</p>'], ['mix-blend-mode', 'background:teal;mix-blend-mode:multiply'], ['isolation', 'background:teal;isolation:isolate'],
  ['filter: blur(2px)', 'background:teal;filter:blur(2px)'], ['filter: blur(12px)', 'background:teal;filter:blur(12px)'], ['filter: drop-shadow', 'background:teal;filter:drop-shadow(0 2px 6px #888)'], ['filter: grayscale', 'background:teal;filter:grayscale(1)'], ['filter: 3 of them', 'background:teal;filter:brightness(1.2) contrast(1.1) saturate(2)'],
  ['backdrop-filter: blur(4px)', 'background:#fff8;backdrop-filter:blur(4px)'], ['backdrop-filter: blur(20px)', 'background:#fff8;backdrop-filter:blur(20px)'],
  ['mask-image, gradient', 'background:teal;mask-image:linear-gradient(#000,transparent)'], ['mask-image, 2 of them', 'background:teal;mask:linear-gradient(#000,#000) content-box,linear-gradient(#000,transparent);padding:6px;mask-composite:exclude'], ['clip-path: circle', 'background:teal;clip-path:circle(40%)'], ['clip-path: polygon', 'background:teal;clip-path:polygon(50% 0,100% 50%,50% 100%,0 50%)'], ['clip-path: path', 'background:teal;clip-path:path("M0 30 C0 0 60 0 60 30 C60 60 0 60 0 30")'],
  ['transform: translate', 'background:teal;transform:translate(3px,2px)'], ['transform: rotate', 'background:teal;transform:rotate(20deg)'], ['transform: 3D', 'background:teal;transform:perspective(200px) rotateY(40deg)'], ['transform-style: preserve-3d', 'transform:perspective(200px) rotateY(40deg);transform-style:preserve-3d', '<p style="background:teal;margin:0;height:50px;transform:translateZ(10px)">x</p>'], ['will-change', 'background:teal;will-change:transform'],
  ['border-image', 'border:8px solid;border-image:linear-gradient(teal,gold) 8'], ['border, dashed', 'border:3px dashed teal'], ['border, dotted', 'border:3px dotted teal'], ['border, 4 colors', 'border:6px solid;border-color:red gold green teal'], ['outline', 'background:teal;outline:3px solid gold'], ['svg inside', '', '<svg width="50" height="50"><circle cx="25" cy="25" r="20" fill="teal"/></svg>'], ['position: sticky', 'background:teal;position:sticky;top:0'], ['columns', 'columns:2;font-size:8px', 'a b c d e f g h i j'], ['grid in it', 'display:grid;grid-template-columns:1fr 1fr', '<i>a</i><i>b</i><i>c</i><i>d</i>'], ['flex in it', 'display:flex;flex-wrap:wrap', '<i>a</i><i>b</i><i>c</i><i>d</i>'], ['container-type', 'background:teal;container-type:size'], ['content-visibility: auto', 'background:teal;content-visibility:auto', 'x'],
];

// ---- Style and layout. ----
async function styleAndLayout(told, only) {
  const N = 300, REF = window.EDGE_GEN, stage = document.createElement('div'); stage.style.cssText = 'position:absolute;left:-9000px;top:0;width:800px;font:14px "Segoe UI"';
  stage.innerHTML = '<div class="p-x">text</div>'.repeat(N); const last = stage.lastChild, sheet = document.createElement('style'); document.head.append(sheet); document.body.append(stage);
  // (A page's clock counts by a millisecond: the rule is put and taken away as many times as fills several of them.)
  let turn = 0; const put = (rule) => { sheet.textContent = `.p-x{${rule}}`; getComputedStyle(last).color; stage.offsetHeight; };
  const cost = (rule) => { let n = 0; const t = performance.now(); let now; do { put(rule); put(`--z:${++turn}`); n++; now = performance.now(); } while (now - t < LONG || n < 2); return (now - t) / n; };
  const LONG = quick ? 24 : 40, bare = () => cost(`--y:${++turn}`); bare(); bare();
  // (Aliases left out: a prefixed name is its property.)
  const names = Object.keys(REF.props).filter((p) => REF.props[p][1] && (!p.startsWith('-webkit-') || !REF.props[p.slice(8)]) && (!only || only.includes(p))), out = {}; let base = [bare(), bare(), bare()];
  for (const [k, p] of names.entries()) {
    if (k % 4 === 3) { base.push(bare()); base = base.slice(-3); }
    const own = Array.from({ length: quick ? 1 : 3 }, () => cost(`${p}:${REF.props[p][1]}`)), whole = median(own), none = median(base);
    out[p] = { value: REF.props[p][1], us: round((whole - none) / N * 1000), ms: round(whole), spread: round((Math.max(...own, ...base) - Math.min(...own, ...base) - Math.abs(whole - none)) / N * 1000) };
    if (k % 20 === 19) { told(`style and layout: ${k + 1} / ${names.length}`); await frame(); }
  }
  const blank = median(base); sheet.remove(); stage.remove(); return { boxes: N, blank: round(blank), props: out };
}

// ---- Drawing. ----
// (Nobody listens where the page is only looked at.)
const mark = (when, name) => (window.PERF_POST ? fetch(`/mark?when=${when}&name=${encodeURIComponent(name)}`).then((r) => r.text()) : Promise.resolve());
async function drawing(told, which) {
  const N = 448, LASTS = quick ? 1000 : 1500, stage = document.createElement('div'); stage.id = 'p-scene'; document.body.append(stage); scrollTo(0, 0);
  const css = document.createElement('style'); css.textContent = '#p-scene{position:fixed;left:0;top:0;width:1140px;height:740px;background:#fff;z-index:9;overflow:hidden;font:10px "Segoe UI"}#p-scene>div>div{position:absolute;width:36px;height:36px;box-sizing:border-box}'; document.head.append(css); const out = [];
  for (const [name, style, inside = ''] of which) {
    // (Placed itself, or the boxes in it, placed too, would stay where they are and nothing would be drawn again.)
    stage.innerHTML = `<div style="position:absolute;left:0;top:0;width:1140px;height:740px">${Array.from({ length: N }, (_, k) => `<div style="left:${(k % 28) * 40 + 8}px;top:${Math.floor(k / 28) * 45 + 8}px;${style}">${inside}</div>`).join('')}</div>`; const moved = stage.firstChild;
    await wait(quick ? 250 : 350); await mark('start', name); const at = []; let before = await frame(); const first = before;
    for (let k = 0; before - first < LASTS; k++) { moved.style.left = `${k % 2}px`; const now = await frame(); at.push(now - before); before = now; }
    await mark('end', name); out.push({ name, frames: at.length, frame: round(median(at)), worst: round(Math.max(...at)) }); told(`drawing: ${name}`);
  }
  stage.remove(); css.remove(); return { boxes: N, effects: out };
}

window.measurePerformance = async (told = () => {}, parts = 'style draw', only = null) => { const out = { agent: navigator.userAgent, size: [innerWidth, innerHeight], ratio: devicePixelRatio }; if (parts.includes('style')) out.style = await styleAndLayout(told, only); if (parts.includes('draw')) out.draw = await drawing(told, only ? EFFECTS.filter(([n]) => only.includes(n)) : EFFECTS.flatMap((e, k) => (k % (quick ? 9 : 6) ? [e] : [EFFECTS[0], e]))); return out; };
// ---- The table: what was measured, the dearest first. ----
window.showPerformance = () => {
  const zone = document.getElementById('p-zone'), P = window.PERF; if (!zone) return; if (!P) { zone.innerHTML = '<h2>Performance</h2><p>Not measured yet (perf-data.js): run performance.py.</p>'; return; }
  const bar = (n, most, color) => `<span class="p-bar"><u style="width:${Math.max(0, Math.min(100, 100 * n / most))}%;background:${color}"></u></span>`, say = (n) => (n === null || n === undefined ? '—' : n);
  const effects = P.effects.slice().sort((a, b) => b.cost - a.cost), most = Math.max(...effects.map((e) => e.cost), 1), props = P.props.slice().sort((a, b) => b.here - a.here), top = Math.max(...props.map((p) => p.here)), more = P.edgeDraw ? '<th>Edge*: processor, µs a box</th><th>Edge*: graphics card, ms</th>' : '';
  zone.innerHTML = `<h2>Performance<small>${P.when} — ${P.machine}</small></h2><p class="p-note">${P.note}</p>${P.still ? `<h3>Drawing: ${P.boxes} boxes that move at each frame</h3><p class="p-note">${P.drawn.note}</p><table class="g-table p-table"><thead><tr><th>effect</th><th>graphics card, ms a frame</th><th>processor, ms a frame</th><th>ms between frames</th><th>memory, MB</th><th>graphics memory, MB</th></tr></thead><tbody>${P.drawn.rows.map((r) => `<tr><td>${r.name}</td><td>${r.gpu.join(' / ')}</td><td>${r.cpu.join(' / ')}</td><td>${r.ms.join(' / ')}</td><td>${r.ram}</td><td>${r.gmem}</td></tr>`).join('')}</tbody></table>` : ''}<h3>${P.still ? `The work of the page alone: ${P.boxes} boxes, the same picture at each frame` : `Effects: ${P.boxes} boxes drawn at each frame, in our engine`}; what each one adds</h3><table class="g-table p-table"><thead><tr><th>effect</th><th>ms a frame, processor and graphics card</th><th></th><th>processor, µs a box</th><th>of a core</th><th>graphics card, ms</th><th>memory, MB</th><th>graphics memory, MB</th><th>ms between frames</th>${more}</tr></thead><tbody>${effects.map((e) => `<tr><td>${e.name}</td><td>${bar(e.cost, most, e.flag ? 'var(--trou)' : 'var(--bon)')}</td><td>${say(e.cost)}</td><td>${say(e.cpu)}${e.noisy ? ' ±' : ''}</td><td>${say(e.core)} %</td><td>${say(e.gpu)}</td><td>${say(e.ram)}</td><td>${say(e.gmem)}</td><td>${say(e.ms)}</td>${P.edgeDraw ? `<td>${say(e.edge)}</td><td>${say(e.edgegpu)}</td>` : ''}</tr>`).join('')}</tbody></table>${P.edgeDraw ? '<p class="p-note">* Edge runs without a window here: a hint, not a comparison.</p>' : ''}<h3>Properties: style and layout of ${P.styleBoxes} boxes given a rule, here and in Edge</h3><p class="g-outils"><input id="p-filtre" type="search" placeholder="filter: a property"></p><table class="g-table p-table"><thead><tr><th>property</th><th></th><th>here, µs a box</th><th>Edge, µs a box</th><th>times Edge</th><th>memory, bytes a box</th><th>value</th></tr></thead><tbody id="p-props">${props.map((p) => `<tr data-p="${p.name}"><td>${p.name}</td><td>${bar(p.here, top, p.flag ? 'var(--trou)' : 'var(--bon)')}</td><td>${say(p.here)}${p.noisy ? ' ±' : ''}</td><td>${say(p.edge)}</td><td>${say(p.times)}</td><td>${say(p.bytes)}</td><td></td></tr>`).join('')}</tbody></table>`;
  props.forEach((p, k) => { document.getElementById('p-props').children[k].lastChild.textContent = p.value; });
  document.getElementById('p-filtre').addEventListener('input', (e) => { for (const row of document.getElementById('p-props').children) row.hidden = !row.dataset.p.includes(e.target.value.trim()); });
};
const asked = /#perf(?:=([\w ,-]+))?(?:;(.+))?/.exec(decodeURIComponent(location.hash));
if (asked) addEventListener('load', async () => { await wait(1500); const out = JSON.stringify(await window.measurePerformance((t) => { document.title = t; }, asked[1] || 'style draw', asked[2] ? asked[2].split('|') : null)); window.perf = out; document.title = 'done'; if (window.PERF_POST) fetch(window.PERF_POST, { method: 'POST', body: out }); });
})();
