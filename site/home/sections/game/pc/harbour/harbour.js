// The harbour's page. The game gives values (ground, lamps, boats, place, tide, said, sought) and keeps what was done on any screen (open, day, turned).
// The page asks the game: call(who), seek(lamp), share(name, value). README.md says what each one is.
const { watch, app } = lilyframe;
const root = document.documentElement, $ = (s, e = document) => e.querySelector(s), $$ = (s, e = document) => [...e.querySelectorAll(s)];
const TINTS = { nour: '#A79BFF', basile: '#2CCDBB', ines: '#FFC42B', theo: '#7FB2FF', mint: '#7FE0A8' }, WHO = Object.keys(TINTS), NAMES = { nour: 'Nour', basile: 'Basile', ines: 'Inès', theo: 'Théo', mint: 'Mint' };
const lang = new URLSearchParams(location.search).get('lang') === 'fr' ? 'fr' : 'en';

const WORDS = {
  en: {
    title: 'Five Lamps Harbour', chart: 'Chart of the harbour. Drag it to turn it.',
    out: ['Everybody is home', 'One boat still out', 'Two boats still out', 'Three boats still out', 'Four boats still out', 'Five boats still out'],
    left: { nour: 'Went out to count the stars.', basile: 'Went out to try his new anchor.', ines: 'Went out for oranges.', theo: 'Went out to fly his kite.', mint: 'Went out without a raincoat.' },
    home: { nour: 'Home. She counted 214 stars.', basile: 'Home. The anchor holds.', ines: 'Home, with a crate of oranges.', theo: 'Home, without the kite.', mint: 'Home, soaked, and very happy.' },
    call: (name) => `Call ${name}`, find: { nour: 'Find her lamp', basile: 'Find his lamp', ines: 'Find her lamp', theo: 'Find his lamp', mint: 'Find her lamp' },
    quote: (words) => `“${words}”`, high: ['High water tonight', 'High water tomorrow'], at: ['23:47', '12:12'], day: ['Tomorrow', 'Tonight'],
    word: { none: 'Light a lamp, and one of them comes home.', nour: 'Nour is back. I kept her some soup.', basile: 'Basile is back. His anchor is on my foot.', ines: 'Inès is back. Oranges for everyone, all week.', theo: 'Théo is back. The kite went on alone.', mint: 'Mint is back. She has all my towels.', all: 'They are all here. I am going to bed.', high: 'The water is nearly full. Stay on the boards.' },
  },
  fr: {
    title: 'Port des Cinq Lampes', chart: 'Carte du port. Faites-la glisser pour la tourner.',
    out: ['Tout le monde est rentré', 'Un bateau encore en mer', 'Deux bateaux encore en mer', 'Trois bateaux encore en mer', 'Quatre bateaux encore en mer', 'Cinq bateaux encore en mer'],
    left: { nour: 'Partie compter les étoiles.', basile: 'Parti essayer son ancre neuve.', ines: 'Partie chercher des oranges.', theo: 'Parti faire voler son cerf-volant.', mint: 'Partie sans son ciré.' },
    home: { nour: 'Rentrée. Elle a compté 214 étoiles.', basile: 'Rentré. L’ancre tient bien.', ines: 'Rentrée, avec une caisse d’oranges.', theo: 'Rentré, sans le cerf-volant.', mint: 'Rentrée, trempée et ravie.' },
    call: (name) => `Appeler ${name}`, find: { nour: 'Voir sa lampe', basile: 'Voir sa lampe', ines: 'Voir sa lampe', theo: 'Voir sa lampe', mint: 'Voir sa lampe' },
    quote: (words) => `« ${words} »`, high: ['Pleine mer ce soir', 'Pleine mer demain'], at: ['23 h 47', '12 h 12'], day: ['Demain', 'Ce soir'],
    word: { none: 'Allumez une lampe, et l’un d’eux rentrera.', nour: 'Nour est rentrée. Je lui ai gardé de la soupe.', basile: 'Basile est rentré. Son ancre est sur mon pied.', ines: 'Inès est rentrée. Des oranges pour tous.', theo: 'Théo est rentré. Son cerf-volant, non.', mint: 'Mint est rentrée. Elle a toutes mes serviettes.', all: 'Ils sont tous là. Je vais me coucher.', high: 'La mer est presque pleine. Restez au sec.' },
  },
}[lang];

root.lang = lang; document.title = $('h1').textContent = WORDS.title; $('.chart').setAttribute('aria-label', WORDS.chart);
const share = (name, value) => app.share(name, value);

