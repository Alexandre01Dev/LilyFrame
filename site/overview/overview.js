// The list the owner reads: change it here when a page is added or finished.
const F = '../', L = '';
const groups = [
  { title: 'Versions actuelles', pages: [
    { shot: 'latest-home', name: 'LilyFrame', what: 'Une app. Tous vos écrans. Essayez les applications et comparez leur poids.', to: L + 'home/?lang=fr', more: [['English', L + 'home/?lang=en'], ['Entreprises', L + 'site/fr/enterprise.html']] },
    { shot: 'latest-unbound', name: 'Unbound', what: 'Ouvrez une application existante, explorez le navigateur et suivez la mémoire avec Scalpel.', to: L + 'computer/page/?lang=fr', more: [['English', L + 'computer/page/?lang=en'], ['Documentation', L + 'computer/page/docs.html?lang=fr'], ['Cinéma', L + 'computer/page/cinema.html?lang=fr']] },
    { shot: 'latest-learn', name: 'Apprendre LilyFrame', what: 'Créez une première application et découvrez comment LilyFrame compile son interface.', to: L + 'site/fr/learn/index.html', more: [['English', L + 'site/en/learn/index.html'], ['Guides', L + 'site/fr/guides/index.html']] },
  ] },
  { title: 'Morceau par morceau', pages: [
    { shot: 'draft-embed', name: 'Une page dans votre programme', what: 'Avalonia, C#, Swift, Java, Python, Rust et les autres.', to: L + 'home/sections/embed/?lang=fr', more: [['English', L + 'home/sections/embed/?lang=en']] },
    { shot: 'draft-drive', name: 'Le tableau de bord', what: 'Vitesse, destinations, musique, chauffage.', to: L + 'home/?lang=fr&draft' },
    { shot: 'draft-notebook', name: 'Le carnet de dessin', what: 'Pinceau, remplissage, miroir, plusieurs pages.', to: L + 'home/?lang=fr&draft' },
    { shot: 'draft-game', name: 'Le jeu avec sa visière', what: 'Le verre se courbe et suit la tête.', to: L + 'home/sections/game/pc/trial-all/?lang=fr' },
  ] },
  { title: 'Froglet', pages: [
    { large: 1, shot: 'froglet', name: 'L’accueil', what: 'La roue, les langages, Tadpole, l’éditeur.', to: F + 'fr/index.html', more: [['English', F + 'en/index.html']] },
    { large: 1, shot: 'book', name: 'La documentation', what: 'Plus de 400 pages. Les textes en attente de traduction restent en anglais.', to: F + 'fr/book/index.html', more: [['Première page', F + 'fr/book/01-hello.html'], ['Bibliothèque', F + 'fr/std/index.html'], ['Référence', F + 'fr/reference/index.html'], ['English', F + 'en/book/index.html']] },
    { shot: 'tadpole', name: 'Tadpole', what: 'Écrire du Froglet avec des blocs.', to: F + 'fr/tadpole.html', more: [['English', F + 'en/tadpole.html']] },
    { shot: 'letter', name: 'Mon rapport à l’IA', what: 'Votre lettre. J’attends votre relecture.', to: F + 'fr/ai.html', more: [['English', F + 'en/ai.html']] },
    { shot: 'mods', name: 'Scripts et mods', what: 'Charger du Froglet pendant que le programme tourne.', to: F + 'fr/notes/mods.html', more: [['English', F + 'en/notes/mods.html']] },
  ] },
  { title: 'Essais LilyFrame', pages: [
    { large: 1, shot: 'home', name: 'L’accueil', what: 'L’étang, les poids, le jeu, l’IA et le Studio.', to: L + 'home/?lang=fr', more: [['English', L + 'home/?lang=en']] },
    { large: 1, shot: 'docs', name: 'La documentation, partie IA', what: 'Six pages, avec des essais que l’on peut changer.', to: L + 'docs/ai/?lang=fr', more: [['Essayer un test', L + 'docs/ai/try.html?lang=fr'], ['English', L + 'docs/ai/?lang=en']] },
  ] },
  { title: 'Essais Unbound', pages: [
    { large: 1, shot: 'computer', name: 'Le vieux PC', what: 'Unbound Browser, dans lequel on navigue.', to: L + 'computer/?lang=fr', more: [['English', L + 'computer/?lang=en']] },
    { large: 1, shot: 'gl', name: 'LilyFrame en WebGL', what: 'Une page de la documentation, mise en page et dessinée par le vrai moteur.', to: L + 'unbound/gl/' },
    { shot: 'scalpel', name: 'Scalpel', what: 'Ouvrir une fenêtre et voir ce qui pèse.', to: L + 'scalpel/?lang=fr' },
    { shot: 'tilt', name: 'La page qui tourne', what: 'Une page en 3D, avec ses couches.', to: L + 'tilt/?lang=fr' },
    { shot: 'blocks', name: 'Le musée en cubes', what: 'Une page dans laquelle on marche.', to: L + 'blocks/?lang=fr' },
  ] },
  { title: 'Archives des premières maquettes', pages: [
    { large: 1, shot: 'draft-pizza', name: 'LilyFrame en chantier', what: 'Les liens de cet essai ouvrent les maquettes d’origine.', to: L + 'home/?lang=fr&draft', more: [['English', L + 'home/?lang=en&draft']] },
    { large: 1, shot: 'all-unbound', name: 'Première présentation d’Unbound', what: 'Le vieux PC, votre JavaScript, Scalpel, la page en 3D, puis ce qui vient bientôt.', to: L + 'all/unbound.html?lang=fr', more: [['English', L + 'all/unbound.html?lang=en']] },
    { shot: 'all-docs', name: 'La documentation de LilyFrame', what: 'Le plan entier, avec les pages écrites et celles qui manquent.', to: L + 'all/docs.html' },
  ] },
];
const now = [
  ['Une page dans votre programme', 'Froglet en premier et en grand. De vraies fenêtres Java, Swift, Python et Avalonia.'],
  ['Accueil de LilyFrame', 'La montre de course, le tourne-disque, le minuteur et Snake. Puis Godot, Unity et Unreal dans la partie du jeu.'],
  ['Le jeu', 'La visière, le vieux PC, le téléphone et l’ordinateur portable, réunis.'],
  ['Documentation de LilyFrame', 'Cours, guides, référence et exemples en français et en anglais.'],
  ['Unbound', 'Applications, Unbound Browser et Scalpel ont leurs propres menus. La documentation regroupe huit chapitres.'],
  ['Démonstrations d’Unbound', 'Le cinéma et les essais d’automatisation du navigateur. Les décisions de l’agent sont simulées localement.'],
  ['Des sites plus légers', 'Le JavaScript que Froglet et LilyFrame écrivent pour le web.'],
];
const el = (tag, cls, ...inside) => { const e = document.createElement(tag); if (cls) e.className = cls; e.append(...inside); return e };
const link = (text, to) => { const a = el('a', '', text); a.href = to; return a };
const main = document.getElementById('groups');
for (const group of groups) {
  const list = el('ul', 'pages');
  for (const page of group.pages) {
    const img = el('img'); img.src = `overview/${page.shot}.jpg`; img.alt = ''; img.decoding = 'async'; img.width = 720; img.height = 450;
    const shot = link('', page.to); shot.className = 'shot'; shot.tabIndex = -1; shot.setAttribute('aria-hidden', 'true'); shot.append(img);
    const li = el('li', page.large ? 'large' : '', shot, el('h3', '', link(page.name, page.to)), el('p', 'what', page.what));
    if (page.more) li.append(el('p', 'more', ...page.more.map(([t, to]) => link(t, to))));
    list.append(li);
  }
  main.append(el('section', '', el('h2', '', group.title), list));
}
main.append(el('section', '', el('h2', '', 'En ce moment'), el('ul', 'now', ...now.map(([b, s]) => el('li', '', el('b', '', b), el('span', '', s))))));
// A page being rebuilt may be missing for a moment: its links are then greyed.
// Asked one after the other, once the pictures are there.
await Promise.all([...document.images].map((i) => i.complete || new Promise((ok) => { i.onload = i.onerror = ok; })));
for (const a of document.querySelectorAll('main a')) { const r = await fetch(a.href, { method: 'HEAD' }).catch(() => null); if (r) a.classList.toggle('gone', !r.ok); }
