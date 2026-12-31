// Every page of the site, once: the bar, the menu of a phone, the end of a page and the foot are all made from this list.
// `ready: false`: the page does not exist yet, so nothing shows it (?plan in the address shows how it will stand).
// `next`: the one page that follows; if it is not ready, the one after it.
export const PAGES = {
  home: { url: 'home/', ready: true, next: 'compare', en: ['Home', 'One app, on all your screens.'], fr: ['Accueil', 'Une app, tous vos écrans.'] },
  create: { url: 'create/', group: 'make', ready: false, next: 'ship', en: ['Create an app', 'Change a value, the list follows.'], fr: ['Créer une application', 'Changez une valeur, la liste suit.'] },
  ship: { url: 'ship/', group: 'make', ready: false, next: 'web', en: ['Compile and ship', 'What is in the file you hand over.'], fr: ['Compiler et livrer', 'Ce que contient le fichier que vous livrez.'] },
  // (a word of its own in the bar; in the menu of a phone and at the foot it is among the pages about making an app)
  froglet: { url: 'froglet/', near: 'make', ready: true, next: 'ai', en: ['Froglet', 'Change a value in the code, the pond follows.'], fr: ['Froglet', 'Changez une valeur dans le code, l’étang suit.'] },
  ai: { url: 'ai/', group: 'make', ready: true, next: 'tests', en: ['AI', 'Your assistant sees your app.'], fr: ['IA', 'Votre assistant voit votre app.'] },
  tests: { url: 'tests/', group: 'make', ready: true, next: 'web', en: ['Test your app', 'The same test on three screens.'], fr: ['Tester votre app', 'Le même test sur trois écrans.'] },
  // (`said`: its name aloud)
  web: { url: 'web/', said: 'LilyFramework', group: 'make', ready: true, next: 'compare', en: ['LilyFrame{work}', 'One project: the page, the app and the server.'], fr: ['LilyFrame{work}', 'Un seul projet\u00a0: la page, l’app et le serveur.'] },
  embed: { url: 'embed/', group: 'place', ready: true, next: 'enterprise', en: ['In your software', 'One new screen in the program you have.'], fr: ['Dans un logiciel', 'Un écran neuf dans le programme que vous avez.'] },
  games: { url: 'games/', group: 'place', ready: true, next: 'nano', en: ['Games and 3D', 'The life bar, the bag and the map are pages.'], fr: ['Jeux et 3D', 'La vie, le sac et la carte sont des pages.'] },
  nano: { url: 'nano/', group: 'place', ready: true, next: 'enterprise', en: ['Nano', 'A prototype for very small screens.'], fr: ['Nano', 'Un prototype pour les tout petits écrans.'] },
  compare: { url: 'compare/', ready: true, next: 'demos', en: ['Compare', 'Less memory, one engine, the same app.'], fr: ['Comparer', 'Moins de mémoire, un seul moteur, la même app.'] },
  demos: { url: 'demos/', ready: false, next: 'unbound', en: ['Demos', 'Real programs, filmed as they run.'], fr: ['Démonstrations', 'De vrais programmes, filmés en marche.'] },
  enterprise: { url: 'enterprise/', ready: true, next: 'compare', en: ['Enterprise', 'Keep your PCs, change the software.'], fr: ['Entreprises', 'Gardez vos PC, changez vos logiciels.'] },
  // (in the bar where there is room for it, and in the menu of a phone and at the foot everywhere: nav.css and design/nav/nav.fletx)
  licence: { url: 'licence/', ready: true, next: 'enterprise', en: ['Licences', 'Free, or on quote: find yours.'], fr: ['Licences', 'Gratuite, ou sur devis\u00a0: trouvez la vôtre.'] },
  // (the documentation is a site of its own, built beside this one: the language is in its path. On a page that has a guide, below, that one takes its place)
  docs: { url: 'docs/{lang}/learn/index.html', near: 'make', ready: true, en: ['Docs', 'Your first app, then all the rest.'], fr: ['Docs', 'Votre première app, puis tout le reste.'] },
  unbound: { url: 'computer/page/', beside: true, ready: true, next: 'scalpel', en: ['Unbound', 'For the app you already have.'], fr: ['Unbound', 'Pour l’application que vous avez déjà.'] },
  // (Scalpel has left the bar and the menu: the foot of every page leads to it)
  scalpel: { url: 'scalpel/', ready: true, next: 'compare', en: ['Scalpel', 'See where the memory goes.'], fr: ['Scalpel', 'Voyez où passe la mémoire.'] },
  invisible: { url: 'invisible/', of: 'unbound', ready: true, next: 'scalpel', en: ['Invisible browser', 'It opens websites in the background, for your code.'], fr: ['Navigateur invisible', 'Il ouvre des sites en arrière-plan, pour votre code.'] },
  // (`of`: the page whose bar names it; everywhere else, the menu of a phone and the foot do, by its third name. `ask`: what its address says after the language)
  guide: { url: 'computer/page/docs.html', ask: '&topic=scalpel', of: 'scalpel', ready: true, en: ['Docs', 'Measure an app, then compare two moments.', 'Scalpel documentation'], fr: ['Docs', 'Mesurez une app, puis comparez deux moments.', 'Documentation de Scalpel'] },
}
export const GROUPS = { make: { en: 'Create', fr: 'Créer' }, place: { en: 'Embed', fr: 'Intégrer' } }
/** The bar from left to right: a group opens its pages, a page is a link. */
export const BAR = ['make', 'place', 'froglet', 'compare', 'demos', 'enterprise', 'licence', 'docs'], BESIDE = ['unbound'], GUIDES = ['invisible', 'guide'], FOOT = ['unbound', 'scalpel', 'invisible', 'guide']

const plan = new URLSearchParams(location.search).has('plan')
export const ready = id => plan || PAGES[id].ready
export const inside = group => Object.keys(PAGES).filter(id => PAGES[id].group === group && ready(id))
/** The pages of a group, and those that go with it although the bar names them alone. */
export const listed = group => Object.keys(PAGES).filter(id => (PAGES[id].near ?? PAGES[id].group) === group && ready(id))
/** The page after this one, over those that are not there yet. */
export const after = id => { let n = PAGES[id]?.next; for (let i = 0; n && !ready(n) && i < 12; i++) n = PAGES[n].next; return n && n !== id ? n : null }
