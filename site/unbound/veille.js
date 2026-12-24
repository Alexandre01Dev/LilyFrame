// Ce qui court dans un document : ses images, ses minuteries, ses animations. Une page qu'on ne voit pas ne dessine pas, comme
// dans tout navigateur. En pause plus rien ne court ; chaque chose garde sa place et repart de là.
const FIGE = '*, *::before, *::after { animation-play-state: paused !important; }';

/** À poser avant le premier script du document. `vue()` : si on le voit ; `pause()` : si tout est arrêté. Rend ce qu'il faut appeler quand l'un des deux change. */
export function veille(win, vue, pause) {
  const { document: doc } = win, dessine = () => vue() && !pause();

  // ---- Les images qu'il demande : celles d'une page qui ne dessine pas attendent. ----
  const image = win.requestAnimationFrame.bind(win), laisse = win.cancelAnimationFrame.bind(win), attente = new Map(), donnees = new Map();
  let numero = 0;
  const donne = (n, f) => donnees.set(n, image((t) => { donnees.delete(n); f(t); }));
  win.requestAnimationFrame = (f) => {
    const n = ++numero;
    if (dessine()) donne(n, f); else attente.set(n, f);
    return n;
  };
  win.cancelAnimationFrame = (n) => { attente.delete(n); if (donnees.has(n)) laisse(donnees.get(n)); donnees.delete(n); };

  // ---- Ses minuteries : ce qui sonne pendant la pause attend la fin de la pause, une fois. ----
  const dues = new Map();
  for (const nom of ['setTimeout', 'setInterval']) {
    const pose = win[nom].bind(win);
    win[nom] = (f, ms, ...avec) => {
      if (typeof f !== 'function') return pose(f, ms);
      const n = pose(() => { if (pause()) dues.set(n, () => f.apply(win, avec)); else f.apply(win, avec); }, ms);
      return n;
    };
  }
  for (const nom of ['clearTimeout', 'clearInterval']) {
    const ote = win[nom].bind(win);
    win[nom] = (n) => { dues.delete(n); ote(n); };
  }

  // ---- Ses animations. (Celles d'un style, par un style : le document garde la main sur elles après.) ----
  let feuille = null, tenues = [];
  const fige = () => {
    feuille = new win.CSSStyleSheet();
    feuille.replaceSync(FIGE);
    doc.adoptedStyleSheets = [...doc.adoptedStyleSheets, feuille];
    tenues = doc.getAnimations().filter((une) => une.playState === 'running' && !(une instanceof win.CSSAnimation));
    for (const une of tenues) une.pause();
  };
  const relache = () => {
    doc.adoptedStyleSheets = doc.adoptedStyleSheets.filter((une) => une !== feuille);
    feuille = null;
    for (const une of tenues.splice(0)) une.play();
  };

  Object.defineProperties(doc, { hidden: { configurable: true, get: () => !dessine() }, visibilityState: { configurable: true, get: () => (dessine() ? 'visible' : 'hidden') } });
  let avant = dessine();
  const change = () => {
    if (pause() !== !!feuille) (feuille ? relache : fige)();
    if (!pause()) for (const [n, f] of [...dues]) { dues.delete(n); f(); }
    if (dessine()) for (const [n, f] of [...attente]) { attente.delete(n); donne(n, f); }
    if (dessine() === avant) return;
    avant = !avant;
    doc.dispatchEvent(new win.Event('visibilitychange', { bubbles: true }));
  };
  change();
  return change;
}
