// The page's side. The game gives values (health, place, lamps...) and calls notify, hurt, pick; the page calls use, answer, again.
const { watch, provide, values } = lilyframe; // (taken once: FrogLight's window withdraws the name when the page is loaded)
const root = document.documentElement, $ = (s, e = document) => e.querySelector(s), $$ = (s, e = document) => [...e.querySelectorAll(s)];
const style = (name, value) => root.style.setProperty(name, value);
const TINTS = { lantern: '#FFC24D', orange: '#FF9A3D', plank: '#FFE3A6', net: '#6FE0C0', whistle: '#F78BB6' };
const FRIENDS = { nour: '#8F80FF', basile: '#2CCDBB', ines: '#FFC42B', theo: '#63A0FF', mint: '#8CEBB4', lily: '#F78BB6' };

// ---- health and water: two numbers, the rest is style
watch('health', (n) => style('--health', n));
watch('water', (part) => { style('--water', part); $('.stones')?.classList.toggle('under', part > 0.5); });
watch('left', (s) => { $('.task time').textContent = `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`; });
watch('seat', (words) => root.classList.toggle('seat', !!words));
watch('side', (side) => { root.dataset.side = side; });
watch('cold', (part) => style('--cold', part));
// (How far the page stays behind the head: turned, tilted, walking, falling. The style sheet does the rest.)
watch('head', (four) => ['turn', 'tilt', 'walk', 'fall'].forEach((name, i) => style('--' + name, four[i])));

// ---- the map: the ground is drawn once, from the letters of the game's own map
const METRE = 0.4, move = (name, value) => $('.map').style.setProperty(name, value);
const LAMP = '<svg viewBox="0 0 24 66"><path d="M8 0H16V4H8ZM2 4H22V8H2ZM3 24H21V28H3ZM10 28H14V66H10Z"/><path class="flame" d="M5 8H19V24H5Z"/></svg>';
let place = [0, 0, 0], lamps = [], pads = [], half, scale;
// (Half the map in rem, and how long a metre is on it: smaller on a telephone, as at the end of hud.css.)
const narrow = matchMedia('(max-width: 640px)'), measure = () => { half = narrow.matches ? 4.7 : 5.7; scale = narrow.matches ? METRE * 0.75 : METRE; };
measure(); narrow.addEventListener('change', () => { measure(); stand(place); });
watch('ground', (rows) => {
  const squares = (kinds) => rows.flatMap((row, z) => [...row].map((c, x) => (kinds.includes(c) ? `M${x} ${z}h1v1h-1z` : ''))).join('');
  $('.ground').innerHTML = `<svg viewBox="0 0 52 ${rows.length}"><path class="stones" d="${squares('s')}"/><path class="boards" d="${squares('p')}"/><path class="land" d="${squares('ghk')}"/></svg>`;
});
watch('lamps', (all) => {
  lamps = all;
  $('.lamps').innerHTML = [...all].sort((a, b) => b[2] - a[2]).map(([, , lit]) => `<li class="${lit ? 'lit' : ''}">${LAMP}</li>`).join('');
  mark();
});
watch('pads', (all) => { pads = all; mark(); });
const stand = (now) => {
  place = now;
  move('--heading', `${(-now[2]).toFixed(3)}rad`); move('--x', `${(-now[0] * scale).toFixed(2)}rem`); move('--z', `${(-now[1] * scale).toFixed(2)}rem`);
  mark();
};
watch('place', stand);
/** Lamps and lily pads, turned with the ground; a dark lamp too far away waits at the edge. */
function mark() {
  const box = $('.marks');
  const all = [...pads.map((p) => [...p, 'pad']), ...lamps.map(([x, z, lit]) => [x, z, lit ? 'lit' : 'dark'])];
  while (box.children.length < all.length) box.append(document.createElement('i'));
  const [s, c] = [Math.sin(place[2]), Math.cos(place[2])];
  all.forEach(([x, z, kind], i) => {
    const a = (x - place[0]) * scale, b = (z - place[1]) * scale, u = a * c + b * s, v = b * c - a * s, far = Math.max(Math.abs(u), Math.abs(v)) / (half - 0.95), k = far > 1 ? 1 / far : 1, e = box.children[i];
    if (e.dataset.kind !== kind) { e.dataset.kind = kind; e.className = kind; e.style.background = kind === 'pad' ? Object.values(FRIENDS)[i] : ''; }
    e.hidden = far > 1 && kind !== 'dark';
    e.style.translate = `${(u * k).toFixed(2)}rem ${(v * k).toFixed(2)}rem`;
  });
  const k = (half - 0.85) / Math.max(Math.abs(s), Math.abs(c));
  move('--north-x', `${(-s * k).toFixed(2)}rem`); move('--north-y', `${(-c * k).toFixed(2)}rem`);
}

