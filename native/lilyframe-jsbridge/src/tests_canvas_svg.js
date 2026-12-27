// What a canvas has of SVG images, a line for each: run by tests_canvas_svg.rs, and by Edge for tests_canvas_svg.txt.
const out = [], X = "xmlns='http://www.w3.org/2000/svg'", uri = (t) => 'data:image/svg+xml,' + encodeURIComponent(t);
const load = async (u, f = () => {}) => { const i = new Image(); f(i); i.src = u; await i.decode(); return i; };
const cv = (w, h) => Object.assign(document.createElement('canvas'), { width: w, height: h }).getContext('2d', { willReadFrequently: true });
const hex = (...v) => v.map((n) => n.toString(16).padStart(2, '0')).join('');
// The pixels of a row, `rrggbbaa` or `.` for a clear one; their alphas alone, along a row or a column; the box around all of them, and
// around those that are whole.
const row = (x, y, to = x.canvas.width) => { const d = x.getImageData(0, y, to, 1).data, r = []; for (let i = 0; i < d.length; i += 4) r.push(d[i + 3] === 0 ? '.' : hex(d[i], d[i + 1], d[i + 2], d[i + 3])); return r.join(' '); };
const alphas = (d) => { const r = []; for (let k = 3; k < d.length; k += 4) r.push(d[k] ? hex(d[k]) : '.'); return r.join(' '); };
const across = (x, y) => alphas(x.getImageData(0, y, x.canvas.width, 1).data), down = (x, i) => alphas(x.getImageData(i, 0, 1, x.canvas.height).data);
const box = (x) => {
  const { width: w, height: h } = x.canvas, d = x.getImageData(0, 0, w, h).data;
  const of = (f) => { let b = null; for (let j = 0; j < h; j++) for (let i = 0; i < w; i++) if (f(d[(j * w + i) * 4 + 3])) b = b ? [Math.min(b[0], i), Math.min(b[1], j), Math.max(b[2], i + 1), Math.max(b[3], j + 1)] : [i, j, i + 1, j + 1]; return b ? b.join() : 'none'; };
  return of((a) => a > 0) + ' whole ' + of((a) => a === 255);
};
const say = (name, ...parts) => out.push(name + ': ' + parts.join(' | '));
const RED = "<rect width='1000' height='1000' fill='red'/>", svg = (root, inside = RED) => load(uri(`<svg ${X} ${root}>${inside}</svg>`));

// ---- Natural sizes. ----
for (const root of ["width='40' height='20'", "width='40' height='20' viewBox='0 0 20 10'", "viewBox='0 0 20 20'", "viewBox='0 0 20 10'", "viewBox='0 0 10 20'", "viewBox='0 0 100 10'", "viewBox='0,0,20,10'",
  "width='40' viewBox='0 0 20 10'", "height='40' viewBox='0 0 20 10'", '', "width='100%' height='100%' viewBox='0 0 20 10'", "width='100%' height='50%'", "width='40' height='100%'", "width='40'", "height='40'",
  "width='40.4' height='20.5'", "width='0.4' height='0.6'", "width='0' height='20'", "width='-4' height='20'", "width='2em' height='1rem'", "width='1in' height='1cm'", "width='abc' height='20'", "width='auto' height='20'",
  "viewBox='0 0 0 10'", "width='33.3' viewBox='0 0 20 10'", "width='2em' height='2em' style='font-size:10px'"])
  for (const inPage of [false, true]) { const i = await load(uri(`<svg ${X} ${root}>${RED}</svg>`), (i) => { if (inPage) document.body.append(i); }); say(`[${root}]${inPage ? ' in the page' : ''}`, `${i.naturalWidth}x${i.naturalHeight}`); }
