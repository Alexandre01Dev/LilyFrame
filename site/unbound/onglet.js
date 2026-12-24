// Un onglet : sa page, dans un iframe à lui ; ses adresses d'avant et d'après ; ce que le noyau sait de lui. Il ne décide de
// rien. D'après live/tab.cjs du navigateur, dont il a les faits et les mots.
import { History } from './page/historique.js';
import { ecoute } from './page.js';
import { servie, montree, RECHERCHE } from './sites.js';
import { nomme } from './recherche.js';
import { mots } from './mots.js';

let prochain = 1;
const codes = new Map(); // ce que le navigateur ajoute à une page (page/<nom>.js) : son texte, tel qu'il est dans le navigateur
export const code = async (nom) => {
  if (!codes.has(nom)) codes.set(nom, await (await fetch(new URL(`page/${nom}.js`, import.meta.url))).text());
  return codes.get(nom);
};
const canal = new MessageChannel();
const tours = [];
canal.port1.onmessage = () => tours.splice(0).forEach((f) => f());
/** Au prochain tour, avant tout script d'un document qui arrive. */
const auTour = (f) => { tours.push(f); canal.port2.postMessage(0); };

export class Onglet {
  constructor(nav) {
    Object.assign(this, {
      nav, id: prochain++, histoire: new History(), route: null, charge_: false, message: null, geste: false, doc: null, win: null,
      promis: '', icone: '', look: { kind: '', tone: '', paper: '' }, dit: '', zoom: 1, place: null, vu: false, parties: new Map(),
    });
    this.boite = document.createElement('div');
    this.boite.className = 'page';
    this.cadre = document.createElement('iframe');
    this.cadre.title = 'Page';
    this.boite.append(this.cadre);
    nav.pages.append(this.boite);
    this.habille();
  }
  /** La fin : il ne reste rien de sa page. */
  fini() {
    this.tour = null;
    this.doc = null;
    this.boite.remove();
  }

  // ---- Ce que le noyau en sait. ----
  get url() { return this.histoire.current ? this.histoire.current.url : ''; }
  /** S'il y a une page à voir. */
  get montrable() { return !this.message && this.histoire.live !== 0; }
  faits() {
    const { route, histoire, message } = this;
    return {
      id: this.id, url: this.url, title: (histoire.current && histoire.current.title) || '', icon: message ? '' : this.icone, pending: route && !route.committed && route.typed ? route.url : '',
      loading: this.charge_, stoppable: !!(route && !route.committed), back: histoire.canGoBack, forward: histoire.canGoForward, blank: !message && histoire.live === 0 && !this.promis,
      insecure: false, doubtful: false, version: '', problem: '', flet: false, ...this.look, message: message || {},
    };
  }
  /** Quelque chose en a changé : le noyau l'apprend, si c'est autre chose que la dernière fois. */
  change() {
    clearTimeout(this.du);
    this.du = null;
    if (!this.nav.onglets.includes(this)) return;
    const faits = this.faits(), dit = JSON.stringify(faits);
    if (dit === this.dit) return;
    this.dit = dit;
    this.nav.dis('tab', faits);
  }
  bientot() { this.du ??= setTimeout(() => this.change(), 60); }

