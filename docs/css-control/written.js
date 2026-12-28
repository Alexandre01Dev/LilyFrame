// A style read back: what `style.getPropertyValue` and `style.cssText` say of each value of the generator once a script wrote
// it. The reference (edge-written.js, window.EDGE_WRITTEN) is what Edge says of the same values (reference.py).
(() => {
'use strict';
const { LOT, MOTS } = window.VALEURS, e = document.createElement('div');
const write = (p, v) => { e.style.cssText = ''; e.style.setProperty(p, v); return [e.style.getPropertyValue(p), e.style.cssText]; };
const valued = (p) => [...LOT, ...MOTS.filter((m) => !LOT.includes(m) && CSS.supports(p, m))];
window.genererEcrits = () => {
  const names = new Set(getComputedStyle(document.documentElement)), dashed = (n) => n.replace(/[A-Z]/g, (c) => '-' + c.toLowerCase()).replace(/^(webkit|moz|ms)-/, '-$1-');
  for (const k in document.body.style) if (typeof document.body.style[k] === 'string' && !/^(cssText|cssFloat)$/.test(k)) names.add(dashed(k));
  const texts = [], mots = {}, place = new Map(), id = (t) => { let n = place.get(t); if (n === undefined) { place.set(t, n = texts.length); texts.push(t); } return n.toString(36); }, props = {}; let count = 0;
  for (const p of [...names].sort()) {
    if (p === 'all' || p.startsWith('--') || !CSS.supports(p, 'initial')) continue;
    mots[p] = valued(p).slice(LOT.length).join(' ');
    // (Each value it takes: what is said of it, and of the whole style where that is not `property: value;`.)
    props[p] = valued(p).map((v) => { if (!CSS.supports(p, v)) return ''; const [said, whole] = write(p, v); count++; return id(said) + (whole === `${p}: ${said};` ? '' : `/${id(whole)}`); }).join(' ').replace(/ {2,}/g, (m) => `~${m.length - 1} `);
  }
  return { agent: navigator.userAgent, empreinte: LOT.length, cas: count, textes: texts, mots, props };
};
window.lancerEcrits = async () => {
  const REF = window.EDGE_WRITTEN || null, zone = document.getElementById('w-zone'); if (!REF) { zone.innerHTML = '<h2>A style read back</h2><p>The reference (edge-written.js) is missing: run reference.py.</p>'; window.ecrits = '{}'; return; }
  const only = /w:([\w-]+)/.exec(location.hash), total = { bon: 0, trou: 0 }, faux = [], debut = performance.now(); let rows = '', last = performance.now();
  for (const [p, code] of Object.entries(REF.props)) {
    if (only && !p.includes(only[1])) continue;
    const expected = []; for (const c of code.split(' ')) { const m = /^(.*?)~(\d+)$/.exec(c); expected.push(m ? m[1] : c); if (m) for (let k = +m[2]; k > 0; k--) expected.push(''); }
    let n = 0, bad = 0;
    // (The values are those Edge takes: the ones past the common set, its own words, are named in the reference.)
    const own = (REF.mots[p] || '').split(' ').filter(Boolean), values = [...LOT, ...own];
    values.forEach((v, i) => {
      const x = expected[i]; if (!x) return; const [a, b] = x.split('/').map((k) => REF.textes[parseInt(k, 36)]), whole = b === undefined ? `${p}: ${a};` : b, here = write(p, v); n++;
      if (here[0] === a && here[1] === whole) return void total.bon++; bad++; total.trou++; faux.push([p, v, here[0] === a ? here[1] : here[0], here[0] === a ? whole : a]);
    });
    if (bad) rows += `<tr><td>${p}</td><td>${n - bad} / ${n}</td></tr>`;
    if (performance.now() - last > 200) { await new Promise((r) => setTimeout(r)); last = performance.now(); }
  }
  zone.innerHTML = `<h2>A style read back<small>${REF.cas} values written by a script, then read</small></h2><div class="bilan"><div><b>${total.bon}</b><span>good</span></div><div><b style="color:var(--trou)">${total.trou}</b><span>holes</span></div></div><table class="g-table">${rows}</table>`;
  window.ecrits = JSON.stringify({ bilan: total, ms: Math.round(performance.now() - debut), faux });
};
})();