const T = `<svg ${X} width='40' height='20'>${RED}</svg>`, at16 = (i) => { const x = cv(32, 32); x.drawImage(i, 0, 0, 32, 32); return x.getImageData(16, 16, 1, 1).data.join(); };
const files = { declared: `<?xml version="1.0"?>\n${T}`, comment: `<!-- a --> ${T}`, doctype: `<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "x.dtd">${T}`, marked: '\ufeff' + T, prefixed: `<s:svg xmlns:s='http://www.w3.org/2000/svg' width='40' height='20'><s:rect width='100' height='100' fill='red'/></s:svg>`, none: '<html/>', empty: '' };
for (const n in files) try { const i = await load(uri(files[n])); say(n, `${i.naturalWidth}x${i.naturalHeight}`, at16(i)); } catch (e) { say(n, e.name); }
const blob = (type) => URL.createObjectURL(new Blob([T], { type }));
const addresses = { base64: 'data:image/svg+xml;base64,' + btoa(T), charset: 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(T), utf8: 'data:image/svg+xml;utf8,' + T, upper: 'DATA:IMAGE/SVG+XML,' + encodeURIComponent(T), 'as xml': 'data:text/xml,' + encodeURIComponent(T), 'as png': 'data:image/png,' + encodeURIComponent(T),
  blob: blob('image/svg+xml'), 'blob with a charset': blob('image/svg+xml;charset=utf-8'), 'blob of no type': blob(''), 'blob as xml': blob('text/xml') };
for (const n in addresses) try { const i = await load(addresses[n]); say(n, `${i.naturalWidth}x${i.naturalHeight}`, at16(i)); } catch (e) { say(n, e.name); }
{ const i = new Image(); i.srcset = uri(T) + ' 2x'; await i.decode(); const x = cv(60, 30); x.drawImage(i, 0, 0); say('2x', `${i.naturalWidth}x${i.naturalHeight}`, box(x)); }

// ---- drawImage: the size of one that does not say it is the canvas's. ----
const red = await svg("width='40' height='20'"), boxed = await svg("viewBox='0 0 20 10'"), bare = await svg(''), half = await svg('', "<rect width='50%' height='50%' fill='red'/>"), wide = await svg("width='7'"), high = await svg("height='7'");
for (const [n, i] of Object.entries({ red, boxed, bare, half, wide, high })) for (const [w, h] of [[300, 150], [100, 100], [64, 32]]) { const x = cv(w, h); x.drawImage(i, 0, 0); say(`${n} on ${w}x${h}`, box(x)); }
for (const [n, i] of Object.entries({ boxed, bare, half })) { const x = cv(100, 100); x.drawImage(i, 10, 10, 40, 40); const y = cv(100, 100); y.drawImage(i, 0, 0, 10, 10, 0, 0, 40, 40); say(`${n} in a box, and a part of it`, box(x), box(y)); }
{ const i = await svg("viewBox='0 0 20 10'", "<rect width='10' height='10' fill='red'/>"), x = cv(32, 32); x.drawImage(i, 0, 0, 32, 32); const y = cv(300, 150); y.drawImage(i, 0, 0, 20, 10, 0, 0, 100, 50); const z = cv(200, 200); z.drawImage(i, 0, 0, 100, 100, 0, 0, 100, 100); say('a view box stretched', box(x), box(y), box(z)); }
for (const p of ['', "preserveAspectRatio='none'", "preserveAspectRatio='xMinYMin slice'"]) { const i = await svg(`width='12' height='6' viewBox='0 0 10 10' ${p}`, "<rect width='10' height='10' fill='red'/>"), x = cv(14, 14), y = cv(14, 14); x.drawImage(i, 0, 0); y.drawImage(i, 0, 0, 12, 12); say(`a square view box ${p}`, box(x), box(y)); }
{ const i = await svg("viewBox='0 0 10 10' preserveAspectRatio='none'", "<rect width='5' height='10' fill='red'/>"), x = cv(12, 6); x.drawImage(i, 0, 0); say('a view box of any ratio', box(x)); }

