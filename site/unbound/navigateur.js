// La fenêtre du navigateur, posée dans une page web : ses calques, où va chaque page, qui a le clavier. Elle ne décide de
// rien : ce qui arrive est dit au noyau (noyau/main.js, froglet/src/core.flet compilé tel quel), et ce qu'il répond est fait
// par la table de hote.js. D'après live/browser.cjs et live/program.cjs du navigateur.
//
// Les calques, du fond vers l'avant : la vraie fenêtre (fenetre/index.html), les pages, puis la même fenêtre encore, claire,
// pour ce qui flotte sur elles (dessus.html). Devant, à plat pendant que tout penche, une troisième : la barre du relief.
import { call } from './noyau/main.js';
import { Onglet } from './onglet.js';
import { Relief } from './relief.js';
import { Apercu } from './apercu.js';
import { veille } from './veille.js';
import { pages, prepare } from './recherche.js';
import { LANGUE, mots } from './mots.js';

export const MAC = /Mac|iP(hone|ad)/.test(navigator.platform || navigator.userAgent);
const px = ({ x, y, width, height }) => ({ left: `${x}px`, top: `${y}px`, width: `${width}px`, height: `${height}px` });

export class Navigateur {
  /** `boite` : l'élément où il est ; `FAIRE` : ce que chaque commande du noyau fait ; `ici` : ce qui change parce qu'on est dans une page web. */
  constructor(boite, FAIRE, ici) {
    Object.assign(this, {
      boite, FAIRE, ici, corps: boite.querySelector('.corps'), pages: boite.querySelector('.pages'), file: [], occupe: false, onglets: [], actif: null, ui: {}, prets: new Set(),
      place: { top: 84, left: 0, right: 0, bottom: 0 }, carte: { round: 0, mat: 0 }, panneaux: [], cartes: false, cles: 'page', voeu: null, flottant: false, sombre: true, raccourcis: [],
      flottante: null, proposees: [], enPlus: 0, cherchee: false, enPause: false, veilles: new Map(),
    });
    this.premiere = new Promise((r) => (this.dessinee = r)); // la première page est là
    globalThis.unbound = { fenetre: (win) => this.arrive(win) };
    this.fenetre = this.calque('fenetre', 'index', this.pages);
    this.dessus = this.calque('dessus', 'dessus', null);
    this.relief = new Relief(this);
    this.apercu = new Apercu(this);
    new ResizeObserver(() => this.mesure()).observe(this.corps);
  }
  calque(nom, fichier, avant) {
    const cadre = document.createElement('iframe');
    cadre.className = nom;
    cadre.title = { fenetre: 'Unbound Browser', dessus: mots.menus, devant: mots.relief }[nom];
    cadre.src = new URL(`fenetre/${fichier}.html`, import.meta.url).href;
    cadre.style.colorScheme = this.sombre ? 'dark' : 'light';
    if (nom === 'devant') this.boite.append(cadre); else this.corps.insertBefore(cadre, avant);
    return cadre;
  }
  get calques() { return [this.fenetre, this.dessus, this.devant].filter(Boolean); }

  // ---- Le noyau. ----
  /** Quelque chose est arrivé : le noyau l'apprend, et ce qu'il répond est fait. Ce que cela fait arriver attend la fin de tout. */
  dis(e, donne = {}) {
    this.file.push({ ...donne, e, w: 1, now: Date.now() });
    if (this.occupe) return;
    this.occupe = true;
    try {
      while (this.file.length) {
        for (const { c, ...dit } of JSON.parse(call('handle', JSON.stringify(this.file.shift())))) {
          try { this.FAIRE[c]?.(this, dit); } catch (erreur) { console.error(`Unbound Browser : ${c}`, erreur); }
        }
      }
    } finally {
      this.occupe = false;
    }
    this.repose();
  }
  commande(m) {
    const refus = this.ici.refuse(m);
    if (refus) return this.annonce(refus);
    this.dis('command', m.type === 'relief-at' ? this.relief.vise(m) : m);
  }
  demande(nom, donne = '') { return call('ask', nom, typeof donne === 'string' ? donne : JSON.stringify(donne)); }
  /** Ce que la fenêtre montre à la place d'une page : les mots sont ceux du noyau. */
  message(donne) { return JSON.parse(this.demande('message', donne)); }
  /** Une ligne que le navigateur dit de lui-même. */
  annonce(text) {
    if (this.flottant) this.dis('command', { type: 'close-over' });
    this.dis('vault-notice', { text });
  }

