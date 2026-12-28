// The Enterprise page's words. The licence: LICENSE at the root, version 2.0.
const MAIL = 'ata@taillet.net'
export const mail = subject => `mailto:${MAIL}?subject=${encodeURIComponent(subject)}`
export const strings = {
  en: {
    page: 'LilyFrame for companies', about: 'One interface for the control room, the tablet and the phone. We build it with your team, starting with one screen.',
    title: 'Your business software, from the desk to the field.', lead: 'One interface for the control room, the tablet and the phone. We build it with your team, starting with one screen.',
    show: 'Tell us about your project', subject: 'A screen to rebuild', try: 'See four more screens', drawn: 'A drawn example. The wind farm and its figures are invented.',
    lab: 'Four screens to try', labText: 'They run in your browser, with invented data. In your software, LilyFrame would draw them.', sector: 'Sector',
    sectors: {
      car: { name: 'Automotive', title: 'A cabin that feels like yours', text: 'The road, the music and the air on one screen. A drawn example.', brief: 'The road and the air on one screen. A drawn example.', links: [['computer/page/rendering.html', 'Explore 3D rendering']] },
      agent: { name: 'AI browser', soon: 'Soon', title: 'A browser in the background', text: 'Your team works on, it fills the list. A drawn example.', links: [['invisible/', 'See the invisible browser'], ['tests/', 'Test your app']] },
      farm: { name: 'Embedded', title: 'One interface, three displays', text: 'The same page takes the room it is given, from the panel to the pocket.', links: [['docs/en/reference/native.html', 'Embed the native engine']] },
      album: { name: 'Software', title: 'See what stays in memory', text: 'A closed album should keep nothing. Here, the pictures it forgets pile up.', links: [['scalpel/', 'Try Scalpel']] },
    },
    partner: { title: 'Let’s work on a real screen.', text: ['We are looking for a few teams with an interface to rebuild. You pick the screen and the action that matters. We port it with you, we measure before and after, and you keep the results.'], write: 'Write to us', bring: 'What helps us answer', list: ['the system and the machine it runs on', 'a picture of the screen', 'the memory it may use', 'the number of machines'] },
    licence: { title: 'Licence and price', text: 'Froglet is free for everyone, companies included. LilyFrame is free in production below €1 million of group revenue a year. Above that, or for Unbound, write to us: we will find what suits your team.' },
  },
  fr: {
    page: 'LilyFrame pour les entreprises', about: 'Une seule interface pour le poste de contrôle, la tablette et le téléphone. Nous la construisons avec votre équipe, en commençant par un écran.',
    title: 'Vos logiciels métier, du bureau au terrain.', lead: 'Une seule interface pour le poste de contrôle, la tablette et le téléphone. Nous la construisons avec votre équipe, en commençant par un écran.',
    show: 'Nous parler de votre projet', subject: 'Un écran à refaire', try: 'Voir quatre autres écrans', drawn: 'Un exemple dessiné. Le parc et ses chiffres sont inventés.',
    lab: 'Quatre écrans à essayer', labText: 'Ils tournent dans votre navigateur, avec des données inventées. Dans votre logiciel, c’est LilyFrame qui les dessinerait.', sector: 'Secteur',
    sectors: {
      car: { name: 'Automobile', title: 'Un habitacle à votre mesure', text: 'La route, la musique et l’air sur un seul écran. Un exemple dessiné.', brief: 'La route et l’air sur un seul écran. Un exemple dessiné.', links: [['computer/page/rendering.html', 'Découvrir le rendu 3D']] },
      agent: { name: 'Navigateur IA', soon: 'Bientôt', title: 'Un navigateur en arrière-plan', text: 'Votre équipe travaille, il remplit la liste. Un exemple dessiné.', links: [['invisible/', 'Voir le navigateur invisible'], ['tests/', 'Tester votre app']] },
      farm: { name: 'Embarqué', title: 'Une interface, trois formats', text: 'La même page prend la place qu’on lui donne, du panneau à la poche.', links: [['docs/fr/reference/native.html', 'Intégrer le moteur natif']] },
      album: { name: 'Logiciels', title: 'Repérez la mémoire retenue', text: 'Un album fermé ne devrait rien garder. Ici, les photos oubliées s’empilent.', links: [['scalpel/', 'Essayer Scalpel']] },
    },
    partner: { title: 'Travaillons sur un vrai écran.', text: ['Nous cherchons quelques équipes qui ont une interface à refaire. Vous choisissez l’écran et le geste qui compte. Nous le portons avec vous, nous mesurons avant et après, et vous gardez les résultats.'], write: 'Nous écrire', bring: 'Ce qui nous aide à répondre', list: ['le système et la machine visés', 'une image de l’écran', 'la mémoire disponible', 'le nombre de postes'] },
    licence: { title: 'Licence et tarif', text: 'Froglet est gratuit pour tout le monde, entreprises comprises. LilyFrame est gratuit en production si votre groupe réalise moins d’un million d’euros de chiffre d’affaires par an. Au-delà, ou pour Unbound, écrivez-nous\u00a0: nous trouverons ce qui convient à votre équipe.' },
  },
}
export { MAIL }
