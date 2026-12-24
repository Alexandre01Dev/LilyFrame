// Toutes les pages à la fois, dans la profondeur. Le noyau dit où est chacune (model/overview.flet) ; ici elles y sont
// menées, vivantes. Leurs noms et ce qui est autour, c'est la fenêtre qui les dessine. D'après live/overview.cjs.
const ROND = { square: 0, soft: 7, round: 12 };
const DESSINE = 24; // le temps que ce qui vient d'être dit soit à l'écran avant la suite

export class Apercu {
  constructor(nav) {
    Object.assign(this, { nav, donne: null, fait: null, frais: false, apres: 0 });
  }
  /** Où le noyau les veut, atteint en `ms`. Juste après un autre ordre (d'où elles viennent), une fois celui-là dessiné. */
  suite(donne) {
    clearTimeout(this.apres);
    if (this.frais && donne.ms > 0) {
      this.apres = setTimeout(() => { this.donne = donne; this.nav.pose(); }, DESSINE);
      return;
    }
    this.donne = donne;
    this.frais = true;
    setTimeout(() => (this.frais = false), 0);
  }
  /** `boiteDe(onglet)` : la place de sa page quand elle est entière. */
  pose(boiteDe) {
    const { donne, nav } = this;
    if (!donne || this.fait === donne) return;
    this.fait = donne;
    const rond = ROND[nav.demande('setting', 'corners')] ?? 12, places = new Map(donne.list.map((un) => [un.id, un]));
    const allure = donne.ms > 0 ? `transform ${donne.ms}ms cubic-bezier(.25,.1,.25,1), opacity ${donne.ms}ms, border-radius ${donne.ms}ms` : 'none';
    for (const o of nav.onglets) {
      const un = places.get(o.id);
      o.montre(!!un && o.montrable);
      if (!un) continue;
      const { style } = o.boite;
      style.transition = allure;
      o.mets(boiteDe(o), un.turn ? Math.round((rond * 1000) / un.size) : nav.carte.round);
      Object.assign(style, { transform: un.turn ? `matrix3d(${un.turn})` : 'none', opacity: un.turn ? un.seen / 100 : 1, zIndex: un.rank });
    }
  }
  /** Les pages comme elles étaient. */
  fin() {
    if (!this.donne) return;
    clearTimeout(this.apres);
    this.donne = this.fait = null;
    for (const { boite } of this.nav.onglets) for (const nom of ['transition', 'transform', 'opacity', 'z-index']) boite.style.removeProperty(nom);
  }
}
