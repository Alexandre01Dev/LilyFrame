// The marsh's page. The game gives values (ground, lamps, pads, place, water, left, said, sought) and keeps what was done on any screen (open, turned).
// The page asks the game: call(who), seek(lamp), share(name, value). README.md says what each one is.
const { watch, app } = lilyframe;
const root = document.documentElement, $ = (s, e = document) => e.querySelector(s), $$ = (s, e = document) => [...e.querySelectorAll(s)];
const TINTS = { nour: '#A79BFF', basile: '#2CCDBB', ines: '#FFC42B', theo: '#7FB2FF', mint: '#7FE0A8' }, WHO = Object.keys(TINTS), NAMES = { nour: 'Lily', basile: 'Mint', ines: 'Moss', theo: 'Dew', mint: new URLSearchParams(location.search).get('lang') === 'fr' ? 'Vous' : 'You' };
const lang = new URLSearchParams(location.search).get('lang') === 'fr' ? 'fr' : 'en';

const WORDS = {
  en: {
    title: 'The marsh', map: 'Map of the marsh. Drag it to turn it.',
    missing: ['Everybody is home', 'One friend still missing', 'Two friends still missing', 'Three friends still missing', 'Four friends still missing', 'Five friends still missing'],
    out: { nour: 'On her lily pad, counting the stars.', basile: 'Playing his guitar in the dark.', ines: 'Keeping an eye on her oranges.', theo: 'Paddling with his hands.', mint: 'Fell in twice already.' },
    home: { nour: 'Home. She counted 214 stars.', basile: 'Home. The guitar is dry.', ines: 'Home, with a crate of oranges.', theo: 'Home. His hands are cold.', mint: 'Home, soaked, and very happy.' },
    state: ['still missing', 'home'], quote: (words) => `“${words}”`,
    call: (name) => `Call ${name}`, find: { nour: 'Find her lamp', basile: 'Find his lamp', ines: 'Find her lamp', theo: 'Find his lamp', mint: 'Find your lamp' },
    news: 'News of everyone', until: 'Under water in', under: 'Under water', dry: 'The water can rise now',
    word: { none: 'Light a lamp, and one of them comes home.', nour: 'Lily is back. I kept her a slice of lily pad.', basile: 'Mint is back. He wants to play us something.', ines: 'Moss is back. Oranges for everyone, all week.', theo: 'Dew is back. His lily pad went on without him.', mint: 'You are back. Here is a towel.', all: 'They are all here. I am going to bed.', high: 'The water is very high. Stay on the boards.' },
  },
  fr: {
    title: 'Le marais', map: 'Carte du marais. Faites-la glisser pour la tourner.',
    missing: ['Tout le monde est rentré', 'Il manque encore un ami', 'Il manque encore deux amis', 'Il manque encore trois amis', 'Il manque encore quatre amis', 'Il manque encore cinq amis'],
    out: { nour: 'Elle compte les étoiles sur son nénuphar.', basile: 'Il joue de la guitare dans le noir.', ines: 'Elle surveille ses oranges.', theo: 'Il pagaie avec les mains.', mint: 'Déjà tombée à l’eau deux fois.' },
    home: { nour: 'Rentrée. Elle a compté 214 étoiles.', basile: 'Rentré. La guitare est au sec.', ines: 'Rentrée, avec une caisse d’oranges.', theo: 'Rentré. Il a les mains gelées.', mint: 'Rentrée, trempée et ravie.' },
    state: ['toujours dehors', 'au chaud'], quote: (words) => `« ${words} »`,
    call: (name) => `Appeler ${name}`, find: { nour: 'Voir sa lampe', basile: 'Voir sa lampe', ines: 'Voir sa lampe', theo: 'Voir sa lampe', mint: 'Voir votre lampe' },
    news: 'Des nouvelles de chacun', until: 'Inondé dans', under: 'Inondé', dry: 'L’eau peut monter',
    word: { none: 'Allumez une lampe, et l’un d’eux rentrera.', nour: 'Lily est rentrée. Je lui ai gardé une part de nénuphar.', basile: 'Mint est rentré. Il veut nous jouer un morceau.', ines: 'Moss est rentrée. Des oranges pour tous.', theo: 'Dew est rentré. Son nénuphar, non.', mint: 'Vous êtes de retour. Voici une serviette.', all: 'Ils sont tous là. Je vais me coucher.', high: 'L’eau est très haute. Restez sur les planches.' },
  },
}[lang];

