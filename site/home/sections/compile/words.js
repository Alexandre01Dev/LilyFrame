// The words of the section. Every figure: docs/embedding.md, "What a small interface costs", 23 December 2026 (bindings/measures/run.sh).
export const FIGURES = [{ open: [46, 52], memory: 12 }, { open: [208, 231], memory: 32 }]
export const strings = {
  en: {
    title: ['Compiled before.', 'Open sooner.'],
    lead: 'An interface written in Froglet is compiled before you ship it, like a program. On the user’s machine there is no JavaScript to start.',
    sides: ['In Froglet, compiled', 'With JavaScript'], to: 'to', ms: 'ms', memory: n => `${n} MB in memory`,
    again: 'Watch again, slowed down', slow: 'Slowed down 15 times', hud: { health: 'Health', items: [['Healing potion', 3, 'rare'], ['Water lily', 1, 'epic']] },
    note: 'The same health bar and the same bag, both shown by LilyFrame. Measured on 23 December 2026 on an Apple silicon Mac with macOS 27, busy with other work: 300 by 260, drawn in memory by the processor.',
    js: 'You already have JavaScript?', unbound: 'See the Unbound project', file: 'For a whole app, <code>app.fletx</code> and <code>app.moss</code> become one file, <code>app.lfb</code>. FrogLight, LilyFrame’s program, opens it.',
    aloud: 'In Froglet, compiled: opens in 46 to 52 milliseconds, 12 megabytes in memory. With JavaScript: 208 to 231 milliseconds, 32 megabytes.',
  },
  fr: {
    title: ['Compilé avant.', 'Ouvert plus vite.'],
    lead: 'Une interface écrite en Froglet est compilée avant la livraison, comme un programme. Sur la machine de l’utilisateur, il n’y a pas de JavaScript à démarrer.',
    sides: ['En Froglet, compilé', 'Avec JavaScript'], to: 'à', ms: 'ms', memory: n => `${n}\u00a0Mo en mémoire`,
    again: 'Revoir au ralenti', slow: 'Ralenti 15 fois', hud: { health: 'Vie', items: [['Potion de soin', 3, 'rare'], ['Nénuphar', 1, 'epic']] },
    note: 'La même barre de vie et le même sac, affichés tous les deux par LilyFrame. Mesuré le 23\u00a0décembre\u00a02026 sur un Mac Apple silicon sous macOS 27, occupé par d’autres travaux\u00a0: 300 par 260, dessinés en mémoire par le processeur.',
    js: 'Vous avez déjà du JavaScript\u00a0?', unbound: 'Voir le projet Unbound', file: 'Pour une app entière, <code>app.fletx</code> et <code>app.moss</code> deviennent un seul fichier, <code>app.lfb</code>. FrogLight, le programme de LilyFrame, l’ouvre.',
    aloud: 'En Froglet, compilé\u00a0: ouvert en 46 à 52 millisecondes, 12 mégaoctets en mémoire. Avec JavaScript\u00a0: 208 à 231 millisecondes, 32 mégaoctets.',
  },
}
