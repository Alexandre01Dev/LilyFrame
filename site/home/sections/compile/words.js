// The words of the section. What a .lfb holds: docs/froglight.md, "One file". The two times and the two weights: docs/embedding.md,
// "What a small interface costs", 23 December 2026 (bindings/measures/run.sh). Both interfaces of that measure are shown by LilyFrame.
export const FIGURES = [{ open: [46, 52], memory: 12 }, { open: [208, 231], memory: 32 }]
export const strings = {
  en: {
    title: 'Your HTML and CSS, compiled into the app.', lead: 'Watch each line find its place. Point at one: its part of the interface lights up.',
    steps: [['You write', 'HTML and CSS, as today.'], ['LilyFrame compiles', 'Each line finds its place.'], ['You ship one file', 'It is all inside, ready.'], ['Your user opens it', 'The interface is there.']],
    slider: 'From the code to the open app', layers: ['HTML', 'CSS', 'Images', 'Fonts'], file: 'chat.lfb', scene: 'The code of a small chat goes into its window, line by line; the window closes into one file, and the file opens',
    chat: { room: 'Everyone', write: 'Write to everyone', said: [['Lily', 'Lily pad ready.'], ['Moss', 'Four slices?'], ['Mint', 'With flies.'], ['Lily', 'Without.']] },
    race: 'And without JavaScript, it opens sooner.', sides: ['Its logic in Froglet, compiled', 'Its logic in JavaScript'], to: 'to', ms: 'ms', memory: n => `${n} MB in memory`,
    note: 'Two versions of another small interface, both shown by LilyFrame. Apple silicon Mac, macOS 27, 23 December 2026, busy with other work: 300 by 260, drawn in memory by the processor.', js: 'You want to keep your JavaScript?', unbound: 'See the Unbound project',
  },
  fr: {
    title: 'Votre HTML et votre CSS, compilés dans l’app.', lead: 'Regardez chaque ligne trouver sa place. Montrez-en une\u00a0: sa partie de l’interface s’allume.',
    steps: [['Vous écrivez', 'Du HTML et du CSS, comme aujourd’hui.'], ['LilyFrame compile', 'Chaque ligne trouve sa place.'], ['Vous livrez un fichier', 'Tout est dedans, déjà prêt.'], ['Votre utilisateur l’ouvre', 'L’interface est là.']],
    slider: 'Du code à l’app ouverte', layers: ['HTML', 'CSS', 'Images', 'Polices'], file: 'chat.lfb', scene: 'Le code d’un petit chat entre dans sa fenêtre, ligne par ligne\u00a0; la fenêtre se referme en un seul fichier, et le fichier s’ouvre',
    chat: { room: 'Tout le monde', write: 'Écrire à tout le monde', said: [['Lily', 'Nénuphar prêt.'], ['Moss', 'On coupe en 4\u00a0?'], ['Mint', 'Avec des mouches.'], ['Lily', 'Sans.']] },
    race: 'Et sans JavaScript, elle s’ouvre plus vite.', sides: ['Sa logique en Froglet, compilé', 'Sa logique en JavaScript'], to: 'à', ms: 'ms', memory: n => `${n}\u00a0Mo en mémoire`,
    note: 'Deux versions d’une autre petite interface, affichées toutes les deux par LilyFrame. Mac Apple silicon, macOS 27, 23\u00a0décembre\u00a02026, occupé par d’autres travaux\u00a0: 300 par 260, dessinées en mémoire par le processeur.', js: 'Vous voulez garder votre JavaScript\u00a0?', unbound: 'Voir le projet Unbound',
  },
}
