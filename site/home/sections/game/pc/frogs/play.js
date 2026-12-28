// The rules of Five Lamps. The water rises for two and a half minutes; five frogs sleep on lily pads, far out. A lamp that is lit brings the flies, and the flies bring a frog.
// This file knows nothing of the interface: it gives values to a page and calls its functions, as any game would (`hud` below).
const { sin, cos, atan2, hypot, min, max, exp, abs, sqrt, floor, round, ceil, tanh, PI } = Math
const clamp = (v, a, b) => max(a, min(b, v)), turned = (a) => atan2(sin(a), cos(a)), ease = (t) => 1 - (1 - t) ** 3
export const FLOOD = 150, FULL = 0.94
const EYES = 1.5, BODY = 0.27, STEP = 0.68, WALK = 3.3, RUN = 5.4, REACH = 2.5
export const KINDS = ['lantern', 'orange', 'plank', 'net', 'whistle']
/** Something that hangs on the head: it stays behind, comes back, goes a little too far, and is at rest in less than half a second. */
class Weight { at = 0; pace = 0; pull(to, dt) { const n = ceil(dt / 0.004), h = dt / n; for (let i = 0; i < n; i++) { this.pace += ((to - this.at) * 196 - this.pace * 15.4) * h; this.at += this.pace * h } } }

export class Play {
  /** `hud`: { set(name, value), call(name, ...arguments) }, the page over the game. `t`: the words. `done`: told when a game ends. */
  constructor(world, hud, t) { Object.assign(this, { world, hud, t, rings: new Float32Array(40), ring_: 0, time: 0, keys: new Set(), stick: [0, 0], alone: true, wants: [] }); this.begin() }

  begin() {
    const { world } = this, { x, z, heading } = world.start
    for (const i of this.laid || []) { world.top[i.cell] = i.was; world.kind[i.cell] = i.kind }
    Object.assign(this, { soon: [], x: x + 0, z, y: 1, vy: 0, vx: 0, vz: 0, floor: true, heading, look: -0.03, turn: heading, nod: -0.03, low: 1, way: 0, sway: 0, health: 100, water: 0, clock: 0, lamps: [0, 0, 0, 0, 0], lit: [], bag: { lantern: 1, orange: 0, plank: 0, net: 0, whistle: 1 }, hand: 0, thrust: 0, busy: null, wet: 0, laid: [], decks: [], told: {}, over: null, route: null, pause: 5, gaze: null, moved: false })
    // By itself, the game first looks over the pond, from the moon to the first lamp.
    if (this.alone) { const l = world.lamps[0]; this.heading = this.turn = heading - 0.34; this.look = this.nod = 0.05; this.gaze = [l.x, l.z, 0.9, 0.34] }
    this.hang = { turn: new Weight(), tilt: new Weight(), fall: new Weight() }; this.was = [this.turn, this.nod]; this.head = [0, 0, 0, 0]; this.frost = 0
    this.pads = world.lamps.map((l) => ({ who: l.who, x: l.from[0], y: -0.1, z: l.from[1], turn: atan2(l.stop[0] - l.from[0], l.stop[1] - l.from[1]) + PI, lean: 0, roll: 0, out: true, power: 1, way: -1 }))
    this.finds = world.finds.map(([kind, x, z]) => ({ kind, x, z, y: 1, base: max(0.42, world.high(floor(x), floor(z))), taken: false }))
    this.wisps = [[20.4, 28.2], [11.5, 19.5], [30, 14.5]].map(([x, z], i) => ({ x, z, home: [x, z], y: 1.4, turn: i, power: 0, rest: 6 + i * 5, seed: i * 2.1 }))
    const { hud, t } = this; hud.call('clear'); hud.set('ground', world.map); hud.set('over', null); hud.set('ask', null); this.share(true)
  }

