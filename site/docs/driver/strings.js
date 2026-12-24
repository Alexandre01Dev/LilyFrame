// The three examples, and what the driver says in each language. What the tool prints stays in its own words, in English (reader.js).
//   file: its page and its test are pages/<language>/<file>.html and <file>.test.flet; light: what its window sheds around it
//   fault: what is wrong in the page on purpose, and its correction; change: what to try once everything passes, in the test
export const EXAMPLES = {
  words: { file: 'telegram', light: '#EFDCA6', change: { en: ['"3 words"', '"4 words"'], fr: ['"3 mots"', '"4 mots"'] } },
  list: { file: 'boats', light: '#D5E8E2', change: { en: ['toHaveCount(3)', 'toHaveCount(4)'], fr: ['toHaveCount(3)', 'toHaveCount(4)'] } },
  form: { file: 'berth', light: '#B9DEE6', change: { en: ['"14"', '"12"'], fr: ['"14"', '"12"'] }, fault: ['metres.value > most', 'Number(metres.value) > Number(most)'] },
}

export const T = {
  en: {
    ai: 'AI', run: 'Run', pause: 'Pause', on: 'Go on', which: 'What to test',
    ask: { words: 'Does it count the words?', list: 'Does the list follow what I type?', form: 'Does it refuse a boat that is too long?' },
    files: 'The two files', test: 'The test, to read and to change', page: 'The page, to read and to change', window: 'The page being tested',
    hint: 'Click a line to see what it looks for on the page. You can change anything here, the page included.',
    note: 'Here your browser plays the test, slowly enough to follow. FrogLight runs the same lines without a window.',
    change: (a, b, n) => `Now write ${b} in place of ${a}, on line ${n}.`,
    mend: 'Let it mend', prepared: 'The correction was prepared for this page. No model is called.', back: 'Put the text back',
    found: n => n === 1 ? '1 element' : `${n || 'no'} element${n ? 's' : ''}`, waits: s => `waits ${s.toFixed(1)} s`, larger: 'The page at that instant, larger', smaller: 'Back to its place', unplayed: 'pictures are not compared here',
  },
  fr: {
    ai: 'IA', run: 'Lancer', pause: 'Pause', on: 'Reprendre', which: 'Que tester',
    ask: { words: 'Compte-t-il bien les mots ?', list: 'La liste suit-elle ce que j’écris ?', form: 'Refuse-t-il un bateau trop long ?' },
    files: 'Les deux fichiers', test: 'Le test, à lire et à changer', page: 'La page, à lire et à changer', window: 'La page que l’on teste',
    hint: 'Cliquez sur une ligne pour voir ce qu’elle cherche dans la page. Tout peut se changer ici, la page aussi.',
    note: 'Ici, votre navigateur joue le test, assez lentement pour qu’on le suive. FrogLight passe les mêmes lignes sans fenêtre.',
    change: (a, b, n) => `Écrivez maintenant ${b} à la place de ${a}, ligne ${n}.`,
    mend: 'Laisser corriger', prepared: 'La correction a été préparée pour cette page. Aucun modèle n’est appelé.', back: 'Remettre le texte',
    found: n => n ? `${n} élément${n > 1 ? 's' : ''}` : 'aucun élément', waits: s => `attend ${s.toFixed(1).replace('.', ',')} s`, larger: 'La page à cet instant, en grand', smaller: 'La remettre à sa place', unplayed: 'les images ne sont pas comparées ici',
  },
}
