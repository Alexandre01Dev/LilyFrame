// The words of the agent's window. The order of 48 sensors and the two requests are those of the Enterprise page; every figure is invented.
export const strings = {
  en: {
    window: 'Unbound Browser, a simulation', tabs: 'Open pages', agent: 'Agent', stage: 'Simulation', side: 'What the agent does', true: 'A simulation in your browser: rules stand in for the AI, nothing is sent.',
    yours: 'Your turn: I am watching.', again: 'The page has changed. I am looking again.', stopped: 'Stopped. The page is yours.', dropped: 'Dropped. Nothing was sent.', stop: 'Stop', drop: 'Drop it', restart: 'Start again', run: 'Start the agent',
    shop: {
      tab: 'Water Garden', short: 'Shop', url: 'water-garden.example', name: 'Water Garden', find: 'Search', sign: 'Sign in', mail: 'Email', test: 'lily@example.com', enter: 'Enter', hello: 'Hello, Lily', out: 'Sign out', cart: 'Cart', items: n => `Cart, ${n} item${n > 1 ? 's' : ''}`, add: 'Add', less: 'One fewer', more: 'One more', total: 'Total', price: v => `€${v}`, none: 'No water lily by that name.', word: 'yellow',
      list: [['Pink water lily', 14], ['Yellow water lily', 12], ['White water lily', 9], ['Blue lotus', 18]],
      start: 'I try the shop as a customer would.', goals: ['Sign-in', 'Search', 'Cart'],
      signed: 'The test account opens.', found: (n, w) => `“${w}” finds ${n ? n === 1 ? 'one water lily' : n + ' water lilies' : 'no water lily'}.`, right: 'The total follows.', wrong: (n, sum) => `${n} item${n > 1 ? 's' : ''} for €${sum}, and the total says €0.`,
      note: 'Note for the team', text: (n, sum) => `The cart total does not update: ${n} item${n > 1 ? 's' : ''} for €${sum}, and it shows €0. To fix before release.`, turn: 'The cart is wrong. What do we do?', ok: 'Approve the note', done: 'Note approved. It is ready for the team.',
    },
    stock: {
      tab: 'Order 018', short: 'Stock', url: 'warehouse.example/orders/018', what: 'moisture sensors', asked: 'ordered', label: 'In stock at the warehouse', shelf: (n, all) => `The shelf: ${n} sensors out of ${all}`,
      start: 'I compare the order with the shelf.', goals: ['Order', 'Warehouse', 'Gap'], first: '48 sensors ordered.', count: n => `${n} on the shelf.`, gap: n => n ? `${n} missing.` : 'Nothing is missing.',
      note: 'Reply to the customer', turn: n => n ? 'I have written a reply. Shall we keep it?' : 'All is there. Shall we tell the customer?', ok: 'Approve the reply', done: 'Reply approved. It is ready to go.',
      text: (n, all) => n >= all ? `Hello, all ${all} sensors are available. Would you like a single shipment?` : n === 0 ? `Hello, all ${all} sensors are out of stock. Shall we let you know when they are back?` : `Hello, we can ship ${n} of the ${all} sensors now. Would you like the ${all - n === 1 ? 'last one as soon as it is' : `other ${all - n} as soon as they are`} back in stock?`,
    },
    web: {
      tab: 'Pond notebook', short: 'Article', url: 'pond-notebook.example/july', site: 'Pond notebook', title: 'The water lilies are waking up', parts: [['In the morning', 'The flowers open with the first sun, one after the other.'], ['At night', 'They close, and the frogs take over.']], bare: 'A picture without a description', written: 'Description',
      start: 'I read the page as a screen reader does.', goals: ['Language', 'Headings', 'Picture'], language: 'The page says it is in English.', heads: (a, b) => `${a} title, ${b} headings, in order.`, miss: 'The picture has no description.', has: 'The picture has its description.',
      note: 'Description to add', turn: 'Shall I add this description?', text: () => 'A pink water lily, open on the pond at sunrise.', ok: 'Add it', done: 'Added: it now stands under the picture.',
    },
    support: {
      tab: 'Requests', short: 'Requests', url: 'help.example/inbox', inbox: 'Received', teams: ['Performance', 'Interface'], cut: 'Enregistrer les modifications', move: (what, where) => `${what} Now in: ${where}. Press to move it.`,
      list: [['Lily', 'The screen freezes after opening the album several times.'], ['Moss', 'The French label is cut off on the small screen.']],
      start: 'I read what came in this morning.', goals: ['Lily', 'Moss'], sorted: (team, mine) => mine ? `For ${team}.` : `You chose ${team}: I keep it.`,
      note: 'First reply to Lily', turn: 'Both are sorted. Shall we reply?', text: team => `Hello Lily, thank you for telling us. The ${team} team is on it. How large is the album, and how many times did you open it before the screen froze?`, ok: 'Approve the reply', done: 'Reply approved. It is ready to go.',
    },
  },
  fr: {
    window: 'Unbound Browser, une simulation', tabs: 'Pages ouvertes', agent: 'Agent', stage: 'Simulation', side: 'Ce que fait l’agent', true: 'Une simulation dans votre navigateur\u00a0: des règles jouent le rôle de l’IA, rien n’est envoyé.',
    yours: 'À vous\u00a0: je regarde.', again: 'La page a changé. Je regarde encore.', stopped: 'Arrêté. La page est à vous.', dropped: 'Écarté. Rien n’est parti.', stop: 'Arrêter', drop: 'Écarter', restart: 'Recommencer', run: 'Lancer l’agent',
    shop: {
      tab: 'Le Jardin d’eau', short: 'Boutique', url: 'jardin-deau.example', name: 'Le Jardin d’eau', find: 'Chercher', sign: 'Se connecter', mail: 'E-mail', test: 'lily@example.com', enter: 'Entrer', hello: 'Bonjour, Lily', out: 'Se déconnecter', cart: 'Panier', items: n => `Panier, ${n} article${n > 1 ? 's' : ''}`, add: 'Ajouter', less: 'Un de moins', more: 'Un de plus', total: 'Total', price: v => `${v}\u00a0€`, none: 'Aucun nénuphar de ce nom.', word: 'jaune',
      list: [['Nénuphar rose', 14], ['Nénuphar jaune', 12], ['Nénuphar blanc', 9], ['Lotus bleu', 18]],
      start: 'J’essaie la boutique comme un client.', goals: ['Connexion', 'Recherche', 'Panier'],
      signed: 'Le compte de test s’ouvre.', found: (n, w) => `«\u00a0${w}\u00a0» ${n ? `trouve ${n === 1 ? 'un nénuphar' : n + ' nénuphars'}` : 'ne trouve aucun nénuphar'}.`, right: 'Le total suit.', wrong: (n, sum) => `${n} article${n > 1 ? 's' : ''} pour ${sum}\u00a0€, et le total dit 0\u00a0€.`,
      note: 'Note pour l’équipe', text: (n, sum) => `Le total du panier ne suit pas\u00a0: ${n} article${n > 1 ? 's' : ''} pour ${sum}\u00a0€, et il affiche 0\u00a0€. À corriger avant de publier.`, turn: 'Le panier se trompe. On fait quoi\u00a0?', ok: 'Valider la note', done: 'Note validée. Elle est prête pour l’équipe.',
    },
    stock: {
      tab: 'Commande 018', short: 'Stock', url: 'depot.example/commandes/018', what: 'capteurs d’humidité', asked: 'demandés', label: 'En stock au dépôt', shelf: (n, all) => `L’étagère\u00a0: ${n} capteurs sur ${all}`,
      start: 'Je compare la commande à l’étagère.', goals: ['Commande', 'Dépôt', 'Écart'], first: '48 capteurs demandés.', count: n => `${n} sur l’étagère.`, gap: n => n > 1 ? `Il en manque ${n}.` : n ? 'Il en manque un.' : 'Il ne manque rien.',
      note: 'Réponse au client', turn: n => n ? 'J’ai écrit une réponse. On la garde\u00a0?' : 'Tout est là. On prévient le client\u00a0?', ok: 'Valider la réponse', done: 'Réponse validée. Elle est prête à partir.',
      text: (n, all) => n >= all ? `Bonjour, les ${all} capteurs sont disponibles. Souhaitez-vous une livraison en une fois\u00a0?` : n === 0 ? `Bonjour, les ${all} capteurs ne sont plus en stock. Souhaitez-vous être prévenu dès leur retour\u00a0?` : `Bonjour, nous pouvons livrer ${n} capteur${n > 1 ? 's' : ''} sur ${all} dès maintenant. Voulez-vous ${all - n > 1 ? `les ${all - n} autres` : 'le dernier'} au prochain arrivage\u00a0?`,
    },
    web: {
      tab: 'Carnet de l’étang', short: 'Article', url: 'carnet-etang.example/juillet', site: 'Carnet de l’étang', title: 'Les nénuphars se réveillent', parts: [['Le matin', 'Les fleurs s’ouvrent au premier soleil, l’une après l’autre.'], ['La nuit', 'Elles se ferment, et les grenouilles prennent la suite.']], bare: 'Une image sans description', written: 'Description',
      start: 'Je lis la page comme un lecteur d’écran.', goals: ['Langue', 'Titres', 'Image'], language: 'La page se dit en français.', heads: (a, b) => `${a} titre, ${b} intertitres, dans l’ordre.`, miss: 'L’image n’a pas de description.', has: 'L’image a sa description.',
      note: 'Description à ajouter', turn: 'J’ajoute cette description\u00a0?', text: () => 'Un nénuphar rose, ouvert sur l’étang au lever du soleil.', ok: 'L’ajouter', done: 'Ajoutée\u00a0: elle est maintenant sous l’image.',
    },
    support: {
      tab: 'Demandes', short: 'Demandes', url: 'aide.example/reception', inbox: 'Reçues', teams: ['Performance', 'Interface'], cut: 'Enregistrer les modifications', move: (what, where) => `${what} Maintenant dans\u00a0: ${where}. Appuyez pour la déplacer.`,
      list: [['Lily', 'L’écran se fige après plusieurs ouvertures de l’album.'], ['Moss', 'Le libellé français est coupé sur le petit écran.']],
      start: 'Je lis ce qui est arrivé ce matin.', goals: ['Lily', 'Moss'], sorted: (team, mine) => mine ? `Pour l’équipe ${team}.` : `Vous avez choisi ${team}\u00a0: je garde.`,
      note: 'Première réponse à Lily', turn: 'Les deux sont classées. On répond\u00a0?', text: team => `Bonjour Lily, merci pour votre message. L’équipe ${team} s’en occupe. Quelle taille fait l’album, et combien de fois l’avez-vous ouvert avant le blocage\u00a0?`, ok: 'Valider la réponse', done: 'Réponse validée. Elle est prête à partir.',
    },
  },
}