  // ---- what the interface is told
  share(all) {
    const { hud } = this, now = { head: this.head, cold: round(this.frost * 50) / 50, health: round(this.health), hand: this.hand, bag: KINDS.map((kind) => [kind, this.bag[kind], this.t.objects[kind]]), lamps: this.world.lamps.map((l, i) => [l.x + 0.5, l.z + 0.5, this.lit.includes(i)]), left: max(0, Math.ceil(FLOOD - this.clock)), water: round(this.water / FULL * 200) / 200, place: [round(this.x * 50) / 50, round(this.z * 50) / 50, round(this.turn * 200) / 200], pads: this.pads.map((b) => [round(b.x * 10) / 10, round(b.z * 10) / 10]) }, aim = this.aim()
    now.aim = aim && { text: aim.text, part: this.busy ? round(min(1, this.busy.t / this.busy.all) * 50) / 50 : 0 }
    const was = all ? {} : this.shared || {}; for (const k in now) { const s = JSON.stringify(now[k]); if (was[k] !== s) { hud.set(k, now[k]); was[k] = s } } this.shared = was
  }
  say(note) { this.hud.call('notify', note) }

  // ---- the ground
  under(x, z, y, step) { let h = -2; for (const [a, b] of [[0.16, 0.16], [-0.16, 0.16], [0.16, -0.16], [-0.16, -0.16]]) { const v = this.world.high(floor(x + a), floor(z + b)); if (v <= y + step && v > h) h = v } return h }
  ring(x, z, strength) { this.rings.set([x, z, this.time, strength], this.ring_ * 4); this.ring_ = (this.ring_ + 1) % 10 }
  ahead(d) { return [this.x + sin(this.turn) * d, this.z - cos(this.turn) * d] }
  facing(x, z) { return abs(turned(atan2(x - this.x, -(z - this.z)) - this.turn)) }

  /** What the hand would do now, on what is in front. First of all, does something here want it? Each of `wants` is asked with the game, and
   *  answers null, or { text, act, at }: the words, what to call, and the place in the world where the words stand. */
  aim() {
    if (this.over) return null; const { t } = this; for (const ask of this.wants) { const a = ask(this); if (a) return a }
    for (const [i, l] of this.world.lamps.entries()) if (!this.lit.includes(i) && hypot(l.x + 0.5 - this.x, l.z + 0.5 - this.z) < REACH && this.facing(l.x + 0.5, l.z + 0.5) < 0.75) return { do: 'lamp', i, text: t.aim.lamp }
    const kind = KINDS[this.hand]
    if (kind === 'net' && this.bag.net) for (const w of this.wisps) if (w.power > 0.4 && hypot(w.x - this.x, w.z - this.z) < 3 && this.facing(w.x, w.z) < 0.6) return { do: 'wisp', w, text: t.aim.wisp }
    if (kind === 'orange' && this.bag.orange && this.health < 100) return { do: 'eat', text: t.aim.eat }
    if (kind === 'plank' && this.bag.plank) { const cell = this.gap(); if (cell) return { do: 'plank', cell, text: t.aim.plank } }
    if (kind === 'whistle' && this.lit.length < 5) return { do: 'call', text: t.aim.call }
    return null
  }
  /** The first square of water in front of the feet. */
  gap() { for (let d = 0.6; d < 2.6; d += 0.2) { const [x, z] = this.ahead(d).map(floor), h = this.world.high(x, z); if (h > this.y + STEP) return null; if (h < this.water - 0.02 && x >= 0 && z >= 0 && x < this.world.wide && z < this.world.long) return [x, z] } return null }

