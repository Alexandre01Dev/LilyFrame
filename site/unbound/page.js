// Ce qu'un navigateur écoute d'une page : ses liens, ses formulaires, son historique, ses touches, son titre, ses couleurs.
// D'après live/preload.cjs du navigateur. Posé avant le premier script du document ; rien n'est ajouté à ce qu'elle montre.
import { montree, servie } from './sites.js';
import { mots } from './mots.js';
import { veille } from './veille.js';

const web = (url) => /^https?:/i.test(url || '');
const ici = (cible) => !cible || /^_(self|top|parent)$/i.test(cible);
const hex = (couleur) => {
  const [r, g, b, a = 1] = (/^rgba?\(([^)]*)\)$/.exec(couleur) || ['', ''])[1].split(/[,/ ]+/).filter(Boolean).map(Number);
  return a > 0.5 && [r, g, b].every((v) => v >= 0) ? `#${[r, g, b].map((v) => Math.round(v).toString(16).padStart(2, '0')).join('')}` : '';
};

/** L'icône d'un site, en petite image : le noyau n'en prend pas d'autre d'une page. Une fois par adresse. */
const icones = new Map();
const petite = (url) => {
  if (!icones.has(url)) {
    icones.set(url, (async () => {
      const image = new Image();
      image.src = url;
      await image.decode();
      const toile = Object.assign(document.createElement('canvas'), { width: 32, height: 32 });
      toile.getContext('2d').drawImage(image, 0, 0, 32, 32);
      return toile.toDataURL('image/png');
    })().catch(() => ''));
  }
  return icones.get(url);
};