root.lang = lang; document.title = $('h1').textContent = WORDS.title; $('.map').setAttribute('aria-label', WORDS.map);
const share = (name, value) => app.share(name, value);

// ---- what one knows. (The game may have said some of it before this page began: a `watch` answers at once.)
let lamps = [], pads = [], said = {}, open = null, last = null, water = 0, left = 150, heading = 0, turned = 0;
// watch() can call draw() immediately, before the next statement in this file.
function lit(i) { return !!lamps[i]?.[2] }
function first() { return WHO.find((_, i) => !lit(i)) ?? WHO[0] }

// ---- the map: the ground of the game, drawn once around its middle, and a few reeds as maps have them.
// (Nothing here is a stroke: on the glass of the old computer, which one sees at an angle, some browsers draw strokes at another width.)
const MIDDLE = [26, 21], REEDS = [[4, 14], [19, 21], [23, 2.5], [30, 14.5], [48, 6], [50, 19], [35, 28], [35, 41], [16, 40], [1, 34]];
/** Where something of the game lies on the map, in metres from its middle; what is far away is brought a little nearer. */
const lie = ([x, z]) => { const a = x - MIDDLE[0], b = z - MIDDLE[1], r = Math.hypot(a, b), k = r > 26 ? (26 + (r - 26) * 0.1) / r : 1; return [a * k, b * k]; };
watch('ground', (rows) => {
  const all = (kinds) => rows.flatMap((row, z) => [...row].flatMap((c, x) => (kinds.includes(c) ? [[x - MIDDLE[0], z - MIDDLE[1]]] : []))), squares = (kinds) => all(kinds).map(([x, z]) => `M${x} ${z}h1v1h-1z`).join('');
  const dry = ([x, z]) => 'ghkp'.includes(rows[z + MIDDLE[1]]?.[x + MIDDLE[0]] || ' '), edge = all('ghkp').filter(([x, z]) => [[1, 0], [-1, 0], [0, 1], [0, -1]].some(([a, b]) => !dry([x + a, z + b]))), around = (r) => edge.map(([x, z]) => `M${x + 0.5 - r} ${z + 0.5}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0 ${-2 * r} 0z`).join('');
  const reeds = REEDS.map(([x, z]) => `M${x - MIDDLE[0] - 1.6} ${z - MIDDLE[1]}h3.2v.4h-3.2zm.5 -.5h.45l-.35 -1.2h-.45zm.9 0h.4v-1.9h-.4zm.95 0h.45l.35 -1.2h-.45z`).join('');
  $('.paper').innerHTML = `<svg viewBox="-50 -50 100 100"><path class="far" d="${around(5)}"/><path class="shallow" d="${around(2.5)}"/><path class="reeds" d="${reeds}"/><path class="stones${water > 0.5 ? ' under' : ''}" d="${squares('s')}"/><path class="boards" d="${squares('p')}"/><path class="land" d="${squares('ghk')}"/><path class="way" d=""/><path class="north" d="M0 -21.500L1.600 -16.700L0 -17.800L-1.600 -16.700Z"/></svg>`;
  draw();
});