// ---- the chart: the ground of the game, drawn once around the middle of the map
const MIDDLE = [26, 21];
let lamps = [], boats = [], said = {}, open = null, last = null, tide = 0, heading = 0, turned = 0;
/** Where something of the game lies on the chart, in metres from its middle; what is far out at sea is brought a little nearer. */
const lie = ([x, z]) => { const a = x - MIDDLE[0], b = z - MIDDLE[1], r = Math.hypot(a, b), k = r > 26 ? (26 + (r - 26) * 0.24) / r : 1; return [a * k, b * k]; };
watch('ground', (rows) => {
  const squares = (kinds) => rows.flatMap((row, z) => [...row].map((c, x) => (kinds.includes(c) ? `M${x - MIDDLE[0]} ${z - MIDDLE[1]}h1v1h-1z` : ''))).join(''), dry = squares('ghkp');
  $('.paper').innerHTML = `<svg viewBox="-50 -50 100 100"><path class="deep" d="${dry}"/><path class="shallow" d="${dry}"/><path class="stones" d="${squares('s')}"/><path class="boards" d="${squares('p')}"/><path class="land" d="${squares('ghk')}"/><path class="way" d=""/><path class="north" d="M2 -6.500L4.200 0L2 -1.500L-.2 0Z"/></svg>`;
  draw();
});

// ---- the lamps, the boats and you lie on it
const LAMP = '<svg viewBox="0 0 24 66"><circle cx="12" cy="16" r="19"/><path d="M8 0H16V4H8ZM2 4H22V8H2ZM3 24H21V28H3ZM10 28H14V66H10Z"/><path class="glass" d="M5 8H19V24H5Z"/></svg>';
const BOAT = (tint) => `<svg viewBox="8 16 84 68"><path class="line" d="M50 18L73 57H90L73 82H27L10 57H27Z"/><path fill="${tint}" d="M50 18L73 55H27Z"/><path class="hull" d="M10 59H90L73 82H27Z"/></svg>`;
const ME = '<svg viewBox="0 0 34 38"><path fill="#2B2838" d="M17 0L34 38L17 31L0 38Z"/><path fill="#fff" d="M17 8L28 32L17 27L6 32Z"/></svg>';
$('.things').innerHTML = WHO.map((who, i) => `<button class="lamp" data-who="${who}" data-lamp="${i}" aria-label="${WORDS.find[who]}, ${NAMES[who]}">${LAMP}</button>`).join('') + WHO.map((who) => `<button class="boat" data-who="${who}" aria-label="${NAMES[who]}">${BOAT(TINTS[who])}</button>`).join('') + `<i class="me">${ME}</i>`;
const marks = { lamps: $$('.lamp'), boats: $$('.boat'), me: $('.me') };
const put = (e, [x, z]) => { e.style.left = `calc(var(--metre) * ${x.toFixed(2)})`; e.style.top = `calc(var(--metre) * ${z.toFixed(2)})`; };

const lit = (i) => !!lamps[i]?.[2], first = () => WHO[Math.max(0, WHO.findIndex((_, i) => !lit(i)))];
watch('lamps', (all) => {
  const now = all.findIndex((l, i) => l[2] && !lit(i)), fresh = lamps.length && now >= 0; lamps = all;
  if (fresh) last = WHO[now]; else if (!all.some((l) => l[2])) last = null;
  all.forEach((l, i) => { put(marks.lamps[i], lie(l)); marks.lamps[i].classList.toggle('lit', !!l[2]); });
  tell(); draw();
});
watch('boats', (all) => { boats = all; all.forEach((b, i) => put(marks.boats[i], lie(b))); draw(); });
watch('place', ([x, z, turn]) => { put(marks.me, lie([x, z])); $('svg', marks.me).style.transform = `rotate(${(turn + turned).toFixed(3)}rad)`; heading = turn; });
watch('turned', (angle = 0) => { turned = angle; root.style.setProperty('--turned', `${angle.toFixed(3)}rad`); $('svg', marks.me).style.transform = `rotate(${(heading + angle).toFixed(3)}rad)`; });
watch('sought', (n) => marks.lamps.forEach((e, i) => { e.classList.remove('asked'); if (i === n) { void e.offsetWidth; e.classList.add('asked'); } }));
/** The way the open boat will take: a line from it to its lamp. */
function draw() {
  const i = WHO.indexOf(open ?? first()), way = $('.way'); if (!way || !boats[i] || !lamps[i]) return;
  const [a, b] = lie(boats[i]), [c, d] = lie(lamps[i]), l = Math.hypot(c - a, d - b) || 1, k = 3.4 / l;
  way.setAttribute('d', lit(i) || l < 9 ? '' : `M${(a + (c - a) * k).toFixed(1)} ${(b + (d - b) * k).toFixed(1)}L${(c - (c - a) * k * 0.4).toFixed(1)} ${(d - (d - b) * k * 0.4).toFixed(1)}`);
}