// ---- Edges between two pixels, a part of the image, fractions. ----
for (const [dx, dy, dw, dh] of [[2.5, 2.5, 10, 10], [2.25, 2, 10, 10], [2.75, 2, 10, 10], [2, 2, 9.5, 9.5], [2, 2, 9.25, 9]]) { const x = cv(16, 16); x.drawImage(red, dx, dy, dw, dh); say(`at ${[dx, dy, dw, dh]}`, across(x, 7), down(x, 7)); }
{ const x = cv(16, 16); x.drawImage(red, 5, 5, 10, 10, 2.5, 2.5, 10, 10); const y = cv(16, 16); y.drawImage(red, -5, -5, 20, 20, 2, 2, 10, 10); say('a part within, a part past it', across(x, 7), across(y, 7), down(y, 7)); }
{ const x = cv(16, 16); x.scale(1.5, 1.5); x.drawImage(red, 1, 1, 5, 5); const y = cv(16, 16); y.translate(0.5, 0.5); y.drawImage(red, 1, 1, 5, 5); say('scaled, moved', across(x, 5), across(y, 4)); }
{ const i = await svg("width='7.5' height='4.5'"), draw = (...n) => { const x = cv(12, 12); x.drawImage(i, ...n); return across(x, 1) + ' ; ' + down(x, 1); }; say('7.5 by 4.5', draw(0, 0), draw(0, 0, 10, 10), draw(0, 0, 7.5, 4.5, 0, 0, 10, 10), draw(0, 0, 8, 4, 0, 0, 10, 10)); }
for (const root of ["width='0' height='7'", "width='.4' height='7'"]) { const i = await svg(root), x = cv(12, 12); x.drawImage(i, 0, 0); x.drawImage(i, 0, 0, 5, 5); say(`nothing of [${root}]`, box(x), String(x.createPattern(i, 'repeat'))); }

// ---- As sharp as it is large. ----
const stripes = await svg("width='8' height='4'", "<rect width='8' height='4' fill='#00f'/><rect x='2' width='1' height='4' fill='#0f0'/><rect x='4.5' width='1' height='4' fill='#f00'/><rect x='7' width='1' height='4' fill='#ff0'/>");
for (const [n, f] of Object.entries({ 'its size': (x) => x.drawImage(stripes, 0, 0), double: (x) => x.drawImage(stripes, 0, 0, 16, 8), triple: (x) => x.drawImage(stripes, 0, 0, 24, 12), 'scaled 2': (x) => { x.scale(2, 2); x.drawImage(stripes, 0, 0); }, 'scaled 3': (x) => { x.scale(3, 3); x.drawImage(stripes, 0, 0); },
  'not smoothed': (x) => { x.imageSmoothingEnabled = false; x.drawImage(stripes, 0, 0, 24, 12); }, part: (x) => x.drawImage(stripes, 2, 0, 4, 4, 0, 0, 16, 16), 'half a pixel right': (x) => x.drawImage(stripes, 0.5, 0), mirrored: (x) => { x.translate(24, 0); x.scale(-1, 1); x.drawImage(stripes, 0, 0, 24, 12); },
  'a quarter turned': (x) => { x.translate(12, 0); x.rotate(Math.PI / 2); x.drawImage(stripes, 0, 0, 24, 12); }, 'eleven wide': (x) => x.drawImage(stripes, 0, 0, 11, 4) })) { const x = cv(24, 12); f(x); say(`stripes ${n}`, row(x, 1)); }
{ const x = cv(20, 20); x.drawImage(stripes, -4000, -4000, 80000, 40000); const y = cv(20, 20); y.drawImage(stripes, -2990, 0, 12000, 6000); say('ten thousand times', box(x), row(x, 3, 3), row(y, 3)); }

// ---- With what is there: alpha, an operator, a clip, a turn. ----
const disc = await svg("width='20' height='20'", "<circle cx='10' cy='10' r='8' fill='#08f' fill-opacity='.5'/>");
{ const x = cv(20, 20); x.drawImage(disc, 0, 0); const y = cv(20, 20); y.fillStyle = '#fff'; y.fillRect(0, 0, 20, 20); y.globalAlpha = 0.5; y.drawImage(disc, 0, 0); const z = cv(20, 20); z.fillStyle = '#fff'; z.fillRect(0, 0, 10, 20); z.globalCompositeOperation = 'destination-out'; z.drawImage(disc, 0, 0); say('a disc, with an alpha, cut out', row(x, 3), row(y, 10), row(z, 10)); }
{ const x = cv(40, 40); x.beginPath(); x.rect(5, 5, 10, 10); x.clip(); x.drawImage(red, 0, 0); const y = cv(40, 40); y.translate(20, 20); y.rotate(Math.PI / 4); y.drawImage(red, -10, -10, 20, 20); say('clipped, turned', box(x), box(y).split(' ')[0], across(y, 12).replace(/\b(?!ff)\w\w\b/g, 'part')); }
{ const x = cv(20, 20); x.fillStyle = '#0f0'; x.fillRect(0, 0, 20, 20); x.drawImage(new Image(), 0, 0); x.drawImage(disc, 0, 0, 0, 10); x.drawImage(disc, NaN, 0); say('nothing drawn', row(x, 10, 2)); }