// ---- the lamps, the friends on their lily pads and you lie on it
const LAMP = '<svg viewBox="0 0 24 66"><circle cx="12" cy="16" r="19"/><path d="M8 0H16V4H8ZM2 4H22V8H2ZM3 24H21V28H3ZM10 28H14V66H10Z"/><path class="glass" d="M5 8H19V24H5Z"/></svg>';
const PAD = '<svg viewBox="0 0 100 100"><path class="rim" d="M50 50L95.900 23.500A53 53 0 1 1 74.900 3.200Z"/><path d="M50 50L89.800 27A46 46 0 1 1 71.600 9.400Z"/></svg>';
const ME = '<svg viewBox="0 0 34 38"><path fill="#2B2838" d="M17 0L34 38L17 31L0 38Z"/><path fill="#fff" d="M17 8L28 32L17 27L6 32Z"/></svg>';
$('.things').innerHTML = WHO.map((who, i) => `<button class="lamp" data-who="${who}" data-lamp="${i}" aria-label="${WORDS.find[who]}, ${NAMES[who]}">${LAMP}</button>`).join('') + WHO.map((who) => `<button class="pad" data-who="${who}" aria-label="${NAMES[who]}">${PAD}<img src="../hud/art/${who}.svg" alt=""></button>`).join('') + `<i class="me">${ME}</i>`;
const marks = { lamps: $$('.lamp'), pads: $$('.pad'), me: $('.me') };
const put = (e, [x, z]) => { e.style.left = `calc(var(--metre) * ${x.toFixed(2)})`; e.style.top = `calc(var(--metre) * ${z.toFixed(2)})`; };

watch('lamps', (all) => {
  const now = all.findIndex((l, i) => l[2] && !lit(i)), fresh = lamps.length && now >= 0; lamps = all;
  if (fresh) last = WHO[now]; else if (!all.some((l) => l[2])) last = null;
  all.forEach((l, i) => { put(marks.lamps[i], lie(l)); marks.lamps[i].classList.toggle('lit', !!l[2]); });
  tell(); draw(); foot();
});
watch('pads', (all) => { pads = all; all.forEach((p, i) => put(marks.pads[i], lie(p))); draw(); });
watch('place', ([x, z, turn]) => { put(marks.me, lie([x, z])); $('svg', marks.me).style.transform = `rotate(${(turn + turned).toFixed(3)}rad)`; heading = turn; });
watch('turned', (angle = 0) => { turned = angle; root.style.setProperty('--turned', `${angle.toFixed(3)}rad`); $('svg', marks.me).style.transform = `rotate(${(heading + angle).toFixed(3)}rad)`; });
watch('sought', (n) => marks.lamps.forEach((e, i) => { e.classList.remove('asked'); if (i === n) { void e.offsetWidth; e.classList.add('asked'); } }));
/** The way the open friend will take: dashes from the lily pad to its lamp. */
function draw() {
  const i = WHO.indexOf(open ?? first()), way = $('.way'); if (!way || !pads[i] || !lamps[i]) return;
  const [a, b] = lie(pads[i]), [c, d] = lie(lamps[i]), l = Math.hypot(c - a, d - b), u = (c - a) / l, v = (d - b) / l, at = (t, k) => `${(a + u * t - v * k).toFixed(1)} ${(b + v * t + u * k).toFixed(1)}`;
  let dashes = ''; if (!lit(i) && l > 9) for (let t = 4.2; t < l - 1.2; t += 2.4) { const e = Math.min(t + 1.4, l - 1); dashes += `M${at(t, 0.3)}L${at(e, 0.3)}L${at(e, -0.3)}L${at(t, -0.3)}Z`; }
  way.setAttribute('d', dashes);
}