  /** The one action. */
  act() {
    if (this.over) { if (this.over.t > 1.5 && !this.alone) this.again = true; return } if (this.busy) return; const a = this.aim(), kind = KINDS[this.hand]; if (a?.act) { a.act(this); return } this.thrust = 1
    if (a?.do === 'lamp') { this.take(0); this.busy = { t: 0, all: 0.55, i: a.i } }
    else if (a?.do === 'wisp') { a.w.power = 0; a.w.rest = 26; this.ring(a.w.x, a.w.z, 1); this.say({ kind: 'found', what: 'net', title: this.t.caught[0], text: this.t.caught[1] }) }
    else if (a?.do === 'eat') { this.bag.orange--; this.health = min(100, this.health + 30) }
    else if (a?.do === 'plank') { const [x, z] = a.cell, cell = z * this.world.wide + x; this.bag.plank--; this.laid.push({ cell, was: this.world.top[cell], kind: this.world.kind[cell] }); this.world.kind[cell] = 'd'; this.decks.push({ x: x + 0.5, z: z + 0.5, y: this.water + 0.16, turn: 0, cell }); this.ring(x + 0.5, z + 0.5, 1.2) }
    else if (kind === 'whistle') this.call()
  }
  /** The whistle: a friend still out there tells where a dark lamp is. */
  call() {
    this.ring(this.x, this.z, 1.6); const out = this.world.lamps.map((l, i) => ({ l, i, d: hypot(l.x - this.x, l.z - this.z) })).filter((o) => !this.lit.includes(o.i)).sort((a, b) => a.d - b.d); if (!out.length || this.time - (this.called ?? -9) < 4) return; this.called = this.time
    const { l, i } = out[0], a = atan2(l.x - this.x, -(l.z - this.z)), who = (out[1] || out[0]).l.who; this.later(0.9, () => { this.say({ kind: 'message', who, title: this.t.names[who], text: this.t.hears(this.t.winds[(round(a / (PI / 4)) + 8) % 8]) }); this.hud.call('seek', i) })
  }
  take(i) { if (i === this.hand || this.over) return; this.hand = (i + 5) % 5; this.lift = 1 }
  next(way) { let i = this.hand; do i = (i + way + 5) % 5; while (!this.bag[KINDS[i]]); this.take(i) }
  later(s, f) { (this.soon ||= []).push({ at: this.time + s, f }) }
  jump() { if (this.floor && !this.over) { this.vy = 4.1; this.floor = false } }
  hurt(n, from) { const a = from === undefined ? null : turned(from - this.turn); if (a === null) this.hang.fall.pace += 5; else { this.hang.turn.pace += sin(a) * 22; this.hang.tilt.pace -= cos(a) * 12 } this.health = max(0, this.health - n); this.hud.call('hurt', from === undefined ? null : round(turned(from - this.turn) * 57.3)); if (this.health <= 0) this.saved() }
  /** Nobody drowns here: Lily has a long reed. */
  saved() { const last = this.lit.at(-1), l = last === undefined ? null : this.world.lamps[last]; Object.assign(this, { health: 55, x: l ? l.x + 1.6 : this.world.start.x, z: l ? l.z + 1.4 : this.world.start.z - 4, y: 1.2, vx: 0, vz: 0, wet: 0, route: null }); this.hud.call('blink'); this.say({ kind: 'message', who: 'lily', title: this.t.names.lily, text: this.t.pulled }) }

  /** The answer to a message: what the page calls when one presses F or G, or touches it. */
  answer(id, n) { const { t } = this; const a = t.talks[id]?.replies[n]; if (!a) return; if (a.gift) { this.bag.orange++; this.later(1, () => this.say({ kind: 'found', what: 'orange', title: t.objects.orange, text: t.from(t.names.ines) })) } if (a.seek) this.hud.call('seek', -1); if (a.says) this.later(1.3, () => this.say({ kind: 'message', who: t.talks[id].who, title: t.names[t.talks[id].who], text: a.says })) }
  talk(id) { const k = this.t.talks[id]; this.say({ kind: 'message', id, who: k.who, title: this.t.names[k.who], text: k.text, answers: k.replies.map((r) => r.text) }); if (this.alone) this.later(4.4, () => this.alone && this.hud.call('pick', 0)) }

