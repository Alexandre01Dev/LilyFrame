// Every word of the section, in English and in French. The names of the buttons are those of the real Studio.
export const strings = {
  en: {
    title: 'Ask for a change, keep what you like.', soon: 'Coming soon',
    lead: 'In LilyFrame Studio, AI assistants work on the page with you. Each change shows on the page and in your own files, and nothing stays unless you keep it.',
    desk: 'Desktop', phone: 'Phone', page: 'The page on {0}. Arrows choose an element, Enter changes its words.', rest: 'The part of the page that is shown',
    // asking
    ask: 'What should change?', send: 'Send', note: 'The answers are prepared: no model runs here, and nothing you type leaves this page.',
    nothing: 'No answer is prepared for that. These would work.', which: 'Which part of the page? Click it, or name it as in these.', examples: ['a larger title', 'the button in green', 'no wheel on the phone'], already: 'The page is already like that.',
    ai: 'AI', who: { layout: 'Layout', words: 'Words', contrast: 'Contrast', you: 'You' }, and: ' and ', works: '{0} at work', skip: 'Skip to the end',
    contrast: 'Contrast {0}', low: 'Contrast {0}: too low for a text', check: 'Then checks every text', reading: 'Reading every text', read: 'All texts checked, contrast {0} at the lowest',
    // deciding
    keepAll: 'Keep all', keep: 'Keep {0} of {1}', refuse: 'Refuse all', before: 'Before / after', proposed: ['1 change proposed', '{0} changes proposed'],
    kept: ['1 change kept, in your files.', '{0} changes kept, in your files.'], refused: 'Nothing was kept. Your files are as they were.',
    // revisions
    revisions: 'Revisions', hint: 'Each change you keep makes a revision. Click one to go back to it, or drag from one to another to compare them.', tap: 'Each change you keep makes a revision. Tap one to go back to it.',
    undo: 'Undo', redo: 'Redo', again: 'Start again', compare: 'Compare', done: 'Done', between: 'Revision {0} on the left, {1} on the right', opened: 'When opened', more: '{0} and {1} more', waiting: 'Not kept yet', yours: 'You decide',
    // files
    files: 'Your files', unchanged: ['1 line unchanged', '{0} lines unchanged'], changed: ['1 line changed', '{0} lines changed'], would: ['1 line would change', '{0} lines would change'], asOpened: '{0} lines, as you opened them',
    // by hand
    pull: 'Pull an edge', type: ['Double-click a text to write in it.', 'Tap a text twice to write in it.'], grip: { pad: ['Padding, top', 'Padding, right', 'Padding, bottom', 'Padding, left'], radius: 'Radius', size: 'Size', width: 'Width' },
    did: { pad: '{0}, padding', radius: '{0}, radius', size: '{0}, size', width: '{0}, width', text: '{0}, words' },
    computed: 'This text is computed by code: change it in the code.', empty: 'The text cannot be empty.',
  },
  fr: {
    title: 'Demandez, et gardez ce qui vous plaît.', soon: 'Bientôt',
    lead: 'Dans LilyFrame Studio, des assistants IA travaillent sur la page avec vous. Chaque changement se voit sur la page et dans vos propres fichiers, et rien ne reste sans votre accord.',
    desk: 'Ordinateur', phone: 'Téléphone', page: 'La page sur {0}. Les flèches choisissent un élément, Entrée change ses mots.', rest: 'La partie de la page qui est montrée',
    ask: 'Que faut-il changer ?', send: 'Envoyer', note: 'Les réponses sont préparées : aucun modèle ne tourne ici, et rien de ce que vous tapez ne quitte cette page.',
    nothing: 'Aucune réponse n’est prête pour cela. Celles-ci marcheraient.', which: 'Quelle partie de la page ? Cliquez dessus, ou nommez-la comme ici.', examples: ['un titre plus grand', 'le bouton en vert', 'sans la roue sur le téléphone'], already: 'La page est déjà ainsi.',
    ai: 'IA', who: { layout: 'Mise en page', words: 'Textes', contrast: 'Contraste', you: 'Vous' }, and: ' et ', works: '{0} au travail', skip: 'Aller à la fin',
    contrast: 'Contraste {0}', low: 'Contraste {0} : trop faible pour un texte', check: 'Puis vérifie chaque texte', reading: 'Lecture de chaque texte', read: 'Textes vérifiés, contraste de {0} au plus bas',
    keepAll: 'Tout garder', keep: 'Garder {0} sur {1}', refuse: 'Tout refuser', before: 'Avant / après', proposed: ['1 changement proposé', '{0} changements proposés'],
    kept: ['1 changement gardé, dans vos fichiers.', '{0} changements gardés, dans vos fichiers.'], refused: 'Rien n’a été gardé. Vos fichiers sont comme avant.',
    revisions: 'Révisions', hint: 'Chaque changement gardé fait une révision. Cliquez sur l’une pour y revenir, ou glissez de l’une à l’autre pour les comparer.', tap: 'Chaque changement gardé fait une révision. Touchez-en une pour y revenir.',
    undo: 'Annuler', redo: 'Refaire', again: 'Recommencer', compare: 'Comparer', done: 'Terminé', between: 'Révision {0} à gauche, {1} à droite', opened: 'À l’ouverture', more: '{0} et {1} autres', waiting: 'Pas encore gardé', yours: 'À vous de choisir',
    files: 'Vos fichiers', unchanged: ['1 ligne inchangée', '{0} lignes inchangées'], changed: ['1 ligne changée', '{0} lignes changées'], would: ['1 ligne changerait', '{0} lignes changeraient'], asOpened: '{0} lignes, comme à l’ouverture',
    pull: 'Tirez un bord', type: ['Double-cliquez sur un texte pour l’écrire vous-même.', 'Touchez un texte deux fois pour l’écrire vous-même.'], grip: { pad: ['Intérieur, haut', 'Intérieur, droite', 'Intérieur, bas', 'Intérieur, gauche'], radius: 'Arrondi', size: 'Taille', width: 'Largeur' },
    did: { pad: '{0}, intérieur', radius: '{0}, arrondi', size: '{0}, taille', width: '{0}, largeur', text: '{0}, texte' },
    computed: 'Ce texte est calculé par du code : changez-le dans le code.', empty: 'Le texte ne peut pas être vide.',
  },
}
/** Puts values in the {0}, {1} of a sentence; when there are two sentences, the first one is for one thing. */
export const fill = (s, ...v) => (Array.isArray(s) ? s[+(v[0] !== 1)] : s).replace(/\{(\d)\}/g, (_, i) => v[i])
/** A contrast, with one decimal and the comma or the point of the language. */
export const decimal = (n, lang) => n.toFixed(1).replace('.', lang === 'fr' ? ',' : '.')
