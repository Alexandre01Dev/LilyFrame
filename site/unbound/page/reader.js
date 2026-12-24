// The body of a function run in a page the user wants to read (tab.cjs `part`): what is written in it is copied, without
// its scripts, its styles nor what is around it, to a sheet over the page, which is left as it is under it.
const KEPT = new Set('H1 H2 H3 H4 H5 H6 P UL OL LI DL DT DD BLOCKQUOTE PRE CODE KBD SAMP FIGURE FIGCAPTION A EM I STRONG B U S SUB SUP SMALL MARK Q CITE ABBR TIME BR HR TABLE CAPTION THEAD TBODY TFOOT TR TH TD IMG MATH'.split(' '));
const LEFT_OUT = 'script,style,noscript,template,nav,aside,footer,form,button,input,select,textarea,iframe,object,embed,svg,canvas,video,audio,dialog,[hidden],[aria-hidden=true],[role=navigation],[role=complementary],[role=banner],[role=contentinfo],[role=search],[role=dialog]';
const AROUND = /(^|[\s_-])(comments?|share|sharing|social|related|recommend|newsletter|promo|advert|ads?|sponsor|cookie|breadcrumbs?|toolbar|sidebar|menu|pagination|noprint|mw-editsection|navbox|toc)($|[\s_-])/i;

let host = null;

const length = (element) => element.textContent.replace(/\s+/g, ' ').trim().length;
/** What is written the most in one place: each paragraph counts for what holds it, half as much for what holds that. */
function article() {
  const points = new Map();
  for (const p of document.querySelectorAll('p,pre,blockquote,dd')) {
    if (p.closest(LEFT_OUT) || !p.getClientRects().length) continue;
    const long = length(p);
    if (long < 40) continue;
    const linked = [...p.querySelectorAll('a')].reduce((sum, a) => sum + length(a), 0);
    let worth = Math.min(long, 1200) * (1 - Math.min(1, linked / long));
    for (let up = p.parentElement; up && up !== document.documentElement && worth > 1; up = up.parentElement, worth *= 0.6) points.set(up, (points.get(up) || 0) + worth);
  }
  let [best, most] = [null, 0];
  for (const [element, sum] of points) {
    const mine = sum * (/^(ARTICLE|MAIN)$/.test(element.tagName) || element.matches('[role=main],[itemprop=articleBody]') ? 1.4 : 1) * (AROUND.test(`${element.id} ${element.className}`) ? 0.3 : 1);
    if (mine > most) [best, most] = [element, mine];
  }
  return most >= 250 ? best : null;
}
const address = (value, schemes) => {
  try {
    const url = new URL(value, document.baseURI);
    return schemes.includes(url.protocol) ? url.href : '';
  } catch {
    return '';
  }
};
/** A copy of what is in `from`: the kept elements bare, the others replaced by what they hold. */
function copy(from, into) {
  for (const node of from.childNodes) {
    if (node.nodeType === 3) {
      into.append(node.data);
      continue;
    }
    if (node.nodeType !== 1 || node.matches(LEFT_OUT) || AROUND.test(`${node.id} ${node.getAttribute('class') || ''}`)) continue;
    const { display, visibility } = getComputedStyle(node);
    if (display === 'none' || visibility === 'hidden') continue;
    if (node.localName === 'img') {
      const src = address(node.currentSrc || node.src, ['https:', 'http:', 'data:']);
      if (!src || (node.getBoundingClientRect().width || node.naturalWidth) < 48) continue;
      const img = document.createElement('img');
      Object.assign(img, { src, alt: node.alt });
      into.append(img);
      continue;
    }
    if (!KEPT.has(node.tagName)) {
      // (A box of its own stays on its own lines.)
      const box = /^(inline|contents)/.test(display) ? into : document.createElement('div');
      copy(node, box);
      if (box !== into && box.childNodes.length) into.append(box);
      continue;
    }
    const own = document.createElement(node.localName);
    if (node.localName === 'a') {
      const href = address(node.getAttribute('href') || '', ['https:', 'http:', 'mailto:']);
      if (href) own.href = href;
    }
    for (const name of ['colspan', 'rowspan']) if (/^\d{1,2}$/.test(node.getAttribute(name))) own.setAttribute(name, node.getAttribute(name));
    copy(node, own);
    if (own.childNodes.length || /^(br|hr)$/.test(own.localName)) into.append(own);
  }
}
const sheet = ({ font, size, paper, ink, dim, link, line }) => `
:host{all:initial;position:fixed;inset:0;z-index:2147483646;display:block}
.sheet{position:absolute;inset:0;overflow:auto;background:${paper};color:${ink};font:${size}px/1.65 ${font};outline:none}
.text{max-width:38em;margin:0 auto;padding:64px 28px 120px;overflow-wrap:break-word}
.head{margin:0 0 6px;font-size:1.9em;line-height:1.2;font-weight:700}
.from{margin:0 0 2em;color:${dim};font-size:.82em}
h1,h2,h3,h4,h5,h6{line-height:1.3;margin:1.7em 0 .5em}h1,h2{font-size:1.35em}h3{font-size:1.15em}h4,h5,h6{font-size:1em}
p,ul,ol,dl,blockquote,pre,figure,table{margin:0 0 1.1em}
a{color:${link}}img{display:block;max-width:100%;height:auto;margin:1.2em auto;border-radius:6px}
figcaption,small{color:${dim};font-size:.85em}
blockquote{margin-left:0;padding-left:1em;border-left:3px solid ${line}}
pre,code,kbd,samp{font-family:ui-monospace,Menlo,monospace;font-size:.88em}pre{padding:12px 14px;border:1px solid ${line};border-radius:8px;overflow:auto;white-space:pre}
table{border-collapse:collapse;display:block;overflow:auto}td,th{border:1px solid ${line};padding:5px 9px;text-align:left}
hr{border:0;border-top:1px solid ${line};margin:2em 0}`;

const end = () => {
  if (host) host.remove();
  host = null;
};
return ({ on, look, minutes }) => {
  end();
  if (!on) return;
  const from = article();
  if (!from) return tell({ on: false });
  const text = document.createElement('div');
  text.className = 'text';
  copy(from, text);
  const title = document.createElement('h1');
  title.className = 'head';
  title.textContent = (document.querySelector('h1') || {}).textContent?.replace(/\s+/g, ' ').trim() || document.title;
  for (const other of text.querySelectorAll('h1')) if (other.textContent.replace(/\s+/g, ' ').trim() === title.textContent) other.remove();
  const about = document.createElement('p');
  about.className = 'from';
  const count = (text.textContent.match(/[\p{L}\p{N}]+/gu) || []).length;
  about.textContent = `${location.hostname.replace(/^www\./, '')} · ${minutes.replace('%d', Math.max(1, Math.round(count / 220)))}`;
  text.prepend(title, about);
  host = document.createElement('unbound-reader');
  const shadow = host.attachShadow({ mode: 'closed' });
  const style = document.createElement('style');
  style.textContent = sheet(look);
  const paper = document.createElement('div');
  paper.className = 'sheet';
  paper.tabIndex = -1;
  paper.append(text);
  // (A place in the page: the page is what goes there.)
  paper.addEventListener('click', (event) => {
    const link = event.target.closest('a[href]');
    if (link && link.href.split('#')[0] === location.href.split('#')[0]) end(), tell({ on: false, left: true });
  });
  shadow.append(style, paper);
  document.documentElement.append(host);
  paper.focus({ preventScroll: true });
  tell({ on: true });
};
