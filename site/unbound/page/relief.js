// The body of a function run in a page the user leans (relief.cjs): it gives back what is told each step. The elements in
// view stand above the page, each kind at its own height: seen from the side, a thing is moved by its height times how
// far the page leans, shows its thickness on that side, and its shadow stays below. All of it is taken off at the end.
// Where a page may shape its own depth (told.own), an element with `data-relief` (its height in points, or nothing) is
// raised too, and these CSS properties say how, each on its element: --relief-height, --relief-thickness (points),
// --relief-side (a colour), --relief-style (solid, glass, floating, bare), --relief-shadow (0 to 100). With `data-relief`
// on <html>, the page also reads there how it is seen, at each step: --relief-x, --relief-y (how far a thing one point
// high is moved), --relief-near (0 lying flat, 1 leaning). docs/page-depth.md.
const TEXT = 'h1,h2,h3,h4,h5,h6,p,li,dt,dd,blockquote,pre,table,figcaption';
const PICTURE = 'img,video,canvas,svg';
const BUTTON = 'button,input,select,textarea,summary,[role=button],[role=tab],[role=switch],a[class*=btn],a[class*=Btn],a[class*=button],a[class*=Button]';
const ALL = `${TEXT},${PICTURE},${BUTTON},a,[data-relief]`;
const MOST = 400; // elements at a time
const STEPS = 12; // of a side
// A side in a thing's own colours, whatever its outline: a filter of this engine. Its pictures at most, points squared.
// (A web page's engine has no -unbound-depth. Chromium draws the same side, in the thing's own colours, with an SVG filter;
// the others are too slow at it, and keep the one-coloured side. As many filters as there are depths at a step, taken again
// at the next one, and gone with the rest.)
const DEPTH = !!navigator.userAgentData;
let [filters, depths, hold] = [[], new Map(), null];
// Three moves, each twice as long as the one before, on what they have already made: eight steps. Then its light. Nothing of
// the side is under the face, or what the site lets through it would be darker; the face is moved by a point for that, so
// that the soft edge of the thing still has its side under it.
const MADE = `${[1, 2, 4].map((n) => { const from = n === 1 ? 'SourceGraphic' : `s${n / 2}`; return `<feOffset in="${from}" result="o"/><feMerge result="s${n}"><feMergeNode in="o"/><feMergeNode in="${from}"/></feMerge>`; }).join('')}
<feComponentTransfer in="s4" result="side"><feFuncR type="linear"/><feFuncG type="linear"/><feFuncB type="linear"/><feFuncA type="linear"/></feComponentTransfer>
<feComponentTransfer in="SourceAlpha"><feFuncA type="linear" slope="8"/></feComponentTransfer><feOffset result="face"/>
<feComposite in="side" in2="face" operator="out" result="seen"/><feMerge><feMergeNode in="seen"/><feMergeNode in="SourceGraphic"/></feMerge>`;
const depth = (dx, dy, light, alpha) => {
  const said = [Math.round(dx * 2) / 2, Math.round(dy * 2) / 2, Math.round(light * 50) / 50, alpha].join(' ');
  if (depths.has(said)) return depths.get(said);
  const at = depths.size;
  if (!hold) {
    hold = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    hold.setAttribute('style', 'position:absolute;width:0;height:0;overflow:hidden');
    hold.setAttribute('aria-hidden', 'true');
    document.documentElement.append(hold);
  }
  if (!filters[at]) {
    hold.insertAdjacentHTML('beforeend', `<filter id="unbound-depth-${at}" x="-100%" y="-100%" width="300%" height="300%" color-interpolation-filters="sRGB">${MADE}</filter>`);
    const all = (name) => [...hold.lastElementChild.querySelectorAll(name)];
    filters[at] = { moves: all('feOffset'), light: all('feFuncR,feFuncG,feFuncB'), alpha: all('feFuncA')[0], now: '' };
  }
  const one = filters[at];
  if (one.now !== said) {
    const [x, y, l, a] = (one.now = said).split(' ').map(Number);
    const long = Math.hypot(x, y) || 1;
    [1 / 7, 2 / 7, 4 / 7, -1 / long].forEach((part, n) => { one.moves[n].setAttribute('dx', x * part); one.moves[n].setAttribute('dy', y * part); });
    for (const part of one.light) part.setAttribute('slope', l);
    one.alpha.setAttribute('slope', a);
  }
  depths.set(said, `url(#unbound-depth-${at})`);
  return depths.get(said);
};
const undepth = () => { hold?.remove(); [filters, depths, hold] = [[], new Map(), null]; };
const [LARGEST, LARGEST_ALL] = [400000, 1200000];
const OUTLINED = 160000; // points squared of a picture whose outline is followed without that filter