  // ---- Ses fenêtres (du Froglet, compilé) : ce qu'elles disent, ce qui leur est donné. ----
  /** Avant le premier script d'une fenêtre : par où elle parle, et de quoi la mettre en pause. */
  arrive(win) {
    this.veilles.set(win.frameElement.className.split(' ')[0], veille(win, () => true, () => this.enPause));
    return { send: (canal, texte) => this.entend(win, canal, texte) };
  }
  /** Tout s'arrête, ses fenêtres et ses pages, et garde son image ; puis repart. */
  pause(oui) {
    if (this.enPause === oui) return;
    this.enPause = oui;
    for (const change of this.veilles.values()) change();
    for (const o of this.onglets) o.veille?.();
  }
  /** Pendant qu'on écrit une adresse : ce que le noyau propose (onglets, favoris, historique), puis des pages de la documentation. Huit lignes en tout, comme lui. */
  propose(liste) {
    const [premiere] = (this.proposees = liste), adresses = new Set(liste.map(({ url }) => url));
    const plus = premiere && premiere.kind === 'search' ? pages(premiere.title, 8).filter(({ url }) => !adresses.has(url)).slice(0, 8 - liste.length) : [];
    this.enPlus = plus.length;
    return [...liste, ...plus];
  }
  /** On va écrire une adresse : l'index de la documentation est demandé, une fois ; ce qui était déjà proposé est refait avec lui. */
  async cherche() {
    if (this.cherchee) return;
    this.cherchee = true;
    if (!(await prepare()) || !this.proposees.length) return;
    this.FAIRE.ui(this, { channel: 'suggest', data: this.proposees });
    this.flotte();
  }
  entend(win, canal, texte) {
    const nom = win.frameElement.className.split(' ')[0];
    if (canal === 'do') {
      const m = JSON.parse(texte);
      if (m.type === 'focused' || m.type === 'typing') this.cherche();
      this.commande(m);
      if (this.cles === 'page' && !this.flottant && !this.voeu && nom === 'fenetre') this.donneCles();
    }
    if (canal === 'ready') this.prete(nom, win);
    if (canal === 'size' && nom === 'fenetre') this.mesure();
    if (canal === 'key') this.dis('shortcut', { code: texte });
    if (canal === 'select-all') {
      // (Ici un script peut le faire lui-même ; la fenêtre attend la touche, qui lui est dite.)
      const champ = win.document.activeElement;
      if (champ.select) champ.select();
      champ.dispatchEvent(new win.KeyboardEvent('keydown', { key: 'a', metaKey: true, bubbles: true, cancelable: true }));
    }
  }
  prete(nom, win) {
    this.prets.add(nom);
    win.document.documentElement.lang = LANGUE;
    this.habille(win.document);
    this.ici.relit(win, MAC);
    win.addEventListener('keydown', (e) => this.clavier(e, 'fenetre'));
    win.addEventListener('contextmenu', (e) => e.preventDefault());
    if (nom === 'devant') win.addEventListener('pointermove', (e) => e.target.closest?.('#relief') || this.commande({ type: 'relief-at', x: e.clientX, y: e.clientY }));
    for (const canal of Object.keys(this.ui)) this.donne(nom, canal);
    if (nom === 'fenetre') this.doigt(win), this.touched(win), this.boite.classList.add('prete');
    if (nom === 'fenetre') queueMicrotask(() => this.repose()); // (when it is the last to come, nothing else says that the first page is there)
  }
  /** Un doigt qui glisse sur « toutes les pages » y marche, comme la molette. */
  doigt(win) {
    let la = null;
    win.addEventListener('pointerdown', (e) => (la = this.cartes && e.pointerType === 'touch' ? e : null));
    win.addEventListener('pointermove', (e) => {
      if (!la || e.pointerId !== la.pointerId) return;
      this.commande({ type: 'overview-walk', dx: Math.round((la.clientX - e.clientX) * 2), dy: Math.round(la.clientY - e.clientY) });
      la = e;
    });
  }
  /** A tap on the address takes the whole of it, as a click does. (The window waits for the pointer to go up; but a finger is up again before the field has the focus.) */
  touched(win) {
    let first = false;
    win.addEventListener('pointerdown', ({ pointerType, target }) => (first = pointerType !== 'mouse' && target.id === 'address' && target !== win.document.activeElement), true);
    win.addEventListener('click', ({ target }) => { if (first && target.id === 'address') target.setSelectionRange(0, target.value.length); first = false; }, true);
  }
  /** Le relief est dit à la barre seule : deux fenêtres qui l'entendent le feraient avancer deux fois plus vite. */
  donne(nom, canal) {
    const pour = { fenetre: canal !== 'lean', dessus: !['lean', 'page', 'message'].includes(canal), devant: ['look', 'lean'].includes(canal) }[nom];
    if (pour && this.prets.has(nom)) this[nom].contentWindow.froglet.message(canal, JSON.stringify(this.ui[canal]));
  }
  habille(doc) { doc.documentElement.dataset.theme = this.sombre ? 'dark' : 'light'; }
  theme(sombre) {
    this.sombre = sombre;
    this.boite.classList.toggle('clair', !sombre);
    for (const cadre of this.calques) {
      cadre.style.colorScheme = sombre ? 'dark' : 'light';
      if (cadre.contentDocument) this.habille(cadre.contentDocument);
    }
    for (const o of this.onglets) o.habille();
  }

