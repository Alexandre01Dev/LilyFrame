// The pages of the museum: the plan of the house, which is in index.html, and its five rooms, each made of squares. A room is written
// as a page: what stands on it is a list of rectangles, in the squares of its own drawing. The world is read from them like from any page.
const make = (tag, set = {}, ...inside) => { const e = Object.assign(document.createElement(tag), set); e.append(...inside); return e; };
/** One rectangle of a drawing: where it is, its size, its height (in squares of the page), its class. */
const piece = (x, y, w, h, high, name = 'block', ...inside) => { const e = make('i', { className: name }, ...inside); for (const [k, v] of Object.entries({ x, y, w, h })) e.style.setProperty(`--${k}`, v); if (high) e.style.setProperty('--high', high.toFixed(3)); return e; };

/** Each square on the same colour touches the next one by a corner only, one step higher towards the back. The right-hand corner is pale, as it must be. */
const chessboards = () => { const all = [piece(0, 0, 8, 8, 0, 'pool')]; for (let y = 0; y < 8; y++) for (let x = 0; x < 8; x++) if ((x + y) % 2 === 0) all.push(piece(x, y, 1, 1, 0.14 * (8 - y), x === 5 && y === 3 ? 'block pink' : 'block')); return [8, all]; };

/** The smallest square made of squares that are all different: x, y, side, out of 112. The smaller, the higher. */
const SQUARED = [[0, 0, 50], [50, 0, 35], [85, 0, 27], [85, 27, 8], [93, 27, 19], [50, 35, 15], [65, 35, 17], [82, 35, 11], [82, 46, 6], [88, 46, 24], [0, 50, 29], [29, 50, 25], [54, 50, 9], [63, 50, 2], [63, 52, 7], [70, 52, 18], [54, 59, 16], [70, 70, 42], [29, 75, 4], [33, 75, 37], [0, 79, 33]];
const tiles = () => [112, SQUARED.map(([x, y, s]) => piece(x, y, s, s, 0.1 + 3.2 * Math.exp(-s / 9), `block tile${s === 24 ? ' green' : s === 9 ? ' pink' : s === 42 ? ' deep' : ''}`, make('b', { className: s < 14 ? 'small' : '', textContent: s > 5 ? s : '' })))];

/** A front of sixteen windows: most are open and hold water, four are closed with bricks, and there is light in one. */
const windows = () => { const closed = { 1: 1.1, 6: 1.9, 12: 0.7, 11: 2.7 }, all = []; for (let n = 0; n < 16; n++) { const [x, y] = [1 + 3 * (n % 4), 1 + 3 * Math.floor(n / 4)]; all.push(n in closed ? piece(x, y, 2, 2, closed[n]) : n === 9 ? piece(x, y, 2, 2, 0.9, 'block lamp') : piece(x, y, 2, 2, 0, 'pool')); } return [13, all]; };

/** Nine squares of land between their roads, cut into strips: x, y, how many strips, across or along, and what grows. */
const LAND = [[0, 0, 2, 'x', 'gs'], [4.5, 0, 1, 'x', 'f'], [9, 0, 4, 'y', 'sgfg'], [0, 4.5, 4, 'y', 'fsgs'], [4.5, 4.5, 2, 'y', 'gf'], [9, 4.5, 1, 'x', 'w'], [0, 9, 1, 'x', 's'], [4.5, 9, 4, 'x', 'gfsg'], [9, 9, 2, 'x', 'fg']];
const fields = () => [13, LAND.flatMap(([x, y, n, way, grows]) => [...grows].map((g, i) => { const d = 4 / n, high = { g: 0.42, f: 0.15, s: 0.05, w: 0 }[g] + { g: 0.09, f: 0.05, s: 0.03, w: 0 }[g] * ((x + y + i) % 3); return piece(way === 'x' ? x + i * d : x, way === 'y' ? y + i * d : y, way === 'x' ? d : 4, way === 'y' ? d : 4, high, { g: 'block green', f: 'block soft', s: 'block', w: 'pool' }[g]); }))];

/** The moon in 16 squares by 16. Each row of it is a wall. */
const MOON = ['................', '.....####.......', '....###.........', '...###..........', '..####..........', '.####...........', '.####...........', '.#####..........', '.#####..........', '.#####..........', '.######.......#.', '..#######....##.', '...##########...', '....########....', '.....######.....', '................'];
const show = () => { const all = [piece(0, 0, 16, 16, 0, 'pool')], bright = [[11, 3], [13, 6], [9, 8]]; MOON.forEach((row, y) => { for (const run of row.matchAll(/#+/g)) all.push(piece(run.index, y, run[0].length, 1, 0.5 + 0.17 * (Math.abs(y - 7.5) < 5 ? 5 - Math.abs(y - 7.5) : 0.4) * 1.6, 'block')); }); bright.forEach(([x, y], i) => all.push(piece(x, y, 1, 1, [0.9, 1.7, 0.45][i], 'block lamp'))); return [16, all]; };

const PLANS = { chessboards, tiles, windows, fields, show };
/** Where a visitor arrives in a room, as a photographer would choose it, on a wide page and on a phone: x and y as parts of the drawing, then
 * where the eyes go: around, and up. */
export const ARRIVE = {
  chessboards: [[1.02, 1.03, -0.78, -0.04], [0.921, 1.063, -0.32, 0.02]], tiles: [[0.146, 0.99, 0.5, 0.02], [0.396, 1.094, -0.03, 0.03]], windows: [[0.669, 1.058, -0.6, 0], [0.383, 1.25, 0.055, 0]],
  fields: [[1.045, 0.692, -1.1, -0.03], [1.046, 0.7, -0.56, 0]], show: [[0.831, 0.662, -1.2, 0.02], [0.831, 0.662, -1.2, 0.02]],
};
/** Coming out of a room, one stands before its door: here is where the eyes go, on a wide page and on a phone. */
export const LEAVE = { chessboards: [-3.05, -3], tiles: [-1.62, 1.05], windows: [1.18, 0.1], fields: [-1.6, -2], show: [1.35, -1.7] };
export const isRoom = (name) => name in PLANS;
/** A room as a page. */
export function room(name, t) {
  const [n, pieces] = PLANS[name](), exhibit = make('div', { className: 'exhibit' }, ...pieces); exhibit.style.setProperty('--n', n);
  return make('main', { className: 'page light room' }, make('h1', { className: 'block title', textContent: t.number[name] }), make('div', { className: 'lead' }, ...t.rooms[name].map((text) => make('p', { textContent: text }))), exhibit, make('a', { className: 'block out', href: '#' }, make('span', { textContent: t.out })), make('button', { className: 'block walk', type: 'button' }, make('span', { textContent: t.walk })));
}
/** The words of the first page, in the language asked for. */
export function say(page, t, lang) {
  document.title = t.museum; document.querySelector('meta[name=description]').content = t.what;
  const put = (s, text) => (page.querySelector(s).textContent = text), [first, second] = page.querySelectorAll('.lead p'), other = page.querySelector('.lead a');
  put('.title', t.museum); first.textContent = t.about[0]; second.textContent = t.about[1]; other.textContent = t.other; other.lang = lang === 'fr' ? 'en' : 'fr'; other.setAttribute('href', lang === 'fr' ? '?lang=en' : '?lang=fr');
  for (const a of page.querySelectorAll('a.block')) a.querySelector('span').textContent = t.number[a.hash.slice(1)]; put('.show small', t.until); put('.walk span', t.walk);
}