const raised = new Map(); // element → what it is raised by, and its own styles
let told = null;
let due = 0;
let watch = 0;
let drawn = 0;
let spent = 0; // points squared of what goes through that filter

const numbers = (colour) => {
  const all = (/^rgba?\(([^)]*)\)$/.exec(colour) || ['', ''])[1].split(/[,/ ]+/).filter(Boolean).map(Number);
  return all.length >= 3 ? all : null;
};
const mixed = (colour, other, much) => [0, 1, 2].map((n) => Math.round(colour[n] * (1 - much) + other[n] * much));
const [BLACK, GLASS] = [[0, 0, 0], [140, 190, 208]]; // (Thick glass is a little blue: a white thing's side is seen.)
const said = ([r, g, b], alpha = 1) => (alpha < 1 ? `rgba(${r},${g},${b},${alpha.toFixed(3)})` : `rgb(${r},${g},${b})`);
/** Any colour of CSS as its red, green and blue; none for what is not one. */
let pen = null;
const colourIn = (word) => {
  if (!word || !CSS.supports('color', word)) return null;
  pen ||= document.createElement('canvas').getContext('2d');
  pen.fillStyle = '#000000';
  pen.fillStyle = word;
  const hex = /^#(..)(..)(..)$/.exec(pen.fillStyle);
  return hex ? hex.slice(1).map((two) => parseInt(two, 16)) : numbers(pen.fillStyle);
};
const clear = (colour) => !colour || (colour[3] ?? 1) <= 0.4;
/** The colour a box is painted in, a gradient's taken together; none when it is not painted. */
const paperOf = (look) => {
  const plain = numbers(look.backgroundColor);
  if (!clear(plain)) return plain;
  const all = (look.backgroundImage.match(/rgba?\([^)]*\)/g) || []).map(numbers).filter((c) => !clear(c));
  return all.length ? [0, 1, 2].map((n) => all.reduce((sum, c) => sum + c[n], 0) / all.length) : null;
};
/** What an element is raised as. (Many a site's buttons are links it has only painted: known by their looks.) */
const kindOf = (element, box, look) => {
  if (element.matches(BUTTON)) return 'button';
  if (element.matches(PICTURE)) return 'picture';
  const painted = () => paperOf(look) || (parseFloat(look.borderTopWidth) > 0 && !clear(numbers(look.borderTopColor)));
  if (element.hasAttribute('data-relief') && told.own) return painted() ? 'box' : 'text';
  if (element.localName === 'a') return box.height < 90 && box.width < 480 && painted() ? 'button' : '';
  return element.matches(TEXT) ? 'text' : '';
};

