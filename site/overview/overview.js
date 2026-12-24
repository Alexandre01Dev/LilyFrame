// The list the owner reads: change it here when a page is added or finished.
const F = '../', L = '';
const groups = [
  { title: 'Tout réuni, en l’état', pages: [
    { large: 1, shot: 'draft-pizza', name: 'Le site de LilyFrame', what: 'L’accueil avec tout ce qui est en cours. Ses liens mènent à la page Unbound et à la documentation, dans le même état.', to: L + 'home/?lang=fr&draft', more: [['English', L + 'home/?lang=en&draft']] },
    { large: 1, shot: 'all-unbound', name: 'La page Unbound entière', what: 'Le vieux PC, votre JavaScript, Scalpel, la page en 3D, puis ce qui vient bientôt.', to: L + 'all/unbound.html?lang=fr', more: [['English', L + 'all/unbound.html?lang=en']] },
    { shot: 'all-docs', name: 'La documentation de LilyFrame', what: 'Le plan entier, avec les pages écrites et celles qui manquent.', to: L + 'all/docs.html' },
  ] },
  { title: 'Morceau par morceau', pages: [
    { shot: 'draft-embed', name: 'Une page dans votre programme', what: 'Avalonia, C#, Swift, Java, Python, Rust et les autres.', to: L + 'home/sections/embed/?lang=fr', more: [['English', L + 'home/sections/embed/?lang=en']] },
    { shot: 'draft-drive', name: 'Le tableau de bord', what: 'Vitesse, destinations, musique, chauffage.', to: L + 'home/?lang=fr&draft' },
    { shot: 'draft-notebook', name: 'Le carnet de dessin', what: 'Pinceau, remplissage, miroir, plusieurs pages.', to: L + 'home/?lang=fr&draft' },
    { shot: 'draft-game', name: 'Le jeu avec sa visière', what: 'Le verre se courbe et suit la tête.', to: L + 'home/sections/game/pc/trial-all/?lang=fr' },
  ] },
  { title: 'Froglet', pages: [
    { large: 1, shot: 'froglet', name: 'L’accueil', what: 'La roue, les langages, Tadpole, l’éditeur.', to: F + 'fr/index.html', more: [['English', F + 'en/index.html']] },
    { large: 1, shot: 'book', name: 'La documentation', what: 'Plus de 400 pages, en français et en anglais.', to: F + 'fr/book/index.html', more: [['Première page', F + 'fr/book/01-hello.html'], ['Bibliothèque', F + 'fr/std/index.html'], ['Référence', F + 'fr/reference/index.html'], ['English', F + 'en/book/index.html']] },
    { shot: 'tadpole', name: 'Tadpole', what: 'Écrire du Froglet avec des blocs.', to: F + 'fr/tadpole.html', more: [['English', F + 'en/tadpole.html']] },
    { shot: 'letter', name: 'Mon rapport à l’IA', what: 'Votre lettre. J’attends votre relecture.', to: F + 'fr/ai.html', more: [['English', F + 'en/ai.html']] },
    { shot: 'mods', name: 'Scripts et mods', what: 'Charger du Froglet pendant que le programme tourne.', to: F + 'fr/notes/mods.html', more: [['English', F + 'en/notes/mods.html']] },
  ] },
  { title: 'LilyFrame', pages: [
    { large: 1, shot: 'home', name: 'L’accueil', what: 'L’étang, les poids, le jeu, l’IA et le Studio.', to: L + 'home/?lang=fr', more: [['English', L + 'home/?lang=en']] },
    { large: 1, shot: 'docs', name: 'La documentation, partie IA', what: 'Six pages, avec des essais que l’on peut changer.', to: L + 'docs/ai/?lang=fr', more: [['Essayer un test', L + 'docs/ai/try.html?lang=fr'], ['English', L + 'docs/ai/?lang=en']] },
  ] },
  { title: 'Unbound', pages: [
    { large: 1, shot: 'computer', name: 'Le vieux PC', what: 'Unbound Browser, dans lequel on navigue.', to: L + 'computer/?lang=fr', more: [['English', L + 'computer/?lang=en']] },
    { large: 1, shot: 'gl', name: 'LilyFrame en WebGL', what: 'Une page de la documentation, mise en page et dessinée par le vrai moteur.', to: L + 'unbound/gl/' },
    { shot: 'scalpel', name: 'Scalpel', what: 'Ouvrir une fenêtre et voir ce qui pèse.', to: L + 'scalpel/?lang=fr' },
    { shot: 'tilt', name: 'La page qui tourne', what: 'Une page en 3D, avec ses couches.', to: L + 'tilt/?lang=fr' },
    { shot: 'blocks', name: 'Le musée en cubes', what: 'Une page dans laquelle on marche.', to: L + 'blocks/?lang=fr' },
  ] },
];
const now = [
  ['Une page dans votre programme', 'Froglet en premier et en grand. De vraies fenêtres Java, Swift, Python et Avalonia.'],
  ['Accueil de LilyFrame', 'La montre de course, le tourne-disque, le minuteur et Snake. Puis Godot, Unity et Unreal dans la partie du jeu.'],
  ['Le jeu', 'La visière, le vieux PC, le téléphone et l’ordinateur portable, réunis.'],
  ['Documentation de LilyFrame', 'Quatorze leçons et dix guides. L’habillage est en cours, les leçons suivent.'],
  ['Page Unbound', 'Les disquettes du vieux PC, et le lien entre votre JavaScript et la page.'],
  ['Bientôt, sur la page Unbound', 'Les films faits avec du code, et le navigateur qu’un agent pilote.'],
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