  // ---- one step of time
  step(dt) {
    this.time += dt; const { world, t, hud } = this
    for (const s of (this.soon || []).filter((s) => s.at <= this.time)) { this.soon.splice(this.soon.indexOf(s), 1); s.f() }
    if (this.over) { this.over.t += dt; if (this.alone && this.over.t > 8) this.again = true } else { this.clock = min(FLOOD, this.clock + dt); if (this.clock >= FLOOD && this.lit.length < 5) this.finish(false) /* (all are lit: they are on their way, and the water waits) */ }
    this.water = FULL * this.clock / FLOOD; for (const d of this.decks) { d.y = this.water + 0.17 + 0.012 * sin(this.time * 1.4 + d.x); world.top[d.cell] = d.y }
    if (this.alone) this.steer(dt); this.walk(dt); this.others(dt); this.weigh(dt)
    if (this.busy) { this.busy.t += dt; const l = world.lamps[this.busy.i]; if (hypot(l.x + 0.5 - this.x, l.z + 0.5 - this.z) > REACH + 0.5) this.busy = null; else if (this.busy.t >= this.busy.all) { this.light(this.busy.i); this.busy = null } }
    this.lit.forEach((i) => { this.lamps[i] = min(1, this.lamps[i] + dt * 1.6) })
    // the first words, and what the water has to say
    const once = (key, when, f) => { if (when && !this.told[key]) { this.told[key] = true; f() } }
    once('hello', this.clock > 2.2 && !this.over, () => this.talk('hello')); once('orange', this.lit.length === 2 && this.clock > 12 && !this.over, () => this.later(5, () => this.over || this.talk('orange')))
    once('stones', this.clock > FLOOD * 0.33, () => this.say({ kind: 'water', title: t.stones[0], text: t.stones[1] })); once('high', this.clock > FLOOD * 0.8 && !this.over, () => this.say({ kind: 'water', title: t.soon[0], text: t.soon[1] }))
    this.eye = [this.x, this.low + EYES + 0.035 * this.sway * abs(sin(this.way * 2.1)), this.z]; this.eye[0] += cos(this.turn) * 0.022 * this.sway * cos(this.way * 2.1); this.eye[2] += sin(this.turn) * 0.022 * this.sway * cos(this.way * 2.1)
    // the hand: it sways with the steps, goes forward when it acts, goes down and up again when it changes (or when `stow` says, from 0 to 1, that the other hand holds something)
    this.thrust = max(0, this.thrust - dt * 3.2); this.lift = max(0, (this.lift || 0) - dt * 4.5); const kind = KINDS[this.hand], push = sin(this.thrust * PI), sizes = { lantern: 0.36, orange: 0.32, plank: 0.3, net: 0.3, whistle: 0.34 }, down = { lantern: -0.5, orange: -0.44, plank: -0.42, net: -0.6, whistle: -0.36 }
    const stow = this.stow || 0; this.held = this.bag[kind] && stow < 0.97 ? { kind, at: [0.6 + 0.012 * this.sway * cos(this.way * 2.1), down[kind] - (this.lift + stow * 1.8) * 0.5 + push * 0.07 - 0.012 * this.sway * abs(sin(this.way * 2.1)) - this.nod * 0.03, 0.96 + push * 0.16], turn: { whistle: 1.05, plank: 0.7, net: 0.3 }[kind] ?? 0.45, lean: { net: -0.28 }[kind] ?? 0, size: sizes[kind] } : null
    this.glow = (1.15 + (kind === 'lantern' ? 1.35 * (1 - stow) : 0)) * (1 + 0.04 * sin(this.time * 7) * sin(this.time * 3.1)); this.share()
  }