/** What a page says of one element's depth, where it may. */
const wishes = (element, seen) => {
  if (!told.own) return null;
  const word = (name) => seen.getPropertyValue(`--relief-${name}`).trim();
  const size = (name, most) => {
    const value = parseFloat(word(name));
    return value >= 0 ? Math.min(value, most) : null;
  };
  const attribute = parseFloat(element.getAttribute('data-relief'));
  const style = word('style');
  return {
    high: size('height', 200) ?? (attribute >= 0 ? Math.min(attribute, 200) : null),
    thick: size('thickness', 100),
    shade: size('shadow', 100),
    side: colourIn(word('side')),
    style: ['solid', 'glass', 'floating', 'bare', 'custom'].includes(style) ? style : '',
  };
};
/** The nearest element above it that is raised. */
const under = (element) => {
  for (let up = element.parentElement; up; up = up.parentElement) if (raised.has(up)) return raised.get(up);
  return null;
};
/** The colour of a picture, or of its edge only, and how much of it hides what is under it (0 to 1); none when it may not be read (another site's). */
const colourOf = (picture, edge) => {
  try {
    const canvas = document.createElement('canvas');
    const size = (canvas.width = canvas.height = edge ? 6 : 32);
    const pen = canvas.getContext('2d');
    pen.drawImage(picture, 0, 0, size, size);
    const { data } = pen.getImageData(0, 0, size, size);
    const sum = [0, 0, 0, 0];
    let points = 0;
    for (let at = 0; at < size * size; at++) {
      const [x, y] = [at % size, Math.floor(at / size)];
      if (edge && x > 0 && y > 0 && x < size - 1 && y < size - 1) continue;
      points++;
      for (let c = 0; c < 3; c++) sum[c] += (data[at * 4 + c] * data[at * 4 + 3]) / 255;
      sum[3] += data[at * 4 + 3] / 255;
    }
    return { colour: sum[3] > points * 0.02 ? sum.slice(0, 3).map((v) => v / sum[3]) : null, full: sum[3] / points };
  } catch {
    return null;
  }
};
/** Whether an image fills its box: `object-fit: contain` leaves two bands beside it. */
const fills = ({ naturalWidth, naturalHeight, clientWidth, clientHeight }, seen) => /^(fill|cover)$/.test(seen.objectFit || 'fill') || !naturalHeight || !clientHeight || Math.abs((naturalWidth / naturalHeight) * (clientHeight / clientWidth) - 1) < 0.03;
/**
 * What a picture's thickness follows: its box when it hides all of it, its outline when it may be seen through. Neither when
 * that is not known, or is too much to draw: a plate behind a thing cut out is a thing that is not there.
 */