// ---- the sheet: the five friends, one of them open. Who is missing still sits on a lily pad
$('.faces').innerHTML = WHO.map((who) => `<li><button data-who="${who}"><img src="../hud/art/${who}.svg" alt=""><svg viewBox="0 0 100 100"><path class="wet" d="M0 80H100V100H0Z"/><path class="leaf" d="M12 80A38 8 0 1 0 88 80A38 8 0 1 0 12 80Z"/></svg></button><i></i></li>`).join('');
$('.news h2').textContent = WORDS.news; $('.news ul').innerHTML = WHO.map((who) => `<li style="--tint:${TINTS[who]}"><img src="../hud/art/${who}.svg" alt=""><b>${NAMES[who]}</b><p></p></li>`).join('');
function tell() {
  const out = WHO.filter((_, i) => !lit(i)).length, who = open ?? first(), i = WHO.indexOf(who), back = lit(i), text = $('.friend p');
  $('h2').textContent = WORDS.missing[out]; $$('.news p').forEach((p, k) => { p.textContent = WORDS[lit(k) ? 'home' : 'out'][WHO[k]]; });
  $$('.faces button').forEach((b, k) => { b.classList.toggle('home', lit(k)); b.classList.toggle('open', k === i); b.setAttribute('aria-label', `${NAMES[WHO[k]]}, ${WORDS.state[+lit(k)]}`); });
  marks.pads.forEach((p, k) => { p.classList.toggle('chosen', k === i); p.style.zIndex = k === i ? 1 : ''; });
  $('.friend').style.setProperty('--tint', TINTS[who]); $('h3').textContent = NAMES[who];
  text.textContent = back ? WORDS.home[who] : said[who] ? WORDS.quote(said[who]) : WORDS.out[who]; text.classList.toggle('says', !back && !!said[who]);
  $('.call').textContent = who === 'mint' ? (lang === 'fr' ? 'Faire signe' : 'Wave') : WORDS.call(NAMES[who]); $('.find').textContent = WORDS.find[who];
  for (const b of $$('.friend button')) b.classList.toggle('home', back);
  $('blockquote').textContent = WORDS.word[!out ? 'all' : water > 0.8 ? 'high' : last ?? 'none'];
}
watch('open', (who) => { open = who ?? null; tell(); draw(); });
watch('said', (all) => { said = all || {}; tell(); });
const choose = (who) => share('open', who);
$('.faces').addEventListener('click', (e) => { const b = e.target.closest('button'); if (b) choose(b.dataset.who); });
$('.call').addEventListener('click', () => app.call(open ?? first()));
$('.find').addEventListener('click', () => app.seek(WHO.indexOf(open ?? first())));

// ---- the water in front, and the time that is left
$('.water path').setAttribute('d', `M0 12${Array.from({ length: 15 }, (_, i) => `${i ? 'T' : 'Q50 6 '}${(i + 1) * 100} 12`).join('')}V240H0Z`);
function foot() {
  const out = WHO.some((_, i) => !lit(i));
  $('.until span').textContent = !out ? WORDS.dry : left ? WORDS.until : WORDS.under;
  $('.until b').textContent = out && left ? `${Math.floor(left / 60)}:${String(left % 60).padStart(2, '0')}` : '';
}
watch('water', (part) => { const was = water > 0.8; water = part; root.style.setProperty('--water', part); $('.stones')?.classList.toggle('under', part > 0.5); if (was !== part > 0.8) tell(); });
watch('left', (seconds) => { left = seconds; foot(); });

// ---- the hand on the map: it turns it, or opens what it presses
const map = $('.map'); let hand = null;
const angle = (e) => { const r = $('.paper').getBoundingClientRect(); return Math.atan2(e.clientY - r.top, e.clientX - r.left); };
map.addEventListener('pointerdown', (e) => { hand = { from: angle(e), turned, far: 0, x: e.clientX, y: e.clientY, thing: e.target.closest('.things button') }; });
addEventListener('pointermove', (e) => {
  if (!hand) return;
  hand.far = Math.max(hand.far, Math.hypot(e.clientX - hand.x, e.clientY - hand.y)); if (hand.far < 5) return;
  const now = angle(e), by = Math.atan2(Math.sin(now - hand.from), Math.cos(now - hand.from)); hand.from = now; hand.turned += by; share('turned', hand.turned);
});
addEventListener('pointerup', () => { if (hand?.far < 5 && hand.thing) pressed(hand.thing); hand = null; });
addEventListener('pointercancel', () => { hand = null; });
function pressed(thing) { choose(thing.dataset.who); if (thing.dataset.lamp && !lit(+thing.dataset.lamp)) app.seek(+thing.dataset.lamp); }
map.addEventListener('keydown', (e) => { if ((e.code === 'Enter' || e.code === 'Space') && e.target.dataset.who) { e.preventDefault(); pressed(e.target); } });
addEventListener('keydown', (e) => { if (e.code === 'ArrowLeft' || e.code === 'ArrowRight') { e.preventDefault(); share('turned', turned + (e.code === 'ArrowLeft' ? -0.2 : 0.2)); } });
for (const [name, value] of Object.entries({ open: null, turned: 0, said: {}, sought: -1 })) if (!(name in lilyframe.values)) lilyframe.values[name] = value;
