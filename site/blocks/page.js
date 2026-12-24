// The page. Flat, it is an ordinary one, and nothing here draws. Taken with the mouse it is a model that turns; walked into, a world.
import { readPage } from './read.js';
import { Stage } from './stage.js';
import { Glide, KEYS, EYE, SMALLER, view, eyesAt, under } from './camera.js';
import { Visitor } from './walk.js';
import { foot } from './sign.js';
import { strings } from './strings.js';
import { ARRIVE, LEAVE, isRoom, room, say } from './rooms.js';

const $ = (s) => document.querySelector(s), { min, max, abs, hypot, exp, log, atan, atan2, cos, PI } = Math, clamp = (v, a, b) => max(a, min(b, v));
const root = document.documentElement, canvas = $('#world'), veil = $('#veil'), hud = $('#hud'), home = $('.page'), calm = matchMedia('(prefers-reduced-motion: reduce)');
const lang = new URLSearchParams(location.search).get('lang') === 'fr' ? 'fr' : 'en', t = strings[lang];
const WAY = 1.4, SIDE = 1.25, OVER = 1.36, BACK = -0.95; // seconds from one view to another; how far the model turns
let page = home, name = '', W = 0, H = 0, dpr = 1, plan = null, stage = null, visitor = null, stale = true;
let mode = 'flat', heard = mode, pose = null, speed = null, time = 0, last = 0, running = false, slow = 0, quick = 0, tries = 0, lean = null, leaving = null, walked = 0, inView = true;

const hand = { yaw: 0, tilt: 0, toYaw: 0, toTilt: 0 }, glide = new Glide();
say(home, t, lang); root.classList.remove('wait');

// ---- where the camera wants to be, in each view
const flat = () => ({ x: W / 2, y: clamp(scrollY + H / 2, 0, plan.h), z: 0, tilt: 0, yaw: 0, look: 0, size: 0, deep: 0, near: 0, stand: 0 });
const model = () => ({ ...flat(), z: 0.6 * plan.u, yaw: hand.yaw, tilt: hand.tilt, size: log(1 - SMALLER), deep: (1 - SMALLER) / EYE, near: 1 });
const walk = () => eyesAt(visitor.eyes(calm.matches), visitor.turn, visitor.nod, 12.5 * plan.u, H, W);
/** The square one goes to fills the window. */
const into = (b) => ({ ...flat(), x: b.x + b.w / 2, y: b.y + b.h / 2, z: b.high, size: log(max(W / b.w, H / b.h) * 1.05), deep: 0.2 / EYE, near: 1 });
/** A browser that leans the page (Unbound Browser: --relief-near, -x, -y on <html>) turns its plane by itself; told only `near`, the model turns here. */
function hosted() {
  const { near, x, y } = lean;
  if (x === null) return { ...model(), z: 0.6 * plan.u * near, yaw: -0.34 * near, tilt: 0.5 * near, size: log(1 - SMALLER * near), deep: (near * (1 - SMALLER)) / EYE, near };
  const pitch = atan(-y), yaw = atan(x * cos(pitch)); return { ...flat(), near, deep: (1 - SMALLER * near) / (EYE * cos(pitch) * cos(yaw)) };
}
const leans = () => !!lean && lean.x !== null; // (the browser turns the plane itself: then the links of the page are where the pointer is)
const wanted = () => (lean ? hosted() : mode === 'walk' ? walk() : mode === 'model' ? (leaving ? into(leaving) : model()) : flat());

