// The same LilyFrame engine as gl/, loaded only after an external navigation.
// Wait for the first display list before replacing the previous tab content.
import { Engine } from './gl/engine.js';
import { Surface } from './gl/surface.js';
import { LANGUE, mots } from './mots.js';
import { named, reachable } from './outside.js';

const engine = new Engine();
// Only prepare local resources while consent is pending. No destination
// or search query is sent until the visitor chooses to continue.
export function prepareWeb() {
  if (!Engine.possible) return;
  engine.load().catch(() => {});
}

// The canvas belongs to the tab, the worker and its textures to a document.
function makeSurface(tab) {
  const canvas = document.createElement('canvas');
  canvas.className = 'public-web';
  const surface = new Surface(canvas);
  canvas.addEventListener('pointerdown', () => tab.nav.touche(tab));
  canvas.addEventListener('keydown', e => tab.nav.clavier(e, 'page'));
  canvas.addEventListener('webglcontextlost', e => {
    if (tab.web?.canvas !== canvas) return;
    e.preventDefault();
    tab.encore();
  });
  return surface;
}

export async function openWeb(tab, route, signal) {
  if (!Engine.possible) throw Error('WebGL');
  const to = new URL(route.url), fragment = to.hash.slice(1);
  to.hash = '';
  const size = tab.place || tab.boite.getBoundingClientRect();
  const page = engine.open({
    address: to.href, fragment, width: Math.max(1, size.width), height: Math.max(1, size.height),
    scale: devicePixelRatio, dark: tab.nav.sombre, program: null, given: { publicPage: true, lang: LANGUE },
  });
  let surface, ownsSurface = false, zoom = 1, dark = tab.nav.sombre;
  const close = next => {
    page.close(); // Surface removes this layer and drops its textures.
    if (!ownsSurface || !surface) return;
    ownsSurface = false;
    if (next?.surface === surface) {
      const input = surface.input;
      input.held = input.finger = null;
      input.field.value = '';
      cancelAnimationFrame(input.glide);
      return;
    }
    surface.end();
    cancelAnimationFrame(surface.due);
    surface.gl.getExtension('WEBGL_lose_context')?.loseContext();
    surface = null;
  };
  const pending = [];
  const off = page.on('frame', frame => pending.push(frame));
  let base;
  try {
    const cancelled = new Promise((ok, no) => signal.addEventListener('abort', () => {
      close();
      no(signal.reason);
    }, { once: true }));
    const first = new Promise((ok, no) => {
      page.on('ready', ok);
      page.on('failed', () => no(Error('Unavailable')));
    });
    const answer = await Promise.race([first, cancelled]);
    signal.throwIfAborted();
    base = new URL(answer.address);
    if (!reachable(base.href)) throw Error('Unavailable');
    if (!base.hash && fragment) base.hash = fragment;
    off();
    const previous = tab.web?.surface;
    if (previous && !previous.gl.isContextLost()) surface = previous;
    else {
      surface = makeSurface(tab);
      ownsSurface = true;
    }
  } catch (error) {
    close();
    throw error;
  }

  const active = () => tab.web?.page === page;
  const title = page.title.trim().slice(0, 250) || named(base);
  const { canvas } = surface;
  const follow = (href, blank = false) => {
    if (!active()) return;
    let url;
    try {
      url = new URL(href, base);
      // The script-free search page wraps results in its own redirect.
      if (base.hostname === 'html.duckduckgo.com' && /^(?:html\.)?duckduckgo\.com$/.test(url.hostname) &&
          url.pathname === '/l/' && url.searchParams.has('uddg')) url = new URL(url.searchParams.get('uddg'));
    } catch { return; }
    if (!reachable(url.href)) return;
    if (blank) tab.nav.ouvre({ url: url.href, de: tab.url, after: tab });
    else tab.charge(url.href, { de: tab.url });
  };
  page.on('link', ({ href, blank }) => follow(href, blank));
  page.on('form', ({ action, method, fields }) => {
    if (!active()) return;
    if (method !== 'get') {
      // The public search page uses POST for its own search field. Only a
      // new query is a navigation. Never turn arbitrary POSTs into GETs.
      const words = new URLSearchParams(fields).get('q');
      if (base.hostname === 'html.duckduckgo.com' && words && !new URLSearchParams(fields).has('s')) {
        return follow('https://html.duckduckgo.com/html/?q=' + encodeURIComponent(words));
      }
      return tab.nav.annonce(mots.envoi);
    }
    try {
      const url = new URL(action || base.href, base);
      url.search = new URLSearchParams(fields);
      follow(url.href);
    } catch { /* malformed form */ }
  });
  page.on('secret', () => active() && tab.nav.annonce(mots.envoi));
  page.on('title', text => {
    if (!active() || !text.trim()) return;
    canvas.setAttribute('aria-label', text.slice(0, 250));
    tab.histoire.setTitle(text.slice(0, 250));
    tab.bientot();
  });
  return {
    page, canvas, surface, close, title, url: base.href,
    attach() {
      ownsSurface = true;
      canvas.setAttribute('aria-label', title);
      if (!surface.input.field.isConnected) canvas.after(surface.input.field);
      const layer = surface.add(page);
      for (const frame of pending.splice(0)) surface.take(layer, frame);
      surface.onsize = (w, h, scale) => { if (w && h) page.resize(w, h, scale); };
      surface.input.give(page);
      const y = tab.histoire.current.scroll?.[1];
      if (y) page.scrollTo(y);
    },
    focus() { surface.input.hold(); },
    zoom(value) { if (zoom !== value) page.magnify(zoom = value); },
    theme(value) { if (dark !== value) page.dark(dark = value); },
    wake() { if (tab.vu && !tab.nav.enPause && surface.inSight) page.resume(); else page.pause(); },
  };
}
