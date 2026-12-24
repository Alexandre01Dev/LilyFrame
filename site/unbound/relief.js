// Le relief : le navigateur entier penche, sa fenêtre et sa page comme un seul objet. Le noyau dit de combien (model/relief.flet :
// `turn`, `behind`, `beside`, `near`) ; page/relief.js, le vrai, lève ce qui est dans chaque document. D'après live/relief.cjs.
import { code } from './onglet.js';

// Ce qui, de la fenêtre, est une chose posée dessus : page/relief.js lève d'un site ce que celui-ci lui nomme (`data-relief`).
const LEVE = '.moss-tab, .moss-address, .moss-bookmark, .moss-engine';

export class Relief {
  constructor(nav) {
    Object.assign(this, { nav, onglet: null, tranches: [], leve: null });
    code('relief').then((texte) => (this.texte = texte));
  }
  suite({ id, shown, turn, behind, side, ...donne }) {
    const { nav } = this, o = nav.onglets.find((un) => un.id === id);
    if (this.onglet && this.onglet !== o) this.fin();
    if (!o || !shown) return this.fin();
    if (!this.onglet) nav.boite.classList.add('penche');
    this.onglet = o;
    nav.corps.style.transform = `matrix3d(${turn})`;
    this.epaisseur(behind, donne.style === 'glass');
    o.partie('relief', donne);
    this.fenetre({ ...donne, own: true });
  }
  /** L'épaisseur du navigateur : des plaques de sa forme derrière lui, la plus lointaine d'abord. De verre, elles sont claires et s'ajoutent. */
  epaisseur(derriere, verre) {
    const { corps } = this.nav;
    while (this.tranches.length > derriere.length) this.tranches.pop().remove();
    derriere.forEach((tour, n) => {
      if (!this.tranches[n]) {
        const plaque = (this.tranches[n] = document.createElement('i'));
        plaque.className = 'tranche';
        corps.before(plaque);
      }
      Object.assign(this.tranches[n].style, { transform: `matrix3d(${tour})`, opacity: verre ? (n ? 0.09 : 0.5) : 1 });
      this.tranches[n].classList.toggle('verre', verre);
    });
  }
  /** Les parties de la fenêtre se lèvent comme celles de la page, par le même script. */
  fenetre(donne) {
    const win = this.nav.fenetre.contentWindow;
    if (!this.texte || !win.document.body) return;
    this.leve ??= new win.Function('tell', this.texte)(() => {});
    for (const e of win.document.querySelectorAll(LEVE)) if (!e.hasAttribute('data-relief')) e.setAttribute('data-relief', '');
    this.leve(donne);
  }
  /** Le noyau penche une page ; ici c'est tout le navigateur. Sa barre est donc posée sur lui entier, et le pointeur y est pris de bord à bord. */
  entier(donne) {
    const { width, height } = this.nav.taille();
    return { ...donne, x: 0, y: 0, width, height };
  }
  vise(m) {
    const { width, height } = this.nav.taille(), page = this.onglet && this.onglet.place;
    return page ? { ...m, x: Math.round(page.x + (m.x * page.width) / width), y: Math.round(page.y + (m.y * page.height) / height) } : m;
  }
  /** La molette, pendant qu'il penche : la page avance. */
  avance(dx, dy) {
    if (this.onglet) this.onglet.partie('relief', { dx, dy });
  }
  /** Tout comme avant. */
  fin() {
    const { onglet, nav } = this;
    if (!onglet) return;
    this.onglet = null;
    for (const plaque of this.tranches.splice(0)) plaque.remove();
    nav.corps.style.transform = '';
    onglet.partie('relief', { near: 0 });
    this.leve?.({ near: 0 });
    for (const e of nav.fenetre.contentDocument.querySelectorAll('[data-relief]')) e.removeAttribute('data-relief');
    nav.boite.classList.remove('penche');
    nav.pose();
  }
}