  /** The page over the game has a weight. One turns: it stays behind, then comes back. Walking sways it, in a jump it floats, on landing it
   *  nods, a blow pushes it away. Four numbers from -1 to 1 say where it is, and the page does the rest. */
  weigh(dt, still) {
    if (!(dt > 0)) return; const { hang, was, sway, way } = this, pace = (v, full) => (still ? 0 : tanh(v / dt / full))
    hang.turn.pull(pace(turned(this.turn - was[0]), 2.6), dt); hang.tilt.pull(pace(this.nod - was[1], 2), dt); hang.fall.pull(still || this.floor ? 0 : clamp(this.vy * 0.15, -0.6, 0.6), dt); this.was = [this.turn, this.nod]
    // (The steps and the falls count less while one turns: together they never go past 1.)
    const a = clamp(hang.turn.at, -1, 1), b = clamp(hang.tilt.at, -1, 1); this.head = this.calm ? [0, 0, 0, 0] : [a, b, 0.24 * sway * sin(way * 2.1 - 0.6) * (1 - abs(a)), clamp(hang.fall.at + 0.12 * sway * sin(way * 4.2) + (this.floats ? 0.12 * sin(this.time * 1.7) : 0), -1, 1) * (1 - abs(b))].map((v) => round(v * 500) / 500)
    this.frost += ((this.floats && !this.over ? 1 : 0) - this.frost) * (1 - exp(-dt * (this.floats ? 0.7 : 0.45)))
  }

  walk(dt) {
    const { keys, world } = this, has = (...all) => all.some((k) => keys.has(k)); let up = 0, side = 0, pace = WALK
    if (this.alone) { up = this.gait || 0 } else if (!this.over) { up = (has('KeyW', 'ArrowUp') ? 1 : 0) - (has('KeyS', 'ArrowDown') ? 1 : 0) - this.stick[1]; side = (has('KeyD') ? 1 : 0) - (has('KeyA') ? 1 : 0) + this.stick[0]; this.heading += ((has('ArrowRight') ? 1 : 0) - (has('ArrowLeft') ? 1 : 0)) * dt * 2.3; if (has('ShiftLeft', 'ShiftRight') || hypot(...this.stick) > 0.97) pace = RUN; if (up || side) this.moved = true }
    const l = max(1, hypot(up, side)), floats = this.floats; pace *= floats ? 0.5 : this.y < this.water - 0.12 ? 0.78 : 1; up *= pace / l; side *= pace / l
    const soft = 1 - exp(-dt / 0.03); this.turn += (this.heading - this.turn) * soft; this.nod += (this.look - this.nod) * soft
    const s = sin(this.turn), c = cos(this.turn), grip = 1 - exp(-dt * (this.floor || floats ? 9 : 2)); this.vx += (s * up + c * side - this.vx) * grip; this.vz += (-c * up + s * side - this.vz) * grip
    const from = [this.x, this.z], step = floats ? 1.75 : STEP; this.x += this.vx * dt; this.z += this.vz * dt
    for (let round_ = 0; round_ < 2; round_++) for (let b = -1; b <= 1; b++) for (let a = -1; a <= 1; a++) {
      const cx = floor(this.x) + a, cz = floor(this.z) + b, lamp = world.lamps.some((l) => l.x === cx && l.z === cz); if (!lamp && world.high(cx, cz) <= this.y + step) continue
      const pad = lamp ? 0.2 : 0, nx = clamp(this.x, cx + pad, cx + 1 - pad), nz = clamp(this.z, cz + pad, cz + 1 - pad), dx = this.x - nx, dz = this.z - nz, d = hypot(dx, dz); if (d < BODY && d > 1e-5) { this.x = nx + dx / d * BODY; this.z = nz + dz / d * BODY }
    }
    this.x = clamp(this.x, -9, world.wide + 9); this.z = clamp(this.z, -9, world.long + 6); if (dt > 0) { this.vx = (this.x - from[0]) / dt; this.vz = (this.z - from[1]) / dt }
    // up and down: the ground, or the water, in which one floats with the shoulders out
    const base = this.under(this.x, this.z, this.y, step), swim = base < this.water - 0.62, level = swim ? this.water - 0.66 : base; this.vy -= 11 * dt; this.y += this.vy * dt
    if (this.y <= level || (this.floor && this.y - level < STEP && this.vy <= 0)) { if (!this.floor && this.vy < -1.5) this.hang.fall.pace -= max(-14, this.vy * 3); if (!this.floor && this.vy < -2 && level < this.water) this.ring(this.x, this.z, 1.6); if (swim && !this.floats) { this.ring(this.x, this.z, 1.8); this.wet = 0 } this.y = level; this.vy = 0; this.floor = true; this.floats = swim } else { this.floor = false; if (this.y > this.water) this.floats = false }
    this.low += (this.y - this.low) * (1 - exp(-dt * (this.floats ? 5 : 12))); const gone = hypot(this.x - from[0], this.z - from[1]); this.way += this.floor && !this.floats ? gone : 0; this.sway += ((this.floor && !this.floats ? min(1, gone / (dt || 1) / WALK) : 0) - this.sway) * (1 - exp(-dt * 7))
    if (this.y < this.water - 0.03 && (this.trail = (this.trail || 0) + gone) > 0.75) { this.trail = 0; this.ring(this.x + this.vx * 0.16, this.z + this.vz * 0.16, 0.75) }
    // deep water is cold; beside a lit lamp one gets warm again
    if (this.floats && !this.over) { const n = floor(this.wet += dt); if (n > (this.cold || 0)) this.hurt(7); this.cold = n } else { this.wet = this.cold = 0; if (this.health < 100 && this.lit.some((i) => hypot(world.lamps[i].x - this.x, world.lamps[i].z - this.z) < 4)) this.health = min(100, this.health + dt * 5) }
    if (!this.over) for (const f of this.finds) if (!f.taken && hypot(f.x - this.x, f.z - this.z) < 0.95 && abs(f.base - this.y) < 1.2) this.find(f)
  }
  find(f) { const { t } = this, n = f.kind === 'plank' ? 3 : 1; f.taken = true; this.bag[f.kind] += n; this.say({ kind: 'found', what: f.kind, title: n > 1 ? `${n} ${t.many[f.kind]}` : t.objects[f.kind], text: t.found[f.kind] }) }