const shapeOf = (element, seen, area) => {
  const outline = area <= OUTLINED ? 'outline' : '';
  if (element.localName === 'video') return 'box';
  if (element.localName !== 'img') return element.localName === 'svg' ? outline : '';
  if (!fills(element, seen)) return outline;
  if (/\.jpe?g($|[?#])|^data:image\/jpe?g/i.test(element.currentSrc || element.src)) return 'box';
  const edge = colourOf(element, true);
  return edge && edge.full > 0.95 ? 'box' : outline;
};
/** What moves with `element`: a field's own box, when it only holds the field and what is drawn on it (its arrow). */
const holder = (element, box) => {
  const up = element.parentElement;
  if (!up || !/^(select|input)$/.test(element.localName) || up.childElementCount !== 1 || up === document.body) return element;
  const about = up.getBoundingClientRect();
  return about.width - box.width < 48 && about.height - box.height < 24 && !up.textContent.replace(element.textContent, '').trim() ? up : element;
};
const keep = (element, names) => names.map((name) => [element.style, name, element.style.getPropertyValue(name), element.style.getPropertyPriority(name)]);
function take(element) {
  if (raised.has(element) || raised.size >= MOST || element === document.documentElement || element === document.body) return;
  const box = element.getBoundingClientRect();
  if (box.width < 6 || box.height < 6 || box.bottom < -100 || box.top > innerHeight + 100 || box.height > innerHeight * 2) return;
  const base = under(element);
  const seen = getComputedStyle(element);
  const kind = kindOf(element, box, seen);
  if (!kind) return;
  const wish = wishes(element, seen);
  const asked = wish ? wish.high : null;
  if (base && asked === null && (base.kind === 'button' || (base.kind === 'text' && kind === 'text'))) return;
  // (Not come yet: what it is like is not known. It is looked at again.)
  if (element.localName === 'img' && !element.complete) return;
  if (seen.display === 'none' || seen.visibility !== 'visible' || element.type === 'hidden') return;
  // (What is in a line of text is not turned into a thing that moves: a button there is made a box of its own, which takes
  // the room its line had.)
  const inline = seen.display === 'inline' && kind !== 'picture';
  if (inline && kind !== 'button') return;
  const moves = holder(element, box);
  // (A small thing stands less high than a large one, which it would seem to have left.)
  const it = { kind, asked, base, moves, wish, seen, face: null, words: false, room: kind === 'text' ? [-1, -1] : [box.left, innerWidth - box.right], most: kind === 'text' ? Infinity : Math.min(Math.max(box.width, element.offsetWidth || 0), Math.max(box.height, element.offsetHeight || 0)) * 0.9 };
  it.was = [...(wish && wish.style === 'custom' ? keep(element, ['up', 'back-x', 'back-y', 'down-x', 'down-y'].map((name) => `--relief-${name}`)) : []), ...keep(moves, ['translate', 'transition']), ...keep(element, moves === element ? ['box-shadow', 'text-shadow', 'filter'] : ['box-shadow', 'text-shadow', 'filter', 'transition'])];
  if (inline) {
    const sizes = (edge) => -(parseFloat(seen[`padding${edge}`]) || 0) - (parseFloat(seen[`border${edge}Width`]) || 0);
    it.was.push(...keep(element, ['display', 'width', 'margin-top', 'margin-bottom']));
    for (const [name, value] of [['display', 'inline-block'], ['width', 'auto'], ['margin-top', `${sizes('Top')}px`], ['margin-bottom', `${sizes('Bottom')}px`]]) element.style.setProperty(name, value, 'important');
  }
  if (kind === 'button' || kind === 'box') {
    const edge = numbers(seen.borderTopColor);
    it.face = paperOf(seen) || (!clear(edge) && parseFloat(seen.borderTopWidth) > 0 ? edge : null);
    // (A face painted in one colour may be of glass: what is under it is then seen, blurred.)
    if (!clear(numbers(seen.backgroundColor)) && seen.backgroundImage === 'none') [it.paper, it.was] = [numbers(seen.backgroundColor), [...it.was, ...keep(element, ['background-color', 'backdrop-filter'])]];
  } else if (kind === 'picture' && box.width > 14 && box.height > 14) {
    // (Its own size: one that comes in may be shown larger for a moment.)
    const area = (element.offsetWidth || box.width) * (element.offsetHeight || box.height);
    if (DEPTH && /^(svg|img)$/.test(element.localName) && area <= OUTLINED && spent + area <= LARGEST) {
      spent += it.area = area;
      it.cut = it.own = true;
    } else {
      const shape = shapeOf(element, seen, area);
      const mean = (edge) => (element.localName === 'img' && colourOf(element, edge)?.colour) || null;
      if (shape === 'outline') [it.face, it.cut] = [mean(false) || [150, 156, 172], true];
      else if (shape === 'box' && box.width > 40 && box.height > 40) it.face = mean(true) || [110, 116, 130];
    }
  }
  if (kind === 'text') {
    const ink = numbers(seen.color);
    const size = parseFloat(seen.fontSize);
    if (/text/.test(seen.webkitBackgroundClip || seen.backgroundClip)) {
      // Letters cut out of a picture or of a gradient: they have no ink of their own.
      if (DEPTH) it.cut = it.own = true;
      it.thick = size * 0.28;
    } else if (ink && size >= 15) {
      // (Letters nearly black have no darker side: theirs is lighter.)
      it.face = Math.max(ink[0], ink[1], ink[2]) > 95 ? mixed(ink, BLACK, 0.2) : mixed(ink, [190, 196, 210], 0.75);
      it.words = true;
      it.thick = size * 0.28;
      it.small = size < 24;
    }
  }
  for (const one of new Set([moves, element])) one.style.setProperty('transition', 'none', 'important');
  raised.set(element, it);
}
/** An element as the site made it. */
const back = (element, { moves, was, area }) => {
  for (const [style, name, value, priority] of was) {
    if (value) style.setProperty(name, value, priority);
    else style.removeProperty(name);
  }
  for (const one of [moves, element]) if (!one.getAttribute('style')) one.removeAttribute('style');
  if (area) spent -= area;
  raised.delete(element);
};
const gather = () => {
  // (What is now far from the window is let go: it takes a place, and a picture's side takes memory.)
  for (const [element, it] of [...raised]) {
    const box = element.getBoundingClientRect();
    if (!element.isConnected || box.bottom < -innerHeight || box.top > innerHeight * 2) back(element, it);
  }
  for (const element of document.querySelectorAll(ALL)) take(element);
};

const px = (value) => `${Math.round(value * 10) / 10}px`;
const important = (style, name, value) => style.setProperty(name, value, 'important');
function place() {
  const { beside: [x, y], near, heights, own } = told;
  const part = near / 1000;
  depths.clear();
  if (own && document.documentElement.hasAttribute('data-relief')) for (const [name, value] of [['x', x], ['y', y], ['near', part]]) document.documentElement.style.setProperty(`--relief-${name}`, String(Math.round(value * 10000) / 10000));
  for (const [element, it] of raised) {
    // (Its author may move it: it is asked again each time.)
    if (it.wish && element.hasAttribute('data-relief')) it.asked = (it.wish = wishes(element, it.seen)).high;
    it.high = (it.asked ?? Math.min(heights[it.kind] ?? heights.picture, it.most)) * part;
    // (The page's edge would cut what goes past it: a thing beside it stands less high on that side.)
    const room = it.room[x > 0 ? 1 : 0];
    if (room >= 0 && Math.abs(x) > 0.02) it.high = Math.min(it.high, room / Math.abs(x));
    // (Nothing sinks into what it is on: a button in a sentence stands a little above it.)
    if (it.asked === null && it.base) it.high = Math.max(it.high, it.base.high + Math.min(it.most, 8) * part);
  }
  for (const [element, it] of raised) {
    const above = it.high - (it.base ? it.base.high : 0);
    important(it.moves.style, 'translate', `${px(x * above)} ${px(y * above)}`);
    if (it.face || it.own || (it.wish && it.wish.style === 'custom')) dress(element, it, x, y, part);
  }
}
/** An element's side, its shadow, and what glass adds: light on its edges, and what is under it seen through its face. */
function dress(element, it, x, y, part) {
  const style = (it.wish && it.wish.style) || told.style;
  // (The page draws it itself: it is only told where it stands.)
  if (style === 'custom') {
    const deep = Math.min((it.wish.thick ?? told.thick) * part, it.high);
    for (const [name, value] of [['up', it.high], ['back-x', -x * deep], ['back-y', -y * deep], ['down-x', -x * it.high], ['down-y', -y * it.high]]) element.style.setProperty(`--relief-${name}`, px(value));
    return;
  }
  const glass = style === 'glass';
  const shade = style === 'bare' ? 0 : ((it.wish && it.wish.shade) ?? told.shade) / 100;
  const thick = style === 'floating' || style === 'bare' ? 0 : ((it.wish && it.wish.thick) ?? (told.thick || (it.wish && it.wish.style ? 20 : 0)));
  const deep = Math.min(thick * part, Math.max(0, it.high), (it.wish && it.wish.thick) ?? it.thick ?? Infinity);
  const [dx, dy] = [-x * deep, -y * deep];
  const steps = Math.min(STEPS, Math.ceil(Math.max(Math.abs(dx), Math.abs(dy))));
  const light = glass ? 1 : told.lit / 100;
  // (Of glass: clear steps that add up towards the face, the far one seen best, and light on the far edge.)
  const colour = it.wish && it.wish.side ? it.wish.side : it.face && mixed(it.face, glass ? GLASS : BLACK, glass ? (it.cut || it.words ? 0.15 : 0.4) : it.words ? 0 : 1 - light);
  // (Letters of glass: clearer and clearer away from their face, with no edge that would read as a second text.)
  const sideAt = (k) => (!colour ? 'transparent' : !glass ? said(colour) : it.cut ? said(colour, 0.45) : it.words ? said(colour, 0.34 * (1 - k / (steps + 1)) + 0.06) : said(colour, k === steps ? 0.4 : 0.06));
  const soft = it.high > 1 && shade > 0;
  if (it.cut) {
    // (Each shadow is the shadow of the ones before it too: three of them, twice as far each time, are seven steps.)
    const sweep = !steps ? [] : it.own ? [depth(dx, dy, light, glass ? 0.5 : 1)] : [1, 2, 4].map((k) => `drop-shadow(${px((dx * k) / 7)} ${px((dy * k) / 7)} 0 ${sideAt(k)})`);
    if (glass && steps) sweep.push('drop-shadow(0 0 0.6px rgba(255,255,255,0.9))');
    if (soft) sweep.push(`drop-shadow(${px(-x * it.high * 0.6)} ${px(-y * it.high * 0.6 + it.high * 0.2)} ${px(it.high * 0.35)} rgba(0,0,0,${(shade * 0.3).toFixed(2)}))`);
    important(element.style, 'filter', sweep.join(' ') || 'none');
    return;
  }
  const all = [];
  if (glass && !it.words && part > 0) all.push(`inset 0 1px 0 rgba(255,255,255,${(0.75 * part).toFixed(2)})`, `inset 0 0 0 1px rgba(255,255,255,${(0.35 * part).toFixed(2)})`);
  for (let k = 1; k <= steps; k++) all.push(`${px((dx * k) / steps)} ${px((dy * k) / steps)}${it.words ? '' : ' 0'} 0 ${sideAt(k)}`);
  if (glass && !it.words && steps) all.push(`${px(dx)} ${px(dy)} 0 0.8px rgba(255,255,255,${(0.85 * part).toFixed(2)})`);
  if (soft && !it.small) {
    // Its shadow is on what is under it: as far as it is high, and as soft. (Under small letters it would only blur them.)
    all.push(`${px(-x * it.high * 0.95)} ${px(-y * it.high * 0.95 + it.high * 0.25)} ${px(it.high * (it.words ? 0.6 : 1.1))} rgba(0,0,0,${(shade * (it.words ? 0.25 : 0.35)).toFixed(2)})`);
  }
  important(element.style, it.words ? 'text-shadow' : 'box-shadow', all.join(',') || 'none');
  if (it.paper && glass) {
    important(element.style, 'background-color', said(it.paper, (it.paper[3] ?? 1) * (1 - 0.2 * part)));
    important(element.style, 'backdrop-filter', 'blur(6px) saturate(1.6)');
    it.glazed = true;
  } else if (it.glazed) {
    // (Only what glass had changed, and as the site had written it.)
    it.glazed = false;
    for (const [style, name, value, priority] of it.was) if (/^back(ground-color|drop-filter)$/.test(name)) value ? style.setProperty(name, value, priority) : style.removeProperty(name);
  }
}
function rest() {
  for (const [element, it] of [...raised]) back(element, it);
  if (told && told.own) for (const name of ['x', 'y', 'near']) document.documentElement.style.removeProperty(`--relief-${name}`);
  told = null;
  undepth();
  clearInterval(watch);
}
const more = () => {
  if (due || !told) return;
  due = setTimeout(() => {
    due = 0;
    if (!told) return;
    gather();
    place();
  }, 90);
};
addEventListener('scroll', more, { capture: true, passive: true });

return (given) => {
  if ('dx' in given) return scrollBy(given.dx, given.dy);
  if (!(given.near > 0)) return rest();
  // (The user lets the page shape its depth, or no longer: each thing is looked at again.)
  if (told && told.own !== given.own) rest();
  const first = !told;
  told = given;
  if (first) {
    gather();
    // (What comes later without a scroll: a picture that ends its own entrance, a list filled.)
    clearInterval(watch);
    watch = setInterval(more, 700);
  }
  // (Told faster than it draws, it only does the last.)
  drawn ||= requestAnimationFrame(() => {
    drawn = 0;
    if (told) place();
  });
};