  // ---- Ses pages. ----
  /** Un onglet du départ : il a son nom tout de suite, et sa page quand la première est dessinée, ou dès qu'on le choisit. */
  promet(url, titre) {
    this.histoire.commit(url, { failed: true });
    this.histoire.current.title = titre;
    this.promis = url;
    this.change();
  }
  vient() { if (this.promis) this.charge(this.promis, { replace: true }); }
  /** `de` : la page qui le demande ('' pour l'utilisateur) ; `at` : l'entrée où l'on revient. */
  charge(url, { de = '', replace = false, at = null, encore = false } = {}) {
    this.promis = '';
    if (/^unbound:/i.test(url)) return this.propre(url, { replace, at });
    const but = servie(url);
    if (but) url = but.adresse;
    // (Où elle était, pour le jour où l'on y revient.)
    if (this.win && this.montrable && this.histoire.current) this.histoire.current.scroll = [this.win.scrollX, this.win.scrollY];
    // (Un autre endroit de la même page : rien n'est chargé.)
    if (but && !encore && at === null && !this.message && this.win && url.includes('#') && url.split('#')[0] === this.url.split('#')[0]) return this.endroit(url, but.vrai);
    const route = { url, typed: !de, replace: replace || url === this.url, at, committed: false, but };
    this.route = route;
    this.charge_ = true;
    this.change();
    if (!but) return this.inconnue(route);
    this.guette();
    // (Jamais par `src` ni par un lien : le bouton Retour du visiteur garderait une entrée pour chaque page vue ici.)
    if (encore && this.win && !this.message) this.cadre.contentWindow.location.reload();
    else {
      const ici = this.cadre.contentWindow.location;
      if (ici.href.split('#')[0] === but.vrai.split('#')[0]) { ici.replace('about:blank'); this.guette(() => ici.replace(but.vrai)); } else ici.replace(but.vrai);
    }
  }
  /** Un endroit de la page où l'on est. */
  endroit(url, vrai) {
    this.muet = vrai;
    this.cadre.contentWindow.location.replace(vrai);
    if (url !== this.url) this.histoire.within(url, 'push');
    this.change();
  }
  /** Une page du navigateur même, que sa fenêtre dessine : la page d'avant reste derrière. */
  propre(url, { replace, at }) {
    this.route = null;
    this.histoire.commit(url, { replace, at, failed: true });
    this.montreMessage(this.nav.message({ kind: 'own', url }));
  }
  /** Rien n'est servi ici à cette adresse : la page d'erreur du navigateur. */
  inconnue(route) {
    const { url, but, typed } = route, hote = URL.canParse(url) ? new URL(url).host : url;
    // (`std.http`, écrit dans la barre d'adresse : c'est un nom de la documentation.)
    if (!but && typed && nomme(hote)) return this.charge(RECHERCHE.replace('%s', encodeURIComponent(hote)), { replace: route.replace });
    this.route = null;
    this.histoire.commit(url, { ...route, failed: true });
    const dit = { ...this.nav.message({ kind: 'failed', url, code: '' }), code: '' };
    this.montreMessage(but ? { ...dit, actions: ['retry'] } : { ...dit, title: hote || dit.title, text: mots.ailleurs, url: '', actions: [] });
  }
  montreMessage(message) {
    this.message = message;
    this.charge_ = false;
    this.change();
  }
  /** Le document suivant de l'iframe, dès qu'il est là : celui qu'on a demandé, ou celui où la page est allée d'elle-même. */
  guette(puis = () => this.arrive()) {
    const vieux = lu(this.cadre), tour = (this.tour = {}), longtemps = performance.now() + 60000;
    const regarde = () => {
      if (this.tour !== tour) return;
      const neuf = lu(this.cadre);
      if (neuf !== vieux && (neuf === null || neuf.defaultView)) { this.tour = null; return puis(); }
      setTimeout(regarde, performance.now() < longtemps ? 0 : 50); // (Aussi longtemps qu'il faut : le visiteur peut arrêter.)
    };
    setTimeout(regarde, 0);
  }
  arrive() {
    const win = this.cadre.contentWindow, doc = lu(this.cadre), [entree] = doc ? win.performance.getEntriesByType('navigation') : [];
    if (entree && entree.responseStatus >= 400) {
      // (Pas de page là. Elle est peut-être à l'autre place ; sinon, le site a la sienne pour le dire, et l'adresse reste.)
      if (!this.route) return this.charge(montree(win.location.href), { de: this.url, replace: !this.geste });
      const { but } = this.route, autre = but.sinon.shift() || (!this.route.perdue && (this.route.perdue = but.perdue));
      if (!autre) return this.inconnue(this.route);
      this.guette();
      return win.location.replace(autre);
    }
    const url = this.route && this.route.perdue ? this.route.url : doc && montree(win.location.href);
    if (!url) {
      // (Sortie de nos sites par un chemin qu'on ne pouvait arrêter : la page n'est pas gardée.)
      const route = { url: this.route ? this.route.url : 'about:blank', replace: true, at: null };
      this.cadre.contentWindow.location.replace('about:blank');
      return this.inconnue(route);
    }
    const route = this.route || { url, replace: !this.geste, at: null };
    route.committed = true;
    const autre = !this.url || new URL(this.url).host !== new URL(url).host;
    this.histoire.commit(url, route);
    Object.assign(this, { route: route.at !== null ? route : null, message: null, geste: false, doc: {}, win, parties: new Map(), charge_: true });
    if (autre) { this.icone = ''; this.look = { ...this.look, kind: '', tone: '' }; }
    ecoute(this, win, doc);
    this.change();
    this.nav.dis('committed', { id: this.id, url, title: this.histoire.current.title });
  }
  /** Le document s'en va : le suivant arrive. (Le tour d'après, il est là et aucun de ses scripts n'a couru.) */
  part_() {
    if (!this.boite.isConnected) return;
    const vieux = lu(this.cadre), tour = (this.tour = {});
    let essais = 0;
    const regarde = () => {
      if (this.tour !== tour) return;
      const neuf = lu(this.cadre);
      if (neuf !== vieux) { this.tour = null; return this.arrive(); }
      if (++essais < 200) auTour(regarde); else setTimeout(regarde, 4);
    };
    auTour(regarde);
  }
  chargee() {
    if (this.route && !this.route.committed) return;
    const { scroll } = this.histoire.current || {}, retour = this.route;
    this.charge_ = false;
    this.route = null;
    if (retour && retour.at !== null && scroll && this.win.scrollY === 0) this.win.scrollTo({ left: scroll[0], top: scroll[1], behavior: 'instant' });
    if (this === this.nav.actif) this.nav.donneCles();
    this.change();
  }
  va(delta) {
    const pas = this.histoire.go(delta);
    if (!pas) return;
    if (!('within' in pas)) return this.charge(pas.load, { at: pas.at });
    if (this.message) {
      // (La page derrière le message est toujours là.)
      this.message = null;
      this.histoire.index = this.histoire.liveAt;
      this.change();
    }
    if (!pas.within) return;
    const { url, etat, scroll } = this.histoire.entries[pas.at];
    this.revient(url, etat, pas.within);
    if (scroll) this.win.scrollTo({ left: scroll[0], top: scroll[1], behavior: 'instant' });
  }
  encore() {
    const url = (this.message && this.message.url) || this.url;
    if (url) this.charge(url, { replace: true, encore: true });
  }
  /** Il rend sa mémoire : sa page sera chargée de nouveau quand il sera choisi. */
  dort() {
    this.tour = this.doc = this.win = null;
    this.histoire.live = 0;
    this.histoire.liveAt = -1;
    this.cadre.contentWindow.location.replace('about:blank');
  }
  arrete() {
    if (!this.route || this.route.committed) return;
    this.route = null;
    this.tour = null;
    this.charge_ = false;
    this.cadre.contentWindow.stop();
    this.change();
  }
  /** La page va ailleurs : à la place de celle-ci quand elle le dit, ou quand personne ne l'a touchée. */
  quitte(vrai, { replace = false } = {}) {
    const adresse = montree(vrai) || vrai;
    if (/^https?:/i.test(adresse)) this.charge(adresse, { de: this.url, replace: replace || !this.geste });
  }

