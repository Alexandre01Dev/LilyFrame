// The Enterprise page's words. See the release terms in LICENSE at the repository root.
const MAIL = 'ata@taillet.net'
export const mail = subject => `mailto:${MAIL}?subject=${encodeURIComponent(subject)}`
export const strings = {
  en: {
    page: 'LilyFrame for companies', about: 'New business software, light enough for the computers you already have. We build it with your team, starting with one screen.',
    // the title and its reason change with the case that the computers show: what one keeps, and why
    keep: 'Keep your', change: ['Change the', 'software.'], which: 'Your case', power: 'The computer’s power button', on: 'The computer is on.', off: 'The computer is off.',
    cases: [
      { id: 'in-house', name: 'In-house software', keep: 'PCs.', subject: 'A program to replace', lead: 'AI pushes up the price of memory, and of PCs with it. Your teams want light software. Rebuilt with LilyFrame, it gives a second life to the computers you already have, with no new machine to buy.' },
      { id: 'electron', name: 'An Electron app', keep: 'users.', subject: 'Our Electron app', lead: 'Your app stays open all day, next to all the others. With LilyFrame, your interface stays in HTML and CSS, with no whole browser to bring along. Enough to give your users some memory back.' },
      { id: 'sell', name: 'Software you sell', keep: 'customers.', subject: 'A program that we sell', lead: 'Your customers don’t want to buy new PCs for your software. Rebuilt with LilyFrame, it gives them a new interface and stays light on the machines they already have.' },
    ],
    show: 'Tell us about your software', subject: 'A program to replace', see: 'Compare the memory', drawn: 'Drawn examples, with invented companies. LilyFrame is made for Windows 10 and 11, 64-bit, and for macOS.',
    memory: { title: 'The same page, nearly four times less memory.', text: 'Many desktop apps are made with Electron, which brings a whole browser along. Meanwhile the data centres of AI buy up memory: in March, Gartner expected PCs to cost about 17% more in 2026. A lighter program leaves room for the others, on the machines you have.', unit: 'MB', sides: [['LilyFrame', 41.5, '#7FE09A'], ['Electron', 157.1, '#FF9A7D']], note: 'Each stick stands for 160 MB, 10 MB a chip. One small page, window hidden, ten seconds after it opened, on 64-bit Windows with Electron 45.6.1. One try, 6 December 2026. PC prices: <a href="https://www.computerworld.com/article/4138736/cheap-enterprise-pcs-not-anytime-soon-analysts.html">Gartner in Computerworld</a>, 2 March 2026.' },
    lab: 'Other screens, other ideas.', labText: 'A kiosk, a greenhouse, one day a car. Drawn examples with invented data, running here in your browser.',
    nano: { text: 'For very small screens, a watch or a thermostat, we are preparing LilyFrame Nano.', link: 'See the prototype' }, sector: 'Screen',
    sectors: {
      kiosk: { name: 'Kiosk', title: 'The kiosk at your entrance', text: 'The screen is a page, and so is the badge.', links: [['embed/', 'Put a page in your software']] },
      car: { name: 'Car', soon: 'A dream', title: 'One day, your car', text: 'Our long-term dream: the road, the music and the air on one screen. A drawn example.', brief: 'Our long-term dream. A drawn example.', links: [['computer/page/rendering.html', 'Explore 3D rendering']] },
      agent: { name: 'AI browser', soon: 'Soon', title: 'A browser in the background', text: 'Your team works on, it fills the list.', links: [['invisible/', 'See the invisible browser'], ['tests/', 'Test your app']] },
      farm: { name: 'Greenhouse', title: 'One interface, three displays', text: 'The same page takes the room it is given, from the panel to the pocket.', links: [['docs/en/reference/native.html', 'Embed the native engine']] },
      album: { name: 'Software', title: 'See what stays in memory', text: 'A closed album should keep nothing. Here, the pictures it forgets pile up.', links: [['scalpel/', 'Try Scalpel']] },
    },
    partner: { title: 'Let’s start with one screen.', text: ['A program made in-house years ago, one you sell to your customers, an Electron app that has grown heavy: show us the one you would like to change.', 'You pick the screen and the action that matters. We rebuild it with you, we measure before and after on one of your PCs, and you keep the results.'], write: 'Write to us', bring: 'What helps us answer', list: ['a picture of the screen', 'what the program is written in', 'the age of your PCs and their memory', 'the number of machines'] },
    licence: { title: 'Licensing and pricing', text: 'LilyFrame, Unbound and Scalpel are available under AGPLv3 regardless of revenue. For proprietary apps, Community is free in production below €1 million in consolidated group revenue for the last completed financial year. Enterprise comes with priority support: your agreement sets the price and the time to answer.', link: 'Compare licences and see examples' },
  },
  fr: {
    page: 'LilyFrame pour les entreprises', about: 'Des logiciels métier neufs, assez légers pour les PC que vous avez déjà. Nous les construisons avec votre équipe, en commençant par un écran.',
    keep: 'Gardez vos', change: ['Changez vos', 'logiciels.'], which: 'Votre cas', power: 'Le bouton de marche du PC', on: 'Le PC est allumé.', off: 'Le PC est éteint.',
    cases: [
      { id: 'in-house', name: 'Un logiciel maison', keep: 'PC.', subject: 'Un logiciel à remplacer', lead: 'L’IA fait monter le prix de la mémoire, et celui des PC avec. Vos équipes veulent des logiciels légers. Refaits avec LilyFrame, ils redonnent vie au matériel que vous avez déjà, sans rien racheter.' },
      { id: 'electron', name: 'Une app Electron', keep: 'utilisateurs.', subject: 'Notre app Electron', lead: 'Votre app reste ouverte toute la journée, à côté de toutes les autres. Avec LilyFrame, votre interface reste en HTML et en CSS, sans navigateur entier à emporter. De quoi rendre de la mémoire à vos utilisateurs.' },
      { id: 'sell', name: 'Un logiciel que vous vendez', keep: 'clients.', subject: 'Un logiciel que nous vendons', lead: 'Vos clients n’ont pas envie de racheter des PC pour votre logiciel. Refait avec LilyFrame, il leur apporte une interface neuve et reste léger sur les machines qu’ils ont déjà.' },
    ],
    show: 'Nous parler de votre logiciel', subject: 'Un logiciel à remplacer', see: 'Comparer la mémoire', drawn: 'Des exemples dessinés, avec des entreprises inventées. LilyFrame est fait pour Windows 10 et 11, en 64 bits, et pour macOS.',
    memory: { title: 'La même page, près de quatre fois moins de mémoire.', text: 'Beaucoup d’apps de bureau sont faites avec Electron, qui emporte un navigateur entier. Pendant ce temps, les centres de calcul de l’IA achètent la mémoire : en mars, Gartner prévoyait des PC environ 17 % plus chers en 2026. Un logiciel plus léger laisse de la place aux autres, sur les machines que vous avez.', unit: 'Mo', sides: [['LilyFrame', 41.5, '#7FE09A'], ['Electron', 157.1, '#FF9A7D']], note: 'Chaque barrette représente 160 Mo, 10 Mo par puce. Une petite page, fenêtre masquée, dix secondes après son ouverture, sous Windows 64 bits, avec Electron 45.6.1. Un essai, le 6 décembre 2026. Prix des PC : <a href="https://www.computerworld.com/article/4138736/cheap-enterprise-pcs-not-anytime-soon-analysts.html">Gartner dans Computerworld</a>, 2 mars 2026.' },
    lab: 'D’autres écrans, d’autres idées.', labText: 'Une borne, une serre, un jour une voiture. Des exemples dessinés, avec des données inventées, qui tournent ici dans votre navigateur.',
    nano: { text: 'Pour les tout petits écrans, une montre ou un thermostat, nous préparons LilyFrame Nano.', link: 'Voir le prototype' }, sector: 'Écran',
    sectors: {
      kiosk: { name: 'Borne', title: 'La borne de votre entrée', text: 'L’écran est une page, le badge aussi.', links: [['embed/', 'Mettre une page dans votre logiciel']] },
      car: { name: 'Voiture', soon: 'Un rêve', title: 'Un jour, votre voiture', text: 'Notre rêve à long terme : la route, la musique et l’air sur un seul écran. Un exemple dessiné.', brief: 'Notre rêve à long terme. Un exemple dessiné.', links: [['computer/page/rendering.html', 'Découvrir le rendu 3D']] },
      agent: { name: 'Navigateur IA', soon: 'Bientôt', title: 'Un navigateur en arrière-plan', text: 'Votre équipe travaille, il remplit la liste.', links: [['invisible/', 'Voir le navigateur invisible'], ['tests/', 'Tester votre app']] },
      farm: { name: 'Serre', title: 'Une interface, trois formats', text: 'La même page prend la place qu’on lui donne, du panneau à la poche.', links: [['docs/fr/reference/native.html', 'Intégrer le moteur natif']] },
      album: { name: 'Logiciels', title: 'Repérez la mémoire retenue', text: 'Un album fermé ne devrait rien garder. Ici, les photos oubliées s’empilent.', links: [['scalpel/', 'Essayer Scalpel']] },
    },
    partner: { title: 'Commençons par un écran.', text: ['Un logiciel fait en interne il y a des années, un logiciel que vous vendez, une app Electron devenue lourde : montrez-nous celui que vous aimeriez changer.', 'Vous choisissez l’écran et le geste qui compte. Nous le refaisons avec vous, nous mesurons avant et après sur un de vos PC, et vous gardez les résultats.'], write: 'Nous écrire', bring: 'Ce qui nous aide à répondre', list: ['une image de l’écran', 'le langage du logiciel', 'l’âge de vos PC et leur mémoire', 'le nombre de postes'] },
    licence: { title: 'Licences et tarifs', text: 'LilyFrame, Unbound et Scalpel sont disponibles sous AGPLv3 sans plafond de chiffre d’affaires. Pour une application propriétaire, Community est gratuite en production si le chiffre d’affaires consolidé du groupe est inférieur à un million d’euros sur le dernier exercice clos. Enterprise comprend un support prioritaire : le contrat fixe le tarif et le délai de réponse.', link: 'Comparer les licences et voir des exemples' },
  },
}
export { MAIL }