  light(i) {
    const { world, t } = this, l = world.lamps[i], left = 4 - this.lit.length; this.lit.push(i); this.later(2.6, () => { this.pads[i].way = 0 }); this.say({ kind: 'lamp', title: t.lamp, text: left ? t.left(left) : t.none })
    this.later(6.8, () => { if (this.pads[i].way >= 0) this.say({ kind: 'friend', who: l.who, title: t.back(t.names[l.who]), text: t.saw[l.who] }) }); if (!left) this.later(8, () => this.finish(true))
  }
  finish(won) { if (this.over) return; const n = this.lit.length; this.over = { won, t: 0 }; this.hud.set('over', { won, title: won ? this.t.won : this.t.lost(n), text: won ? this.t.time(this.clock) : this.t.high, again: this.alone ? this.t.play : this.t.again, friends: this.lit.map((i) => this.world.lamps[i].who) }) }

  others(dt) {
    const { world, time } = this
    for (const f of this.finds) { f.y = max(f.base, this.water) + 0.32 + 0.07 * sin(time * 1.9 + f.x) }
    this.pads.forEach((b, i) => {
      const l = world.lamps[i]; b.y = this.water - 0.12 + 0.05 * sin(time * 1.1 + i); b.roll = 0.045 * sin(time * 0.9 + i * 2); b.lean = 0.025 * sin(time * 1.3 + i)
      b.power = 1 + 2.4 * exp(-1.1 * (time - (b.called ?? -99))) // (called from the marsh's page: there is light on the lily pad)
      // Far out it goes round and round, looking for a light; then it comes in, and turns along the bank.
      if (b.way < 0) { const a = time * 0.05 + i * 1.7; b.x = l.from[0] + cos(a) * 3; b.z = l.from[1] + sin(a) * 3; b.turn = -a + PI } else { b.way = min(1, b.way + dt / 9); const k = ease(b.way), [mx, mz] = l.stop, dx = mx - l.from[0], dz = mz - l.from[1]; b.x = l.from[0] + dx * k; b.z = l.from[1] + dz * k; b.turn = atan2(-dx, -dz) + 0.9 * max(0, (b.way - 0.55) / 0.45) ** 2; if (b.way < 0.92 && (b.trail = (b.trail || 0) + dt) > 0.7) { b.trail = 0; this.ring(b.x, b.z, 0.9) } }
    })
    for (const w of this.wisps) {
      if ((w.rest -= dt) > 0) { w.power = max(0, w.power - dt * 3); w.x = w.home[0]; w.z = w.home[1]; continue }
      w.power = min(1, w.power + dt * 0.8); w.y = max(1.1, this.water + 0.7) + 0.55 + 0.16 * sin(time * 1.7 + w.seed); w.turn = time * 0.7 + w.seed
      const d = hypot(this.x - w.x, this.z - w.z), safe = this.lit.some((i) => hypot(world.lamps[i].x - this.x, world.lamps[i].z - this.z) < 4.5), to = d < 6.5 && !safe && !this.over ? [this.x, this.z, 1.25] : [w.home[0] + 2.4 * sin(time * 0.31 + w.seed), w.home[1] + 1.8 * cos(time * 0.23 + w.seed), 0.7]
      const dx = to[0] - w.x, dz = to[1] - w.z, l = hypot(dx, dz) || 1, v = min(to[2], l) * dt; w.x += dx / l * v; w.z += dz / l * v
      if (d < 0.8 && w.power > 0.6 && !this.over) { w.power = 0; w.rest = 16; this.ring(w.x, w.z, 0.8); this.hurt(18, atan2(w.x - this.x, -(w.z - this.z))); if (!this.told.wisp) { this.told.wisp = true; this.say({ kind: 'wisp', title: this.t.wisp[0], text: this.t.wisp[1] }) } }
    }
  }

