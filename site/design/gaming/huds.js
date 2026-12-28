// The four interfaces. Each is a page over the world and shows nothing but what the world gives it: where the camera looks, how fast it goes,
// where the lamps and the friends are in the picture. `draw(d)`: d comes from gaming.js, sixty times a second.
import { LAMPS, MAP, WATER } from './world.js'
import { ISLANDS, ROUTES, FINISH, PACE, near, clamp, soft } from './flights.js'
// (whole and between quotes, for tools/publish.mjs, which follows the files that a page names)
const PART = '../../home/sections/game/pc/frogs/hud/art/${n}.svg'
const { PI, abs, atan2, hypot, round, sin, cos, max, min } = Math, ROOT = document.documentElement.dataset.root ?? '../../', art = n => `<img src="${PART.replace('../../', ROOT).replace('${n}', n)}" alt="">`, deg = a => a * 180 / PI
const at = (e, x, y) => { e.style.transform = `translate(${x.toFixed(1)}px,${y.toFixed(1)}px)` }, show = (e, on) => { if (e.on !== on) { e.on = on; e.classList.toggle('off', !on) } }, say = (e, v) => { if (e.said !== v) e.textContent = e.said = v }
const from = html => { const t = document.createElement('template'); t.innerHTML = html; return t.content.firstElementChild }

/** A strip of the horizon: letters, ticks, and where each lamp is. */
const compass = (t, marks) => `<div class="compass"><div class="strip">${[-2, -1, 0, 1, 2, 3, 4, 5, 6].map(i => `<b style="left:${i * 270}px">${t.winds[(i + 8) % 4]}</b>`).join('')}</div>${marks ? LAMPS.map(() => '<i></i>').join('') : ''}<u></u></div>`
const turnCompass = (e, d) => { const w = e.offsetWidth_ ??= e.offsetWidth, k = 3, a = deg(near(d.turn)); const x = w / 2 - a * k; e.firstElementChild.style.transform = `translateX(${x.toFixed(1)}px)`; e.style.setProperty('--at', (x % 45).toFixed(1) + 'px'); e.querySelectorAll('i').forEach((m, i) => { const l = LAMPS[i], b = deg(near(atan2(l.x + .5 - d.eye[0], d.eye[2] - l.z - .5) - d.turn)) * k; m.style.transform = `translateX(${(w / 2 + clamp(b, -w / 2 + 12, w / 2 - 12)).toFixed(1)}px)`; m.classList.toggle('lit', d.lamps[i] > .5) }) }