// ---- the world is read from the page, while it is at rest, and again when the page changes
function ready() {
  if (!stale) return true;
  W = root.clientWidth; H = innerHeight; dpr = min(devicePixelRatio || 1, 2);
  try { stage ||= new Stage(canvas); } catch (e) { flatOnly(e.message); return false; }
  const old = visitor && mode === 'walk' && [visitor.x / visitor.wide, visitor.y / visitor.long, visitor.heading];
  plan = readPage(page); stage.set(plan, dpr); stale = false;
  visitor = new Visitor(stage.world, { enter: leave, ring: (x, y, strength) => calm.matches || stage.ring(x * plan.u, y * plan.u, time, strength) });
  if (old) { visitor.stand(old[0] * visitor.wide, old[1] * visitor.long, old[2]); if (!visitor.free()) visitor.stand(...arrive()); }
  return true;
}
/** No WebGL 2: an ordinary page. Unbound Browser can still give it depth, from the same heights. */
function flatOnly(why) {
  if (!root.classList.contains('no-world')) console.warn(`Only the flat page: ${why}`); root.classList.add('no-world'); const u = parseFloat(getComputedStyle(page).gridTemplateColumns);
  for (const e of page.querySelectorAll('.block')) e.dataset.relief = Math.round(min(200, (parseFloat(getComputedStyle(e).getPropertyValue('--high')) || 0) * u));
}
// The graphics card can take its memory back: then the page is flat again, and the world is built anew when it may.
canvas.addEventListener('webglcontextlost', (e) => { e.preventDefault(); stage = null; stale = true; mode = 'flat'; glide.left = pose = speed = leaving = null; root.classList.remove('deep'); tell(); });
canvas.addEventListener('webglcontextrestored', () => prepare());

/** Where a visitor arrives, in squares, and where the eyes go: in front of everything, or before the door they come out of. */
function arrive(from) {
  const { u } = plan, long = plan.h / u, narrow = plan.columns < 12, door = from && stage.world.blocks.find((b) => b.href === `#${from}`);
  if (door) {
    const g = door.gate, way = [[0, 0], [0, 1], [-1, 0], [0, -1], [1, 0]][g ? g.side : 1], at = (i) => (g ? (g.lo[i] + g.hi[i]) / 2 : i ? door.y + door.h : door.x + door.w / 2) / u + way[i] * (narrow ? 0.55 : 1.1);
    return [at(0), at(1), LEAVE[from][+narrow]];
  }
  if (name) { const [x, y, heading, look] = ARRIVE[name][+narrow], a = page.getBoundingClientRect(), b = page.querySelector('.exhibit').getBoundingClientRect(); return [(b.x - a.x + b.width * x) / u, (b.y - a.y + b.height * y) / u, heading, look]; }
  return narrow ? [plan.left / u + 8.23, 24.5, -0.18, 0.05] : [foot(plan).aim / u - 0.07, long + 5, 0]; // (on a phone, beside the pool: the lamp, a door, and the whole name above)
}

/** To another view: one movement of the camera, which can be turned elsewhere on its way. */
function go(next) {
  if (!ready() || leaving || (next === mode && next !== 'model')) return;
  const from = pose || flat(); mode = next; walked = 0;
  if (next === 'walk') visitor.stand(...arrive());
  if (next !== 'model') Object.assign(hand, { toYaw: 0, toTilt: 0 });
  if (calm.matches) glide.left = null; else glide.start(from, wanted(), speed, next === 'model' ? 0.5 : WAY);
  still(); tell(); if (mode !== 'walk' && document.pointerLockElement) document.exitPointerLock();
  wake();
}
/** Puts the camera somewhere at once: for the pictures, and for a page that includes this one. */
function put(next, { yaw = 0, tilt = 0, x, y, heading = 0, look = 0, up = 0 } = {}) {
  if (!ready()) return; mode = next; glide.left = null; leaving = null; Object.assign(hand, { yaw, tilt, toYaw: yaw, toTilt: tilt });
  if (next === 'walk') { visitor.stand(...(x === undefined ? arrive() : [x, y, heading, look])); if (up) visitor.z = visitor.low = up; }
  tell(); wake();
}
const still = () => { visitor.keys.clear(); visitor.stick = [0, 0]; fingers.clear(); hud.classList.remove('thumb'); };
const tell = () => { root.dataset.mode = mode; $('.turn').textContent = t.hud[name ? 'back' : 'turn']; canvas.style.cursor = ''; hud.classList.toggle('told', mode === 'walk' && walked > 2.5); if (heard !== mode) dispatchEvent(new CustomEvent('view', { detail: (heard = mode) })); }; // (`view`: for a page that includes this one)