  // ---- the game playing by itself: the shortest dry way to the next lamp, walked like somebody who has time
  steer(dt) {
    this.gait = 0; if (this.over) { this.heading += dt * 0.12; this.look += (0.02 - this.look) * dt; return } if ((this.pause -= dt) > 0) { if (this.gaze) { const [x, z, up, quick = 1.5] = this.gaze; this.face(x, z, up, dt, quick) } return } this.gaze = null
    if (!this.route) { const thing = this.finds.filter((f) => !f.taken && f.base - this.water > -0.4).map((f) => ({ f, way: this.path([floor(f.x), floor(f.z)], 0) })).filter((o) => o.way && o.way.length < 10).sort((a, b) => a.way.length - b.way.length)[0]; if (thing) { this.goal = -1; this.thing = thing.f; this.route = thing.way; this.at = 0 } }
    if (this.goal === -1 && (!this.thing || this.thing.taken)) { this.goal = null; this.route = null }
    if (!this.route) { const dark = this.world.lamps.map((l, i) => ({ i, way: this.lit.includes(i) ? null : this.path([l.x, l.z]) })).filter((o) => o.way).sort((a, b) => a.way.length - b.way.length); if (!dark.length) return; this.goal = dark[0].i; this.route = dark[0].way; this.at = 0 }
    const l = this.goal === -1 ? null : this.world.lamps[this.goal], d = l ? hypot(l.x + 0.5 - this.x, l.z + 0.5 - this.z) : 99, wisp = this.wisps.find((w) => w.power > 0.6 && hypot(w.x - this.x, w.z - this.z) < 3.4)
    if (wisp && this.bag.net) { this.take(3); this.face(wisp.x, wisp.z, wisp.y - 1.9, dt, 5); if (this.aim()?.do === 'wisp' && this.facing(wisp.x, wisp.z) < 0.25) { this.act(); this.pause = 0.7 } return }
    if (this.health < 72 && this.bag.orange && !this.busy) { this.take(1); if (!this.lift) { this.act(); this.pause = 0.6 } return }
    if (d < 2.1) { this.face(l.x + 0.5, l.z + 0.5, 1.1, dt, 3.4); if (!this.busy && this.facing(l.x + 0.5, l.z + 0.5) < 0.12) { this.take(0); if (!this.lift) { this.act(); const i = this.goal; this.route = null; this.pause = 8.6; this.later(3.4, () => { this.gaze = [(l.stop[0] + l.from[0] * 0.3) / 1.3, (l.stop[1] + l.from[1] * 0.3) / 1.3, 0]; if (this.bag.net) this.later(2.6, () => this.alone && this.take(3)) }) } } return }
    // (He looks at the farthest place of his way that he can walk to in a straight line.)
    for (let k = min(this.route.length - 1, this.at + 9); k > this.at; k--) if (hypot(this.route[k][0] - this.x, this.route[k][1] - this.z) < 0.9) { this.at = k; break }
    let far = this.at; for (let k = this.at + 1; k < min(this.route.length, this.at + 9); k++) if (this.clear(this.route[k])) far = k
    const [gx, gz] = this.route[far], off = this.facing(gx, gz); this.face(gx, gz, -0.12 + 0.2 * sin(this.time * 0.4), dt, 2.6); this.gait = 0.86 * max(0, 1 - off / 1.1); if (hypot(this.vx, this.vz) < 0.25 && off < 0.3) { if ((this.stuck = (this.stuck || 0) + dt) > 1.2) { this.stuck = 0; this.route = null } } else this.stuck = 0
  }
  face(x, z, up, dt, quick) { const a = turned(atan2(x - this.x, -(z - this.z)) - this.heading), k = 1 - exp(-dt * quick); this.heading += a * k; this.look += (clamp(atan2(up, max(1.5, hypot(x - this.x, z - this.z))), -0.4, 0.5) - this.look) * k }
  dry(x, z) { return this.world.high(x, z) >= this.water - 0.45 && this.world.high(x, z) > 0.2 }
  clear([x, z]) { const d = hypot(x - this.x, z - this.z), n = Math.ceil(d / 0.25); let y = this.y; for (let i = 1; i <= n; i++) for (const o of [-0.3, 0.3]) { const px = this.x + (x - this.x) * i / n - (z - this.z) / d * o, pz = this.z + (z - this.z) * i / n + (x - this.x) / d * o, h = this.world.high(floor(px), floor(pz)); if (!this.dry(floor(px), floor(pz)) || h - y > STEP || this.world.lamps.some((l) => l.x === floor(px) && l.z === floor(pz))) return false; if (o > 0) y = h } return true }
  path([gx, gz], beside = 1) {
    const { wide, long } = this.world, start = floor(this.z) * wide + floor(this.x), from = new Map([[start, -1]]), line = [start]
    for (let q = 0; q < line.length; q++) { const i = line[q], x = i % wide, z = floor(i / wide); if (abs(x - gx) + abs(z - gz) === beside) { const way = []; for (let k = i; k !== -1; k = from.get(k)) way.unshift([k % wide + 0.5, floor(k / wide) + 0.5]); return way }
      for (const [a, b] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) { const X = x + a, Z = z + b, k = Z * wide + X; if (X < 0 || Z < 0 || X >= wide || Z >= long || from.has(k) || !this.dry(X, Z) || abs(this.world.high(X, Z) - this.world.high(x, z)) > STEP || this.world.lamps.some((l) => l.x === X && l.z === Z)) continue; from.set(k, i); line.push(k) } }
    return null
  }
}