export const huds = {
  adventure(t) {
    const e = from(`<section class="hud adventure">${compass(t, true)}<div class="task"><p>${t.task}</p><div><ol>${LAMPS.map(() => `<li>${art('lantern')}</li>`).join('')}</ol><b><span class="count">0</span>/5</b></div></div>
      <div class="aim"><i><svg viewBox="-20 -20 40 40"><circle r="15"/><circle class="part" r="15" pathLength="1"/></svg>${art('lantern')}</i><p></p></div>
      <div class="life"><div>${art('lotus')}<b>100</b></div><span><i></i></span></div><ol class="bag">${['lantern', 'orange', 'plank', 'net', 'whistle'].map((n, i) => `<li class="${i ? '' : 'held'}">${art(n)}${n === 'orange' ? '<small>3</small>' : ''}</li>`).join('')}</ol><i class="hurt"></i></section>`)
    const $ = s => e.querySelector(s), aim = $('.aim'), dots = [...e.querySelectorAll('.task li')], part = $('.part')
    return { e, health: 100, oranges: 3, draw(d) {
      turnCompass($('.compass'), d); const lit = d.lamps.filter(v => v > .5).length; dots.forEach((n, i) => n.classList.toggle('lit', d.lamps[i] > .5)); say($('.count'), String(lit))
      say($('.life b'), String(round(this.health))); $('.life i').style.transform = `scaleX(${(this.health / 100).toFixed(3)})`; say($('small'), String(this.oranges))
      const l = LAMPS[0], p = d.spot(l.light), away = hypot(l.x + .5 - d.eye[0], l.z + .5 - d.eye[2]), works = d.scene === 'adventure'; show(aim, works && !!p && p[2] > 0 && d.t < 10.4); if (!p || !works) return
      at(aim, p[0] * d.W, p[1] * d.H); const k = clamp((d.t - 7.5) / 1.1, 0, 1); part.style.strokeDashoffset = 1 - k; aim.classList.toggle('near', away < 4.6); aim.classList.toggle('left', p[0] * d.W > d.W - 170); aim.classList.toggle('done', d.lamps[0] > .3); say(aim.lastElementChild, d.lamps[0] > .3 ? t.lit : away < 4.6 ? t.light : round(away) + t.meters)
    } }
  },
  flight(t) {
    const tape = (name, unit, side) => `<div class="tape ${side}"><p>${name}</p><div><ol>${Array.from({ length: 13 }, (_, i) => `<li>${(side === 'left' ? 120 - i * 10 : 24 - i * 2)}</li>`).join('')}</ol></div><b><span></span><small>${unit}</small></b></div>`
    const e = from(`<section class="hud flight">${compass(t)}<b class="course"></b>${tape(t.speed, t.kmh, 'left')}${tape(t.height, 'm', 'right')}<div class="path"><svg viewBox="-60 -20 120 40" width="120" height="40"><circle r="8"/><path d="M-46 0H-8M8 0H46M0-8V-17"/></svg></div><div class="level"><i></i><i></i><i></i></div>${LAMPS.map((_, i) => `<div class="mark"><i></i><p>${t.target(i + 1)}<b></b></p></div>`).join('')}</section>`)
    const $ = s => e.querySelector(s), marks = [...e.querySelectorAll('.mark')], left = $('.left'), right = $('.right'), tall = 34; let kept = null, taken = []
    /** What is written already, where no name may lie. */
    const written = d => { if (kept === d.W * 1e4 + d.H) return taken; kept = d.W * 1e4 + d.H; return taken = [left, right, $('.compass'), $('.course'), $('.path')].map(n => [n.offsetLeft - 14, n.offsetTop - 40, n.offsetLeft + n.offsetWidth + 14, n.offsetTop + n.offsetHeight + 14]) }
    return { e, draw(d) {
      turnCompass($('.compass'), d); say($('.course'), String((round(deg(d.turn)) % 360 + 360) % 360).padStart(3, '0') + '°')
      say(left.querySelector('b span'), String(round(d.speed))); left.querySelector('ol').style.transform = `translateY(${((d.speed / 10 - 12) * tall).toFixed(1)}px)`; const h = d.eye[1] - WATER; say(right.querySelector('b span'), h.toFixed(1).replace('.', t.kmh && t.winds[3] === 'O' ? ',' : '.')); right.querySelector('ol').style.transform = `translateY(${((h / 2 - 12) * tall).toFixed(1)}px)`
      $('.level').style.transform = `translateY(${(d.nod * d.H * .87).toFixed(1)}px)`
      const put = [], mid = $('.path').offsetLeft + 60; [...marks.keys()].sort((a, b) => (d.spot(LAMPS[a].light)?.[2] ?? 1e9) - (d.spot(LAMPS[b].light)?.[2] ?? 1e9)).forEach(i => { const m = marks[i], p = d.spot(LAMPS[i].light), on = !!p && p[0] > .04 && p[0] < .96 && p[1] > .1 && p[1] < .95; show(m, on); if (!on) return; at(m, p[0] * d.W, p[1] * d.H); m.classList.toggle('lit', d.lamps[i] > .5); const X = p[0] * d.W, Y = p[1] * d.H; m.classList.toggle('away', [left, right].some(n => X + 16 > n.offsetLeft && X - 16 < n.offsetLeft + n.offsetWidth && Y + 16 > n.offsetTop && Y - 16 < n.offsetTop + n.offsetHeight)); m.classList.toggle('mute', put.some(([x, y]) => abs(X - x) < 130 && abs(Y - y) < 48) || X > d.W - 130 || written(d).some(([a, b, c, f]) => X + 24 < c && X + 130 > a && Y - 14 < f && Y + 34 > b) || [-74, 0, 74].some(k => { const y = d.H * .5 + d.nod * d.H * .87 + k; return Y - 14 < y && Y + 34 > y && X + 24 < mid + 105 && X + 130 > mid - 105 })); put.push([X, Y]); say(m.querySelector('b'), round(p[2]) + t.meters); m.style.setProperty('--s', clamp(620 / p[2], 18, 64).toFixed(0) + 'px') })
    } }
  },
  race(t) {
    const e = from(`<section class="hud race"><div class="table"><p>${t.board}</p><ol>${LAMPS.map((l, i) => `<li style="--own:${l.colour}"><b></b>${art(l.who)}<span>${t.names[i]}</span><small></small></li>`).join('')}</ol></div><div class="finish"><p>${t.left}</p><b></b></div><div class="line"><i></i>${LAMPS.map(l => `<span style="--own:${l.colour}">${art(l.who)}</span>`).join('')}</div>${LAMPS.map((l, i) => `<div class="flag" style="--own:${l.colour}"><b></b>${t.names[i]}</div>`).join('')}</section>`)
    const $ = s => e.querySelector(s), rows = [...e.querySelectorAll('.table li')], flags = [...e.querySelectorAll('.flag')], dots = [...e.querySelectorAll('.line span')]
    return { e, draw(d) {
      const xs = d.pads.map(p => p.x), order = xs.map((x, i) => i).sort((a, b) => xs[b] - xs[a]), first = xs[order[0]]
      order.forEach((i, n) => { const r = rows[i]; if (r.rank !== n) { r.classList.toggle('up', r.rank > n); r.rank = n; r.style.setProperty('--n', n); r.classList.toggle('first', !n) } say(r.firstElementChild, String(n + 1)); if (d.tick || !r.lastElementChild.said) say(r.lastElementChild, n ? t.gap((first - xs[i]) / PACE) : t.lead_); say(flags[i].firstElementChild, String(n + 1)); dots[i].style.left = clamp((xs[i] + 8) / (FINISH + 8) * 100, 0, 100).toFixed(2) + '%'; dots[i].style.zIndex = n ? i === 4 ? 6 : 5 - n : 7; dots[i].classList.toggle('face', !n || i === 4) })
      say($('.finish b'), max(0, round(FINISH - first)) + t.meters); $('.line i').style.transform = `scaleX(${clamp((first + 8) / (FINISH + 8), 0, 1).toFixed(4)})`
      // two names never cover each other: the one behind goes up, always in the same order, whoever leads. On a phone it stays away, and nothing lies on the table
      const put = [], crosses = (x, y, w) => put.some(([a, b, v]) => x < a + v + 6 && a < x + w + 6 && abs(y - b) < 30); [4, 3, 2, 1, 0].forEach(i => { const f = flags[i], p = d.pads[i], s = d.spot([p.x, p.y + 1.95, p.z]), on = !!s && s[0] > -.05 && s[0] < 1.05 && !(d.narrow && (s[1] * d.H < 282 || crosses(s[0] * d.W, s[1] * d.H, f.wide ?? 100))); show(f, on); if (!on) return; const x = s[0] * d.W, wide = f.wide ??= f.offsetWidth || undefined; let up = 0; if (!d.narrow) for (let k = 0; k < 4; k++) for (const [a, b, w] of put) if (x < a + w + 8 && a < x + (wide ?? 100) + 8 && abs(s[1] * d.H - up - b) < 36) up = s[1] * d.H - b + 37; f.up = f.up === undefined ? up : f.up + (up - f.up) * .14; put.push([x, s[1] * d.H - up, wide ?? 100]); at(f, x, s[1] * d.H - f.up) })
    } }
  },
  board(t) {
    const COLOURS = { g: '#2F9E63', h: '#38B073', k: '#49C486', p: '#C98F52', s: '#7F93B2' }
    const e = from(`<section class="hud board"><ul class="goods"><li>${art('lamp')}<b>5</b>${t.lamps}</li><li>${art('lily')}<b>5</b>${t.friends}</li><li>${art('plank')}<b>12</b>${t.planks}</li></ul><svg class="ground"><path class="way"/><path class="way"/><path class="ring"/></svg><div class="name"></div>
      <div class="unit"><div></div><p><b></b>${t.shines}</p><ul>${['lantern', 'plank', 'whistle'].map((n, i) => `<li title="${t.acts[i]}">${art(n)}</li>`).join('')}</ul></div><div class="small"><canvas width="312" height="264"></canvas>${LAMPS.map(l => `<i style="--own:${l.colour}"></i>`).join('')}</div><svg class="hand" viewBox="0 0 24 28" width="26" height="30"><path d="M3 2v20l5.200-4.600 3.500 8 3.900-1.700-3.500-7.800 7-.6z"/></svg></section>`)
    const $ = s => e.querySelector(s), x = $('canvas').getContext('2d'); MAP.forEach((row, z) => [...row].forEach((c, i) => { if (c !== ' ') { x.fillStyle = COLOURS[c]; x.fillRect(i * 6, z * 6, 6, 6) } }))
    const ways = e.querySelectorAll('.way'), ring = $('.ring'), dots = [...e.querySelectorAll('.small i')], name = $('.name'), hand = $('.hand'), PICK = [[0, .9], [3, 4.3], [4, 7.7]], unit = $('.unit'); let picked = -1
    const line = (d, points) => { let s = ''; for (const p of points) { const q = d.spot(p); if (!q) return ''; s += (s ? 'L' : 'M') + (q[0] * d.W).toFixed(1) + ' ' + (q[1] * d.H).toFixed(1) } return s }
    return { e, draw(d) {
      let n = 0; while (n < 2 && d.t > PICK[n + 1][1]) n++; const [i, since] = PICK[n], [cx, cz, r] = ISLANDS[i], grow = soft((d.t - since) / .5), R = r * (1.25 - .25 * grow)
      if (picked !== i) { picked = i; const you = i === 4; name.textContent = you ? t.isleYou : t.isle(t.names[i]); unit.querySelector('div').innerHTML = art(LAMPS[i].who); unit.querySelector('b').textContent = t.names[i]; unit.querySelector('p').lastChild.textContent = you ? t.shinesYou : t.shines; for (const k of [unit, name]) { k.classList.remove('new'); void k.offsetWidth; k.classList.add('new') } }
      ring.setAttribute('d', line(d, Array.from({ length: 49 }, (_, k) => [cx + R * cos(k / 24 * PI), WATER + .05, cz + R * sin(k / 24 * PI)])) + 'Z'); ring.style.opacity = grow
      const top = d.spot([cx, 4.6, cz - r * .2]); if (top) at(name, top[0] * d.W, top[1] * d.H)
      ROUTES.forEach(([k, to], j) => { const p = d.pads[k]; ways[j].setAttribute('d', line(d, Array.from({ length: 13 }, (_, m) => [p.x + (to[0] - p.x) * m / 12, WATER + .05, p.z + (to[1] - p.z) * m / 12]))); ways[j].style.strokeDashoffset = -d.t * 14 })
      const next = PICK[min(n + 1, 2)], go = n < 2 ? soft((d.t - next[1] + 1) / .9) : 0, a = d.spot([cx + 2, 1, cz + 2]), b = d.spot([ISLANDS[next[0]][0] + 2, 1, ISLANDS[next[0]][1] + 2]); if (a && b) at(hand, (a[0] + (b[0] - a[0]) * go) * d.W, (a[1] + (b[1] - a[1]) * go) * d.H)
      d.pads.forEach((p, k) => { dots[k].style.left = clamp(p.x / 52 * 100, 2, 98).toFixed(2) + '%'; dots[k].style.top = clamp(p.z / 44 * 100, 2, 98).toFixed(2) + '%' })
    } }
  },
}