// ---- the sheet: the five friends, one of them open
$('.faces').innerHTML = WHO.map((who) => `<li><button data-who="${who}" aria-label="${NAMES[who]}" style="--tint:${TINTS[who]}"><img src="../hud/art/${who}.svg" alt=""><svg class="water" viewBox="0 0 96 19" preserveAspectRatio="none"><path d="M0 5Q6 0 12 5T24 5T36 5T48 5T60 5T72 5T84 5T96 5V20H0Z"/></svg></button></li>`).join('');
function tell() {
  const out = WHO.filter((_, i) => !lit(i)).length, who = open ?? first(), i = WHO.indexOf(who), back = lit(i), text = $('.friend p');
  $('h2').textContent = WORDS.out[out];
  $$('.faces button').forEach((b, k) => { b.classList.toggle('home', lit(k)); b.classList.toggle('open', k === i); });
  marks.boats.forEach((b, k) => { b.classList.toggle('chosen', k === i); b.style.zIndex = k === i ? 1 : ''; });
  $('.friend').style.setProperty('--tint', TINTS[who]); $('h3').textContent = NAMES[who];
  text.textContent = back ? WORDS.home[who] : said[who] ? WORDS.quote(said[who]) : WORDS.left[who]; text.classList.toggle('says', !back && !!said[who]);
  $('.call').textContent = WORDS.call(NAMES[who]); $('.find').textContent = WORDS.find[who];
  for (const b of $$('.friend button')) b.classList.toggle('home', back);
  $('blockquote').textContent = WORDS.word[!out ? 'all' : tide > 0.8 ? 'high' : last ?? 'none'];
}
watch('open', (who) => { open = who ?? null; tell(); draw(); });
watch('said', (all) => { said = all || {}; tell(); });
const choose = (who) => share('open', who);
$('.faces').addEventListener('click', (e) => { const b = e.target.closest('button'); if (b) choose(b.dataset.who); });
$('.call').addEventListener('click', () => app.call(open ?? first()));
$('.find').addEventListener('click', () => app.seek(WHO.indexOf(open ?? first())));

// ---- the sea in front, and the two high waters
$('.sea path').setAttribute('d', `M0 12${Array.from({ length: 26 }, (_, i) => `${i ? 'T' : 'Q25 2 '}${(i + 1) * 50} 12`).join('')}V240H0Z`);
watch('tide', (part) => { const was = tide > 0.8; tide = part; root.style.setProperty('--tide', part); $('.stones')?.classList.toggle('under', part > 0.5); if (was !== part > 0.8) tell(); });
watch('day', (n = 0) => { $('.high span').textContent = WORDS.high[n]; $('.high b').textContent = WORDS.at[n]; $('.day span').textContent = WORDS.day[n]; $('.day').classList.toggle('tomorrow', n === 1); $('.day').dataset.n = n; });
$('.day').addEventListener('click', () => share('day', 1 - $('.day').dataset.n));

// ---- the hand on the chart: it turns it, or opens what it presses
const chart = $('.chart'); let hand = null;
const angle = (e) => { const r = $('.paper').getBoundingClientRect(); return Math.atan2(e.clientY - r.top, e.clientX - r.left); };
chart.addEventListener('pointerdown', (e) => { hand = { from: angle(e), turned, far: 0, x: e.clientX, y: e.clientY, thing: e.target.closest('.things button') }; });
addEventListener('pointermove', (e) => {
  if (!hand) return;
  hand.far = Math.max(hand.far, Math.hypot(e.clientX - hand.x, e.clientY - hand.y)); if (hand.far < 5) return;
  const now = angle(e), by = Math.atan2(Math.sin(now - hand.from), Math.cos(now - hand.from)); hand.from = now; hand.turned += by; share('turned', hand.turned);
});
addEventListener('pointerup', () => { if (hand?.far < 5 && hand.thing) pressed(hand.thing); hand = null; });
addEventListener('pointercancel', () => { hand = null; });
function pressed(thing) { choose(thing.dataset.who); if (thing.dataset.lamp && !lit(+thing.dataset.lamp)) app.seek(+thing.dataset.lamp); }
chart.addEventListener('keydown', (e) => { if ((e.code === 'Enter' || e.code === 'Space') && e.target.dataset.who) { e.preventDefault(); pressed(e.target); } });
addEventListener('keydown', (e) => { if (e.code === 'ArrowLeft' || e.code === 'ArrowRight') { e.preventDefault(); share('turned', turned + (e.code === 'ArrowLeft' ? -0.2 : 0.2)); } });
for (const [name, value] of Object.entries({ open: null, day: 0, turned: 0, said: {}, sought: -1 })) if (!(name in lilyframe.values)) lilyframe.values[name] = value;