// ---- What is inside: pictures, styles, an element used, a gradient, a text. ----
const PNG = 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==';
for (const [n, inside] of Object.entries({ png: `<image href='${PNG}' width='20' height='20'/>`, svg: `<image href="${uri(`<svg ${X} width='4' height='4'><rect width='4' height='4' fill='lime'/></svg>`)}" width='20' height='20'/>`, style: '<style>rect{fill:#0f0}</style><rect width=\'20\' height=\'20\'/>',
  use: "<defs><rect id='r' width='20' height='20' fill='#00f'/></defs><use href='#r'/>", currentColor: "<rect width='20' height='20' fill='currentColor'/>", gradient: "<linearGradient id='g'><stop stop-color='red'/><stop offset='1' stop-color='blue'/></linearGradient><rect width='20' height='20' fill='url(#g)'/>" })) { const x = cv(20, 20); x.drawImage(await svg("width='20' height='20'", inside), 0, 0); say(`inside: ${n}`, row(x, 10)); }

// ---- Patterns, bitmaps, an OffscreenCanvas, and what may be read back. ----
{ const x = cv(24, 12); x.fillStyle = x.createPattern(stripes, 'repeat'); x.fillRect(0, 0, 24, 12); say('pattern', row(x, 1)); for (const [n, i] of Object.entries({ boxed, bare })) { const y = cv(300, 300); y.fillStyle = y.createPattern(i, 'no-repeat'); y.fillRect(0, 0, 300, 300); say(`pattern ${n}`, box(y)); } const z = cv(24, 12); z.fillStyle = z.createPattern(await svg("width='7.5' height='4.4'"), 'no-repeat'); z.fillRect(0, 0, 24, 12); say('pattern of 7.5 by 4.4', box(z)); }
const bitmap = async (n, ...a) => { try { const b = await createImageBitmap(...a), x = cv(b.width, b.height); x.drawImage(b, 0, 0); say(`bitmap ${n}`, `${b.width}x${b.height}`, row(x, 1)); } catch (e) { say(`bitmap ${n}`, e.name); } };
await bitmap('its size', stripes); await bitmap('double', stripes, { resizeWidth: 16, resizeHeight: 8 }); await bitmap('one side', stripes, { resizeWidth: 16 }); await bitmap('the other', stripes, { resizeHeight: 2 }); await bitmap('part', stripes, 2, 0, 4, 4); await bitmap('part of a size', stripes, 1, 1, 3, 2, { resizeWidth: 4 }); await bitmap('past it', stripes, -2, -1, 6, 4, { resizeWidth: 12, resizeHeight: 8 });
await bitmap('upside down', await svg("width='4' height='4'", "<rect width='4' height='2' fill='red'/>"), { imageOrientation: 'flipY' }); await bitmap('7.5 by 4.4', await svg("width='7.5' height='4.4'"));
await bitmap('of no size', boxed); await bitmap('of no size, one side', boxed, { resizeWidth: 16 }); await bitmap('of one side', wide); await bitmap('of a side of 0', await svg("width='0' height='7'")); await bitmap('blob', new Blob([T], { type: 'image/svg+xml' }));
{ const o = new OffscreenCanvas(32, 32).getContext('2d'); o.drawImage(boxed, 0, 0, 32, 32); say('offscreen', o.getImageData(16, 16, 1, 1).data.join()); }
for (const [n, u] of [['data', uri(T)], ['blob', blob('image/svg+xml')], ['foreignObject', uri(`<svg ${X} width='40' height='20'>${RED}<foreignObject width='10' height='10'><p xmlns='http://www.w3.org/1999/xhtml'>a</p></foreignObject></svg>`)]]) { const x = cv(32, 32); x.drawImage(await load(u), 0, 0, 32, 32); try { say(`read back: ${n}`, x.canvas.toDataURL().slice(0, 22)); } catch (e) { say(`read back: ${n}`, e.name); } }
return out.join('\n');