/** `o` : l'onglet ; `win`, `doc` : le document qui vient d'arriver. */
export function ecoute(o, win, doc) {
  const { nav } = o, cle = o.doc, la = () => o.doc === cle;
  const sur = (cible, noms, f, options) => noms.split(' ').forEach((nom) => cible.addEventListener(nom, (e) => la() && f(e), options));
  const absolue = (url) => { try { return new URL(String(url).trim(), doc.baseURI).href; } catch { return null; } };
  /** La page entend l'événement d'abord ; ce qu'il ferait ensuite est au navigateur, si elle ne l'a pas refusé. */
  const garde = (e, puis) => {
    if (e.defaultPrevented) return;
    let refuse = false;
    e.preventDefault();
    Object.defineProperties(e, { defaultPrevented: { configurable: true, get: () => refuse }, preventDefault: { configurable: true, value: () => { refuse = true; } } });
    setTimeout(() => refuse || (la() && puis()), 0);
  };

  // ---- Elle arrive, elle s'en va. ----
  win.addEventListener('pagehide', () => la() && o.part_());
  const titre = () => { if (la() && doc.title.trim() !== (o.histoire.current || {}).title) { o.histoire.setTitle(doc.title.trim().slice(0, 300)); o.bientot(); } };
  const icone = async () => {
    const lien = doc.querySelector('link[rel~="icon"][href]'), image = lien && (await petite(lien.href));
    if (la() && image && image !== o.icone) { o.icone = image; o.bientot(); }
  };
  const lue = () => {
    titre(); icone(); couleurs();
    const t = doc.querySelector('head title');
    if (t) new MutationObserver(titre).observe(t, { childList: true, characterData: true, subtree: true });
  };
  const chargee = () => { if (!la()) return; o.chargee(); setTimeout(() => la() && (titre(), icone(), couleurs()), 300); };
  if (doc.readyState === 'loading') sur(doc, 'DOMContentLoaded', lue, { once: true }); else lue();
  if (doc.readyState === 'complete') chargee(); else sur(win, 'load', chargee, { once: true });

  // ---- Ses liens et ses formulaires, une autre fenêtre : un onglet du navigateur. ----
  const ouvre = (url, background = false) => nav.ouvre({ url: montree(url) || url, background, after: o, de: o.url });
  sur(win, 'click auxclick', (e) => {
    const lien = e.composedPath().find((n) => n && n.nodeType === 1 && (n.localName === 'a' || n.localName === 'area') && n.hasAttribute('href'));
    if (!lien || (e.type === 'auxclick' && e.button !== 1) || /^\s*javascript:/i.test(lien.getAttribute('href'))) return;
    const url = absolue(lien.getAttribute('href')), aCote = e.metaKey || e.ctrlKey || e.button === 1;
    garde(e, () => {
      if (/^mailto:/i.test(url || '')) nav.dis('mail', { url });
      else if (web(url) && lien.hasAttribute('download')) nav.dis('download-offer', { url: montree(url) || url, name: lien.getAttribute('download').slice(0, 200), from: o.url });
      else if (!web(url)) return;
      else if (aCote || !ici(lien.getAttribute('target'))) ouvre(url, aCote && !e.shiftKey);
      else o.quitte(url);
    });
  }, true);
  sur(win, 'submit', (e) => {
    const { target: form, submitter } = e, lu = (nom) => (submitter && submitter.getAttribute(`form${nom}`)) || form.getAttribute(nom) || '';
    const methode = lu('method').toLowerCase();
    if (methode === 'dialog') return;
    garde(e, () => {
      if (methode === 'post') return nav.annonce(mots.envoi);
      const vers = new URL(absolue(lu('action') || win.location.href));
      vers.search = new URLSearchParams([...new win.FormData(form, submitter)].map(([nom, v]) => [nom, typeof v === 'string' ? v : v.name])).toString();
      if (ici(lu('target'))) o.quitte(vers.href); else ouvre(vers.href);
    });
  }, true);
  win.open = (url = '', cible = '_blank') => {
    const vers = absolue(url);
    if (!web(vers)) return null;
    if (cible && ici(cible)) { o.quitte(vers); return win; }
    ouvre(vers);
    return null;
  };

  // ---- Son historique : le navigateur le tient. (Celui de l'iframe serait mêlé à celui du visiteur.) ----
  const passe = win.history, pose = passe.replaceState.bind(passe);
  const bouge = (genre) => (etat, _, url) => {
    pose(etat, '', url ?? win.location.href);
    if (!la()) return;
    const adresse = montree(win.location.href);
    if (!adresse || !o.histoire.within(adresse, genre)) return;
    o.histoire.current.etat = etat;
    o.change();
  };
  passe.pushState = bouge('push');
  passe.replaceState = bouge('replace');
  passe.go = (n = 0) => (n ? o.va(Number(n) | 0) : o.encore());
  passe.back = () => o.va(-1);
  passe.forward = () => o.va(1);
  Object.defineProperty(passe, 'length', { configurable: true, get: () => o.histoire.entries.length });
  sur(win, 'hashchange', () => {
    const adresse = montree(win.location.href);
    if (o.muet === win.location.href) o.muet = '';
    else if (adresse && adresse !== o.url && o.histoire.within(adresse, 'push')) o.change();
  });
  /** Un pas en arrière ou en avant dans cette même page. */
  o.revient = (adresse, etat = null, pas) => {
    const avant = win.location.href, { vrai } = servie(adresse);
    pose(etat, '', vrai);
    o.histoire.within(adresse, 'traverse', pas);
    win.dispatchEvent(new win.PopStateEvent('popstate', { state: etat }));
    if (new URL(avant).hash !== new URL(vrai).hash) { o.muet = vrai; win.dispatchEvent(new win.HashChangeEvent('hashchange', { oldURL: avant, newURL: vrai })); }
    o.change();
  };
  let du = 0;
  sur(win, 'scroll', () => {
    const entree = o.histoire.current;
    du ||= setTimeout(() => { du = 0; if (la() && entree === o.histoire.current) entree.scroll = [win.scrollX, win.scrollY]; }, 200);
  }, { capture: true, passive: true });

  // ---- Ce que l'utilisateur y fait et qui est au navigateur. ----
  sur(win, 'pointerdown', () => { o.geste = true; nav.touche(o); }, true);
  sur(win, 'keydown', (e) => { o.geste = true; setTimeout(() => {}, 0); nav.clavier(e, 'page'); });
  let ecrit = false;
  sur(win, 'input', () => { if (!ecrit) nav.dis('edited', { id: o.id }); ecrit = true; }, true);
  sur(win, 'contextmenu', (e) => {
    const cible = e.composedPath()[0], n = cible.nodeType === 1 ? cible : cible.parentElement, at = { x: e.clientX, y: e.clientY };
    const lien = n && n.closest('a[href], area[href]'), champ = n && n.matches('input:not([type=button]):not([type=checkbox]):not([type=radio]):not([type=range]), textarea');
    garde(e, () => {
      const adresse = (url) => (web(url) ? montree(url) || url : '');
      nav.contexte(o, {
        ...at, link: lien ? adresse(absolue(lien.getAttribute('href'))) : '', image: n && n.localName === 'img' ? adresse(n.currentSrc || n.src) : '', editable: !!(champ || (n && n.isContentEditable)),
        text: (champ ? n.value.slice(n.selectionStart || 0, n.selectionEnd || 0) : String(win.getSelection() || '')).slice(0, 5000),
      });
    });
  });
  // (Deux doigts rapprochés, ou la molette avec Control : toutes les pages.)
  let [somme, dernier, fait] = [0, 0, false];
  sur(win, 'wheel', (e) => {
    if (!e.ctrlKey || e.defaultPrevented) return;
    e.preventDefault();
    if (e.timeStamp - dernier > 300) [somme, fait] = [0, false];
    dernier = e.timeStamp;
    somme += e.deltaY;
    if (fait || somme < 18) return;
    fait = true;
    if (!nav.cartes) nav.commande({ type: 'overview' });
  }, { passive: false });

  // ---- On la voit ou non ; tout est en pause ou non. ----
  o.veille = veille(win, () => o.vu || !la(), () => nav.enPause);

  // ---- De quoi elle a l'air : le papier où elle est écrite, la couleur qu'elle se donne. ----
  function couleurs() {
    if (!la() || !doc.body) return;
    const fond = (e) => e && hex(win.getComputedStyle(e).backgroundColor);
    const sombre = /dark/.test(win.getComputedStyle(doc.documentElement).colorScheme || '') && win.matchMedia('(prefers-color-scheme: dark)').matches;
    const nommee = [...doc.querySelectorAll('meta[name="theme-color" i]')].find((m) => !m.media || win.matchMedia(m.media).matches);
    let ton = '';
    if (nommee) {
      const essai = doc.createElement('i');
      essai.style.cssText = `display:none;color:${nommee.content}`;
      doc.documentElement.append(essai);
      ton = hex(win.getComputedStyle(essai).color);
      essai.remove();
    }
    o.look = {
      paper: fond(doc.documentElement) || fond(doc.body) || (sombre ? '#121212' : '#ffffff'), tone: ton || fond(doc.body) || fond(doc.documentElement) || '',
      kind: doc.querySelectorAll('article p, main p').length > 12 ? 'read' : doc.images.length > 24 ? 'show' : '',
    };
    o.bientot();
  }
}