  // ---- Qui a le clavier. ----
  /** (Jamais pris au visiteur : seulement quand il est déjà dans le navigateur.) */
  get tenu() { return this.boite.contains(document.activeElement); }
  donneCles() {
    if (!this.tenu) return;
    const page = this.cles === 'page' && this.actif && this.actif.montrable && !this.cartes;
    if (page) this.donneA = Date.now();
    if (page && this.actif.web) this.actif.web.focus();
    else (page ? this.actif.cadre : this.fenetre).contentWindow.focus();
  }
  champ(nom) {
    if (!this.tenu) return;
    const cadre = nom === 'relief' ? this.devant : nom !== 'address' && this.ui.float && this.ui.float.over ? this.dessus : this.fenetre;
    cadre.contentWindow.focus();
    cadre.contentWindow.froglet?.message?.('focus', nom);
  }
  /** Une touche que personne n'a prise : un raccourci du navigateur, s'il en est un. (⌘T, ⌘N et ⌘W restent au navigateur du visiteur.) */
  clavier(e, ou) {
    if (!e.isTrusted || e.defaultPrevented) return;
    const main = MAC ? e.metaKey : e.ctrlKey;
    if (ou === 'page' && (e.key === 'Escape' || (main && !e.altKey && /^(Digit\d|Equal|Minus|Bracket(Left|Right))$/.test(e.code)))) {
      if (e.key !== 'Escape') e.preventDefault();
      return this.dis('shortcut', { code: e.code });
    }
    const trouve = main && this.raccourcis.find((un) => un.shift === e.shiftKey && un.alt === e.altKey && (un.alt ? e.code === `Key${un.touche}` : e.key.toUpperCase() === un.touche));
    if (!trouve) return;
    e.preventDefault();
    const [type, name] = trouve.run.split(':');
    this.commande(name ? { type, name } : { type });
  }