// ---- the loop: it sleeps when nothing moves
const wake = () => { if (!running) { running = true; last = 0; requestAnimationFrame(frame); } };
function frame(now) {
  const dt = last ? clamp((now - last) / 1000, 0.001, 0.05) : 1 / 60; if (last) pace(now - last); last = now; time += dt;
  const follow = 1 - exp(-dt / 0.036); hand.yaw += (hand.toYaw - hand.yaw) * follow; hand.tilt += (hand.toTilt - hand.tilt) * follow;
  if (mode === 'walk' && !leaving) { const [x, y] = [visitor.x, visitor.y]; for (let n = Math.ceil(dt / 0.017); n > 0; n--) visitor.step(dt / Math.ceil(dt / 0.017)); if (!glide.goes) walked += hypot(visitor.x - x, visitor.y - y); if (walked > 2.5) tell(); }
  const before = pose; glide.step(dt); pose = glide.put(wanted()); speed = before && Object.fromEntries(KEYS.map((k) => [k, (pose[k] - before[k]) / dt]));
  const deep = mode !== 'flat' || glide.goes || !!lean; root.classList.toggle('deep', deep); root.classList.toggle('leans', leans());
  if (deep) { for (let n = 0; n < 2; n++) stage.brighten(); draw(); }
  const moves = glide.goes || !stage.lit || leaving || abs(hand.toYaw - hand.yaw) + abs(hand.toTilt - hand.tilt) > 1e-4 || (mode === 'walk' && (!visitor.still || time - stage.stirred < 7));
  if (!deep) pose = speed = null; if (deep && moves && !document.hidden && inView) requestAnimationFrame(frame); else running = false;
}
const draw = () => { stage.size(W, H, dpr); stage.draw(view(pose, W, H, leans() ? lean : null), pose, time); };
/** Too slow for this graphics card: the picture is drawn a little smaller. When it has been quick for some seconds, it is tried larger again, twice at most. */
function pace(ms) {
  if (ms > 400) return; const spare = stage.cost > 0 && stage.cost < 9; // (the card has time left: something else is slow, and a smaller picture would not help)
  slow = ms > 24 && !spare ? slow + 1 : max(0, slow - 0.34); quick = ms < 20 || spare ? quick + 1 : 0;
  if (slow > 14 && stage.scale > 0.5) { stage.scale = max(0.5, stage.scale * 0.84); slow = quick = 0; } else if (quick > 260 && stage.scale < 1 && tries < 2) { stage.scale = min(1, stage.scale / 0.7); quick = 0; tries++; }
}

// ---- from one page of the museum to another: by a link, or by walking into its light
const paper = (to) => (isRoom(to) ? '#F1F0E8' : '#07161B');
function leave(block) {
  if (leaving || !block.href) return;
  leaving = block; const to = block.href.slice(1), moves = calm.matches ? 0 : 1; if (mode === 'model' && moves) glide.start(pose, into(block), speed, 0.75);
  still(); veil.style.background = paper(to); setTimeout(() => veil.classList.add('on'), mode === 'model' ? 380 * moves : 0);
  setTimeout(() => { history.pushState(null, '', to ? `#${to}` : location.pathname + location.search); turn(to); }, (mode === 'model' ? 760 : 360) * moves); wake();
}
function turn(to) {
  to = isRoom(to) ? to : ''; const from = name; leaving = null; if (to === from) { veil.classList.remove('on'); return; }
  name = to; const next = to ? room(to, t) : home; page.replaceWith(next); page = next; bind(page);
  document.title = to ? `${t.number[to]}, ${t.museum}` : t.museum; $('meta[name=theme-color]').content = paper(to); root.classList.toggle('day', !!to); scrollTo(0, 0); stale = true; glide.left = null; pose = speed = null;
  if (mode === 'walk' && ready()) { for (let n = 0; n < 40; n++) stage.brighten(); visitor.stand(...arrive(from)); wake(); } else { mode = 'flat'; root.classList.remove('deep'); page.querySelector('h1').tabIndex = -1; page.querySelector('h1').focus({ preventScroll: true }); prepare(); if (lean && stage) wake(); }
  tell(); requestAnimationFrame(() => requestAnimationFrame(() => veil.classList.remove('on')));
}
for (const said of ['popstate', 'hashchange']) addEventListener(said, () => turn(location.hash.slice(1)));