  // ---- Où elle est, comment on la voit. ----
  /** `boite` : sa place dans la fenêtre. Agrandie, la page est posée dans moins de points, montrés plus grands : elle le sait, comme partout. */
  mets(place, rond) {
    this.place = place;
    const { style } = this.boite, z = this.zoom;
    Object.assign(style, { left: `${place.x}px`, top: `${place.y}px`, width: `${place.width}px`, height: `${place.height}px`, borderRadius: `${rond}px` });
    Object.assign(this.cadre.style, { width: `${place.width / z}px`, height: `${place.height / z}px`, transform: z === 1 ? '' : `scale(${z})` });
  }
  montre(oui) {
    this.boite.classList.toggle('vue', oui);
    if (this.vu === oui) return;
    this.vu = oui;
    this.veille?.();
  }
  habille() { this.cadre.style.colorScheme = this.nav.sombre ? 'dark' : 'light'; }

  /** Ce que le navigateur ajoute à la page (page/<nom>.js), dont le code est donné une fois à chaque document. */
  async partie(nom, donne) {
    const { doc, win } = this;
    if (!doc) return;
    if (!this.parties.has(nom)) {
      if (nom === 'relief' && !(donne.near > 0)) return;
      const texte = codes.get(nom) ?? (await code(nom));
      if (this.doc !== doc) return;
      if (!this.parties.has(nom)) this.parties.set(nom, new win.Function('tell', 'location', texte)((dit) => this.doc === doc && this.partieDit(nom, dit), this.adresse(win)));
    }
    this.parties.get(nom)?.(donne);
  }
  /** Ce que ces morceaux lisent de l'adresse de la page : celle que le navigateur montre. (`href` sert à la comparer à ses liens : la vraie.) */
  adresse(win) {
    const o = this;
    return { get hostname() { return new URL(o.url).hostname; }, get href() { return win.location.href; } };
  }
  partieDit(nom, dit) {
    if (nom === 'find') this.nav.dis('found', { id: this.id, at: dit.at, count: dit.count });
    if (nom === 'reader') this.nav.dis('reads', { id: this.id, on: dit.on === true, left: dit.left === true });
  }
}
/** Le document d'un iframe ; null quand il est à un autre site que cette page. */
function lu(cadre) {
  try { return cadre.contentWindow.document; } catch { return null; }
}
