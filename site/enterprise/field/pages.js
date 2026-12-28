// The three pages of the example: the chart of the control room, the turbine on the technician's tablet, the alert on the phone of whoever is on duty.
// A wind farm at sea, invented, as all its figures are.
import { number } from '../../home/pond/apps/tools.js'
const { min, max, round } = Math
export const WORDS = {
  en: { farm: 'Bay wind farm', all: 'Farm output', wind: 'Wind', one: n => `Turbine ${n}`, box: 'Gearbox', power: 'Power', turns: 'Rotor', limit: 'Limit', less: 'Reduce to 60%', full: 'Back to full power', mine: 'I’ll take it', taken: 'Taken care of', fine: 'Nothing to report', of: 'turbines running', hot: 'Gearbox too hot', cools: 'Cooling down', ok: 'Running normally', shore: 'Harbour', hub: 'Substation', today: 'Output today', duty: 'On duty', pick: 'Turbine', screens: ['Control room', 'Technician’s tablet', 'Phone of the person on duty'], said: { less: n => `Turbine ${n} reduced to 60%.`, full: n => `Turbine ${n} back to full power.`, mine: n => `Turbine ${n}: taken care of.` } },
  fr: { farm: 'Parc de la Baie', all: 'Production du parc', wind: 'Vent', one: n => `Éolienne ${n}`, box: 'Multiplicateur', power: 'Puissance', turns: 'Rotor', limit: 'Seuil', less: 'Réduire à 60\u00a0%', full: 'Remettre à pleine puissance', mine: 'Je m’en occupe', taken: 'Prise en charge', fine: 'Rien à signaler', of: 'éoliennes en marche', hot: 'Multiplicateur trop chaud', cools: 'La température baisse', ok: 'Marche normale', shore: 'Port', hub: 'Poste en mer', today: 'Production du jour', duty: 'Astreinte', pick: 'Éolienne', screens: ['Poste de contrôle', 'Tablette du technicien', 'Téléphone d’astreinte'], said: { less: n => `Éolienne ${n} réduite à 60\u00a0%.`, full: n => `Éolienne ${n} remise à pleine puissance.`, mine: n => `Éolienne ${n}\u00a0: prise en charge.` } },
}
export const LIMIT = 75
/** Where each turbine stands on the chart, in pixels of it. */
const SPOTS = Array.from({ length: 12 }, (_, i) => { const r = i / 4 | 0, c = i % 4; return [214 + c * 112 + r * 22, 98 + r * 92 - c * 13] }), HUB = [168, 236]
const blades = r => [0, 120, 240].map(a => `<path transform="rotate(${a})" d="M-1.300 0L-.5 ${-r}L.7 ${-r}L1.700 0Z"/>`).join('')
const cable = r => { const row = SPOTS.slice(r * 4, r * 4 + 4); return `M${HUB}L${row.map(p => p.join(' ')).join('L')}` }
const DAY = [41, 44, 48, 47, 52, 58, 63, 61, 66, 71, 75, 74, 78, 81, 80, 84, 86]
/** The curve of a list of values in a box, as a path; `low` and `high` are the values of its bottom and of its top. */
const curve = (l, w, h, low, high) => l.map((v, i) => `${i ? 'L' : 'M'}${(i / (l.length - 1) * w).toFixed(1)} ${(h - (max(low, min(high, v)) - low) / (high - low) * h).toFixed(1)}`).join('')