// ---- the hand: a drag on the paper or on a block turns the page; on a line of text it selects, as everywhere
const onText = (e) => { const r = page.getBoundingClientRect(), x = e.clientX - r.left, y = e.clientY - r.top; return !e.target.closest('a, button') && plan.words.some((w) => x > w.x - 4 && x < w.x + w.w + 4 && y > w.y && y < w.y + w.h); };
const fingers = new Map(); let held = null;
addEventListener('pointerdown', (e) => {
  if (e.button || leaving || hud.contains(e.target) || (mode === 'flat' && (!ready() || (!pose && e.pointerType === 'mouse' && onText(e))))) return;
  if (mode === 'walk' && e.pointerType !== 'mouse') return thumb(e);
  held = { id: e.pointerId, x: e.clientX, y: e.clientY, x0: e.clientX, y0: e.clientY, far: false };
});
addEventListener('pointermove', (e) => {
  if (mode === 'walk' && document.pointerLockElement === canvas) return face(clamp(e.movementX, -160, 160), clamp(e.movementY, -160, 160), 0.0021);
  if (fingers.has(e.pointerId)) return thumb(e);
  if (!held && mode === 'model' && pose && e.pointerType === 'mouse') { const b = blockAt(e.clientX, e.clientY); canvas.style.cursor = b && (b.href || b.e.matches('.walk')) ? 'pointer' : ''; }
  if (!held || e.pointerId !== held.id || lean) return;
  if (!held.far) {
    const across = abs(e.clientX - held.x0), along = abs(e.clientY - held.y0), finger = e.pointerType !== 'mouse' && mode === 'flat' && !pose; if (hypot(across, along) < (finger ? 9 : 5)) return;
    if (finger && along > across * 0.8) { held = null; return; } // (a finger that goes up or down scrolls, as on any page)
    held.far = true; getSelection().removeAllRanges(); root.classList.add('held'); if (mode === 'flat') go('model');
  }
  const dx = e.clientX - held.x, dy = e.clientY - held.y; held.x = e.clientX; held.y = e.clientY;
  if (mode === 'walk') face(dx, dy, 0.0034); else if (mode === 'model') { hand.toYaw = clamp(hand.toYaw + dx * 0.0042, -SIDE, SIDE); hand.toTilt = clamp(hand.toTilt - dy * 0.0042, BACK, OVER); wake(); }
});
const face = (dx, dy, k) => { visitor.heading += dx * k; visitor.look = clamp(visitor.look - dy * k, -1.35, 1.35); wake(); };
addEventListener('pointerup', (e) => {
  if (fingers.has(e.pointerId)) return thumb(e); if (!held || e.pointerId !== held.id) return;
  const { far } = held; held = null; root.classList.remove('held');
  if (far) { if (mode === 'model' && abs(hand.toYaw) < 0.06 && abs(hand.toTilt) < 0.06) go('flat'); addEventListener('click', quiet, { capture: true, once: true }); setTimeout(() => removeEventListener('click', quiet, true), 60); return; }
  if (mode === 'walk') lend(true); else if (pose && !leans()) { const b = blockAt(e.clientX, e.clientY); if (b?.href) leave(b); else if (b?.e.matches('.walk')) walkIn(); else if (mode === 'model') go('flat'); } // (also while the page is still landing)
});
addEventListener('pointercancel', (e) => { if (fingers.has(e.pointerId)) thumb(e); held = null; root.classList.remove('held'); });
const quiet = (e) => { e.preventDefault(); e.stopPropagation(); }; // (the end of a drag is not a click on the link under it)
addEventListener('dragstart', (e) => e.preventDefault()); addEventListener('wheel', (e) => { if (mode === 'walk') e.preventDefault(); }, { passive: false });