// ---- the objects
watch('bag', (all) => {
  $('.bag').innerHTML = all.map(([kind, count, name]) => `<li class="${kind} glass${count ? '' : ' none'}" style="--own:${TINTS[kind]}"><img src="art/${kind}.svg" alt=""><span>${name}</span>${count > 1 ? `<b>${count}</b>` : ''}</li>`).join('');
  hold(values.hand);
});
function hold(n) { $$('.bag li').forEach((e, i) => e.classList.toggle('on', i === n)); }
watch('hand', hold);

// ---- the aim
watch('aim', (aim) => {
  $('.aim').classList.toggle('can', !!aim);
  if (aim) style('--part', aim.part);
});

// ---- the messages: { kind, title, text, who, what, answers }
const FACE = { lamp: 'lamp', water: 'wave', wisp: 'wisp' };
const TINT = { lamp: '#FFC24D', water: '#2F6BEA', wisp: '#C9F1FF', found: '#FFF1CF' };
function notify({ kind, id, title, text, who, what, answers }) {
  const li = document.createElement('li'), list = $('.news');
  li.innerHTML = `<article class="glass${kind === 'water' ? ' dark' : ''}" style="--tint:${FRIENDS[who] || TINT[kind]}"><img src="art/${who || what || FACE[kind]}.svg" alt=""><b>${title}</b><p>${text}</p></article>`;
  if (answers) {
    li.classList.add('asks');
    $('article', li).insertAdjacentHTML('beforeend', `<div class="answers">${answers.map((a, n) => `<button data-call="answer" data-with='["${id}",${n}]'>${a} <kbd>${'FG'[n]}</kbd></button>`).join('')}</div>`);
    li.addEventListener('click', () => leave(li));
  }
  list.prepend(li);
  $$('.news li:not(.leaves)').slice(3).forEach(leave);
  setTimeout(leave, answers ? 14000 : 5200, li);
}
function leave(li) { li.classList.add('leaves'); setTimeout(() => li.remove(), 320); }

// ---- what else the game may ask of the page
provide({
  notify,
  /** Answers the newest question: 0 or 1. The button is seen going down, then it is pressed. */
  pick: (n) => { const button = $$('.news .asks:not(.leaves) button')[n]; if (!button) return; button.classList.add('pressed'); setTimeout(() => button.click(), 180); },
  /** A blow, from so many degrees to the right of where one looks. */
  hurt: (from) => { if (from === null) return; const e = $('.hurt'); style('--from', `${from}deg`); e.classList.remove('now'); void e.offsetWidth; e.classList.add('now'); },
  /** Shows one lamp on the map, or all the dark ones (-1). */
  seek: (n) => $$('.marks i').slice(pads.length).forEach((e, i) => { if (e.className === 'dark' && (n < 0 || i === n)) { e.classList.add('called'); setTimeout(() => e.classList.remove('called'), 5000); } }),
  clear: () => { $('.news').innerHTML = ''; },
  blink: () => {},
});

// ---- the end
watch('over', (end) => {
  const box = $('.over');
  box.hidden = !end;
  if (!end) return;
  $('h2', box).textContent = end.title; $('p', box).textContent = end.text; $('button', box).textContent = end.again;
  $('.friends', box).innerHTML = end.friends.map((who) => `<img src="art/${who}.svg" alt="">`).join('');
});