export function pages(lang) {
  const w = WORDS[lang], n = (v, d = 1) => number(v, lang, d), deg = v => n(round(v), 0) + '\u00a0°C', make = (kind, i, html) => { const e = document.createElement('section'); e.className = 'wind ' + kind; e.setAttribute('aria-label', w.screens[i]); e.innerHTML = html; return e }
  const heat = h => `<svg class="heat" viewBox="0 0 300 ${h}" preserveAspectRatio="none" aria-hidden="true"><path class="top" d="M0 ${(h - (LIMIT - 52) / 32 * h).toFixed(1)}H300"/><path class="under"/><path class="line"/></svg>`
  const room = make('room', 0, `<header><b>${w.farm}</b><p>${w.wind} <strong>${n(9.4)} m/s</strong></p><p>${w.all} <strong class="sum"></strong></p></header>
<div class="chart"><svg viewBox="0 0 640 440" preserveAspectRatio="xMidYMid slice" aria-hidden="true"><path fill="#D3E3EA" d="M0 0H640V440H0Z"/><path fill="#C3D8E2" d="M118 0C96 90 190 128 214 196S246 330 330 372 520 392 640 356V0Z"/><path fill="#B2CCD9" d="M286 0C250 74 330 112 372 160S420 272 500 292 590 286 640 262V0Z"/><path fill="#A2C0D0" d="M470 0C440 60 502 84 536 122S590 190 640 186V0Z"/>
<g fill="none" stroke="#fff" stroke-opacity=".6"><path d="M118 0C96 90 190 128 214 196S246 330 330 372 520 392 640 356M286 0C250 74 330 112 372 160S420 272 500 292 590 286 640 262M470 0C440 60 502 84 536 122S590 190 640 186"/><path stroke-dasharray="2 5" d="M0 110H640M0 220H640M0 330H640M160 0V440M320 0V440M480 0V440"/></g>
<path fill="#F1ECE0" stroke="#C9BFA8" stroke-width="1.500" d="M-4 148C26 150 34 176 58 190S70 226 92 244 96 282 122 300 160 352 154 384 178 420 186 444H-4Z"/>
<g fill="none" stroke="#35627A" stroke-width="2.200" stroke-linejoin="round">${[0, 1, 2].map(r => `<path d="${cable(r)}"/>`).join('')}<path stroke-width="4" d="M${HUB}L100 268"/></g><rect x="${HUB[0] - 12}" y="${HUB[1] - 12}" width="24" height="24" rx="4" fill="#12313E"/><path d="M${HUB[0] + 2} ${HUB[1] - 7}l-6 8h4l-2 6 6-8h-4z" fill="#fff"/><circle cx="98" cy="269" r="6" fill="#12313E"/><g class="names"><text x="110" y="290">${w.shore}</text><text x="${HUB[0]}" y="${HUB[1] + 32}" text-anchor="middle">${w.hub}</text></g></svg>
<div class="spots" role="radiogroup" aria-label="${w.pick}">${SPOTS.map(([x, y], i) => `<button type="button" role="radio" data-v="${i}" aria-checked="false" style="left:${x / 6.4}%;top:${y / 4.4}%"><i><svg viewBox="-12 -12 24 24" aria-hidden="true"><g transform="rotate(${i * 37})">${blades(11)}</g></svg></i><b>${i + 1}</b></button>`).join('')}</div>
<figure><figcaption>${w.today}</figcaption><svg viewBox="0 0 300 46" preserveAspectRatio="none" aria-hidden="true"><path class="under" d="${curve(DAY, 300, 46, 20, 90)}V46H0Z"/><path class="line" d="${curve(DAY, 300, 46, 20, 90)}"/></svg></figure></div>
<aside><h4 class="one"></h4><p class="state"></p><p class="hot"><strong></strong><span>${w.box}</span></p><div class="plot">${heat(96)}<span>${w.limit} ${deg(LIMIT)}</span></div><dl><div><dt>${w.power}</dt><dd class="power"></dd></div><div><dt>${w.turns}</dt><dd class="turns"></dd></div></dl><button type="button" class="act"></button></aside>`)
  // inside the nacelle: the hub, the slow shaft, the gearbox, the fast shaft, the generator, on the tower
  const inside = `<svg class="inside" viewBox="0 0 420 206" aria-hidden="true"><path d="M206 160h52l10 46h-72z" fill="#D9E1E4"/><path d="M96 46h258q22 0 26 22l6 58q2 26-24 26H112q-20 0-20-20V66z" fill="#fff" stroke="#8FA4AD" stroke-width="2.500"/><path d="M112 140h256" stroke="#C6D1D6" stroke-width="7" stroke-linecap="round"/>
<g fill="#C3CED3" stroke="#7E949D" stroke-width="2"><path d="M88 64q-44 4-50 36 6 32 50 36z"/><rect x="88" y="90" width="78" height="20"/><rect x="118" y="80" width="18" height="52" rx="3"/><rect x="250" y="95" width="34" height="10"/><rect x="284" y="66" width="74" height="68" rx="7"/></g><path d="M300 78v44M314 78v44M328 78v44M342 78v44" stroke="#7E949D" stroke-width="2"/><g class="blade" fill="#EDF1F2" stroke="#8FA4AD" stroke-width="2"><path d="M52 74L58 -6h12l4 78z"/><path d="M52 126l6 84h12l4-82z"/></g>
<g class="box"><rect x="164" y="62" width="88" height="76" rx="9"/><circle class="gear a" cx="194" cy="100" r="21"/><circle class="gear b" cx="229" cy="100" r="13"/></g></svg>`
  const slate = make('slate', 1, `<header><h4 class="one"></h4><p class="state"></p></header>${inside}<p class="hot"><strong></strong><span>${w.box}</span></p><div class="plot">${heat(110)}<span>${w.limit} ${deg(LIMIT)}</span></div><button type="button" class="act"></button>`)
  const phone = make('phone', 2, `<header><b>${w.duty}</b><span>${w.farm}</span></header><div class="card"><i class="lamp"></i><h4 class="told"></h4><p class="hot"><strong></strong><span class="why"></span></p><button type="button" class="take">${w.mine}</button></div><p class="up"><strong>12</strong> ${w.of}</p><p class="up"><strong class="sum"></strong> ${w.all}</p>`)
  const els = [room, slate, phone], all = s => els.flatMap(e => [...e.querySelectorAll(s)]), put = (list, v) => { for (const e of list) if (e.textContent !== v) e.textContent = v }
  const at = { sum: all('.sum'), one: all('.one'), state: all('.state'), hot: els.map(e => e.querySelector('.hot strong')), power: all('.power'), turns: all('.turns'), act: all('.act'), told: all('.told'), why: all('.why'), take: all('.take'), spots: [...room.querySelectorAll('.spots button')], heats: all('.heat'), gears: all('.gear') }
  return {
    els, at, w,
    /** Everything the three pages say, from one state. */
    show({ park, sel, bad, taken, sum }) {
      const t = park[sel], a = bad == null ? null : park[bad], cools = a && a.limit < 1, look = i => i === bad ? cools ? 'cools' : 'warns' : ''
      put(at.sum, n(sum) + ' MW'); put(at.one, w.one(sel + 1)); put(at.state, sel === bad ? cools ? w.cools : w.hot : w.ok); put([at.hot[0], at.hot[1]], deg(t.heat)); put(at.power, n(t.power) + ' MW'); put(at.turns, n(t.turns) + (lang === 'fr' ? ' tr/min' : ' rpm')); put(at.act, t.limit < 1 ? w.full : w.less)
      put(at.told, a ? w.one(bad + 1) : w.fine); put(at.why, a ? cools ? w.cools : w.hot : ''); put([at.hot[2]], a ? deg(a.heat) : ''); put(at.take, taken ? w.taken : w.mine); at.take[0].disabled = taken || !a
      for (const e of [room, slate]) e.dataset.look = look(sel); phone.dataset.look = a ? look(bad) : ''
      at.spots.forEach((b, i) => { const l = look(i); if (b.dataset.look !== l) b.dataset.look = l; const say = `${w.one(i + 1)}, ${deg(park[i].heat)}`; if (b.ariaLabel !== say) b.ariaLabel = say })
    },
    plot(list) { at.heats.forEach((s, i) => { const h = i ? 110 : 96, d = curve(list, 300, h, 52, 84); s.querySelector('.line').setAttribute('d', d); s.querySelector('.under').setAttribute('d', d + `V${h}H0Z`) }) },
  }
}