/** The block seen at a point of the window. */
function blockAt(x, y) {
  const { from, dir } = under(view(pose, W, H), pose, W, H, x, y); let best = null, first = 1e9;
  for (const b of stage.world.blocks) { let a = -1e9, z = 1e9; for (let i = 0; i < 3; i++) { const s = (b.lo[i] - from[i]) / (dir[i] || 1e-9), e = (b.hi[i] - from[i]) / (dir[i] || 1e-9); a = max(a, min(s, e)); z = min(z, max(s, e)); } if (a < z && z > 0 && a < first) { first = a; best = b; } }
  return best;
}
/** On a phone: the thumb on the left walks, the one on the right looks around, and a tap jumps. */
function thumb(e) {
  const f = fingers.get(e.pointerId);
  if (e.type === 'pointerdown') { const walks = e.clientX < W * 0.46 && ![...fingers.values()].some((o) => o.walks); fingers.set(e.pointerId, { walks, x: e.clientX, y: e.clientY, far: 0, at: e.timeStamp }); if (walks) { hud.classList.add('thumb'); hud.style.setProperty('--sx', `${e.clientX}px`); hud.style.setProperty('--sy', `${e.clientY}px`); } } else if (e.type === 'pointermove') {
    const dx = e.clientX - f.x, dy = e.clientY - f.y;
    if (f.walks) { const l = max(1, hypot(dx, dy) / 46); visitor.stick = [dx / 46 / l, dy / 46 / l]; hud.style.setProperty('--dx', visitor.stick[0]); hud.style.setProperty('--dy', visitor.stick[1]); wake(); } else { f.far += abs(dx) + abs(dy); f.x = e.clientX; f.y = e.clientY; face(dx, dy, 0.0055); }
  } else { if (f.walks) { visitor.stick = [0, 0]; hud.classList.remove('thumb'); hud.style.setProperty('--dx', 0); hud.style.setProperty('--dy', 0); } else if (e.type === 'pointerup' && f.far < 9 && e.timeStamp - f.at < 280) visitor.jump(); fingers.delete(e.pointerId); wake(); }
}

// ---- the keys, by their place on the keyboard: W A S D is Z Q S D in France
const WALK = new Set(['KeyW', 'KeyA', 'KeyS', 'KeyD', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'ShiftLeft', 'ShiftRight']), LEAN = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] };
addEventListener('keydown', (e) => {
  if (e.metaKey || e.ctrlKey || e.altKey || leaving) return;
  const on = document.activeElement, idle = !on || !on.matches('a, button'); show(e.code, true);
  if (e.code === 'Escape') { if (mode !== 'flat') { e.preventDefault(); go('flat'); } } else if (e.code === 'Enter') { if (idle && mode !== 'walk') { e.preventDefault(); walkIn(); } } else if (mode === 'walk') {
    if (WALK.has(e.code)) { e.preventDefault(); visitor.keys.add(e.code); wake(); } else if (e.code === 'Space') { e.preventDefault(); visitor.jump(); wake(); }
  } else if (LEAN[e.code] && idle && (mode === 'model' || LEAN[e.code][0])) {
    e.preventDefault(); if (mode === 'flat') go('model'); if (mode !== 'model') return;
    hand.toYaw = clamp(hand.toYaw + LEAN[e.code][0] * 0.14, -SIDE, SIDE); hand.toTilt = clamp(hand.toTilt + LEAN[e.code][1] * 0.14, BACK, OVER); wake();
  }
});
addEventListener('keyup', (e) => { show(e.code, false); visitor?.keys.delete(e.code); }); addEventListener('blur', () => visitor?.keys.clear());
document.addEventListener('pointerlockchange', () => { const locked = document.pointerLockElement === canvas; root.classList.toggle('locked', locked); hint(locked ? 'lent' : 'look'); if (!locked && mode === 'walk' && document.hasFocus() && !leaving) go('flat'); });
/** Lends the pointer to the world: the mouse looks around without a button, and Escape gives it back. A browser, or a frame, may refuse. */
let asked = false; const refused = () => asked && hint('drag'); document.addEventListener('pointerlockerror', refused); // (some browsers refuse by this event, others by the promise)
function lend(again) { asked = again; if (!canvas.requestPointerLock) return refused(); try { canvas.requestPointerLock()?.catch?.(refused); } catch { refused(); } }
function walkIn() { go('walk'); if (mode === 'walk' && matchMedia('(pointer:fine)').matches) lend(false); }
/** What each page needs: its button, and the flat view for someone who goes from link to link with the Tab key. */
function bind(p) { p.addEventListener('focusin', () => { if (mode !== 'flat') go('flat'); }); p.querySelector('.walk')?.addEventListener('click', (e) => { e.currentTarget.blur(); walkIn(); }); }
bind(home);