  // ---- Les onglets. ----
  /** `titre` : un onglet du départ, dont la page viendra plus tard (onglet.js, `promet`). */
  ouvre({ url = '', titre = '', background = false, after = null, into = 0, asks = '', de = '' } = {}) {
    const o = new Onglet(this);
    this.onglets.push(o);
    this.dis('opened', { id: o.id, after: after ? after.id : 0, background, into, url: '', asks });
    if (titre) o.promet(url, titre); else if (url) o.charge(url, { de });
    return o;
  }
  devantLui(o) {
    this.actif = o;
    if (!o) return;
    this.voeu ??= { cles: 'page' };
    o.vient();
  }
  /** L'utilisateur a pressé dans la page : elle a le clavier, et ce qui flotte se ferme. */
  touche(o) {
    if (this.cartes) return;
    if (o !== this.actif) return this.panneau(o) && this.commande({ type: 'select-tab', id: o.id });
    if (Date.now() - (this.donneA || 0) < 200) return;
    this.cles = 'page';
    if (this.flottant) this.dis('touched', { id: o.id });
  }
  /** L'autre bouton pressé dans une page : le menu du navigateur, avec ce qui est là. */
  contexte(o, m) {
    if (o !== this.actif || this.cartes) return;
    this.dis('context', { id: o.id, ...m, x: Math.round(o.place.x + m.x * o.zoom), y: Math.round(o.place.y + m.y * o.zoom) });
  }
  panneau(o) { return this.panneaux.find(({ id }) => id === o.id) || null; }
  voit(o) { return !this.cartes && o.montrable && (o === this.actif || !!this.panneau(o)); }

  // ---- Où va chaque chose. ----
  taille() { return { width: this.corps.clientWidth, height: this.corps.clientHeight }; }
  mesure() {
    const { width, height } = this.taille(), dit = `${width}x${height}`;
    if (!width || dit === this.mesuree || !this.commence) return;
    this.mesuree = dit;
    this.dis('size', { x: 0, y: 0, width, height });
  }
  /** Tout a été dit et fait : les pages vont où elles sont, le clavier à qui il est. */
  repose() {
    this.pose();
    this.flotte();
    if (this.prets.has('fenetre') && this.actif && !this.actif.charge_ && (this.actif.montrable || this.actif.message)) this.dessinee();
    const { voeu } = this;
    if (!voeu) return;
    this.voeu = null;
    this.cles = voeu.cles || 'fenetre';
    if (voeu.champ) this.champ(voeu.champ); else this.donneCles();
  }
  pose() {
    const { width, height } = this.taille(), { top, left, right, bottom } = this.place, { round, mat } = this.carte;
    const page = { x: left, y: top, width: Math.max(0, width - left - right), height: Math.max(0, height - top - bottom) };
    const dans = (b) => ({ x: b.x + mat, y: b.y + mat, width: Math.max(0, b.width - 2 * mat), height: Math.max(0, b.height - 2 * mat) });
    const boiteDe = (o) => dans(this.panneau(o) || page);
    this.boite.classList.toggle('cartes', this.cartes);
    if (this.cartes) return this.apercu.pose(boiteDe);
    this.apercu.fin();
    for (const o of this.onglets) {
      o.mets(boiteDe(o), round);
      o.montre(this.voit(o));
    }
  }
  /** Ce qui flotte sur les pages (un menu, une carte, ce qui est proposé) va où le noyau le dit. Une ligne en plus le fait plus haut de sa hauteur (core.flet). */
  flotte() {
    const place = this.flottante, ligne = { offers: 38, palette: 40 }[this.ui.float && this.ui.float.what] || 0;
    if (!place) return;
    if (place.shown) Object.assign(this.dessus.style, px({ ...place, height: place.height + ligne * this.enPlus }));
    this.dessus.classList.toggle('vue', place.shown);
  }
}