// ---- the few words over the world
hud.innerHTML = `<button class="back" type="button"><span class="to-page">${t.hud.page}</span><span class="to-flat">${t.hud.flat}</span><kbd>${t.hud.keys[2]}</kbd></button><i class="dot"></i><i class="stick"><i></i></i>
<p class="turn"></p><p class="thumbs">${t.hud.thumbs}</p>
<div class="keys"><span><kbd data-key="KeyW"></kbd><kbd data-key="KeyA"></kbd><kbd data-key="KeyS"></kbd><kbd data-key="KeyD"></kbd>${t.hud.walk}</span><span><kbd data-key="ShiftLeft">${t.hud.keys[0]}</kbd>${t.hud.run}</span><span><kbd data-key="Space">${t.hud.keys[1]}</kbd>${t.hud.jump}</span><span class="look"></span></div>`;
const hint = (how) => { $('.look').textContent = t.hud[how]; }; hint(canvas.requestPointerLock ? 'look' : 'drag');

$('.back').addEventListener('click', (e) => { e.currentTarget.blur(); go('flat'); });
const caps = [...hud.querySelectorAll('[data-key]')], show = (code, on) => caps.find((k) => k.dataset.key === code)?.classList.toggle('on', on), letters = (get) => caps.slice(0, 4).forEach((k) => (k.textContent = get(k.dataset.key).toUpperCase()));
letters((code) => (lang === 'fr' ? { KeyW: 'z', KeyA: 'q', KeyS: 's', KeyD: 'd' }[code] : code[3])); navigator.keyboard?.getLayoutMap?.().then((map) => letters((code) => map.get(code) || code[3])).catch(() => {});

// ---- what the browser says: another size, another language, a page that leans
let due = 0;
addEventListener('resize', () => { clearTimeout(due); due = setTimeout(() => { if (root.clientWidth === W && plan && abs(page.getBoundingClientRect().height - plan.h) < 1) { H = innerHeight; if (mode !== 'flat') wake(); return; } stale = true; if (mode === 'flat' && !lean) prepare(); else if (ready()) wake(); }, 140); });
addEventListener('scroll', () => { if (mode !== 'flat' || lean) wake(); }, { passive: true }); document.addEventListener('visibilitychange', () => { if (!document.hidden && (mode !== 'flat' || lean)) wake(); });
new IntersectionObserver(([e]) => { inView = e.isIntersecting; if (inView && (mode !== 'flat' || lean)) wake(); }).observe(canvas); // (for a page that includes this one)
new MutationObserver(() => {
  const said = (n) => { const v = parseFloat(root.style.getPropertyValue(`--relief-${n}`)); return Number.isFinite(v) ? v : null; }, near = said('near'), was = lean;
  lean = near > 0 && mode !== 'walk' ? { near: min(1, near), x: said('x'), y: said('y') ?? 0 } : null; if ((lean || was) && ready()) wake();
}).observe(root, { attributes: true, attributeFilter: ['style'] });
/** While nobody touches the page the world is built and its light worked out, a little at a time: the first movement does not wait. (Not before the page has its letters: it would be built twice.) */
let dressed = false;
function prepare() { if (dressed && ready()) { const some = () => { if (mode === 'flat' && !stale && !document.hidden && stage.brighten()) requestAnimationFrame(some); }; some(); } }
if (isRoom(location.hash.slice(1))) turn(location.hash.slice(1));
Promise.allSettled(['500 40px Fira', '400 16px Fira'].map((f) => document.fonts.load(f))).then(() => { dressed = stale = true; (window.requestIdleCallback || setTimeout)(prepare, { timeout: 500 }); });

window.museum = { go, put, get mode() { return mode; }, get running() { return running; }, get stage() { return stage; }, get visitor() { return visitor; }, get pose() { return pose; } };
