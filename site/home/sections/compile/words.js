// The words of the section: what LilyFrame does to a page before it ships. Figures: docs/embedding.md, 23 December 2026.
export const strings = {
  en: {
    title: 'Your page is compiled before it ships.',
    steps: [['You write.', '<code>app.fletx</code> and <code>app.moss</code>, or your HTML and CSS.'], ['LilyFrame compiles.', 'It reads the page, links each style to its elements, decodes the images and measures the fonts.'], ['You ship.', '<code>app.lfb</code>, a single file that FrogLight opens. The structure, the styles and the images are ready in it.']],
    open: 'Open app.lfb', close: 'Close app.lfb', source: 'app.fletx', made: 'app.lfb', scene: 'A sheet of code goes through a press and comes out as one sealed box',
    inside: [['Structure', 'Elements in order'], ['Styles', 'Rules linked'], ['Images', 'Ready to draw'], ['Fonts', 'Already measured']],
    proof: 'The same small screen, opened twice', ahead: 'In Froglet, compiled ahead', usual: 'In HTML, CSS and JavaScript', to: 'to', unit: 'ms',
    note: 'Health bar and inventory, 300 by 260, drawn in memory by the processor. Mac with Apple silicon, 23 December 2026. The layout is computed again when the window changes.',
  },
  fr: {
    title: 'Votre page est compilée avant de partir.',
    steps: [['Vous écrivez.', '<code>app.fletx</code> et <code>app.moss</code>, ou votre HTML et votre CSS.'], ['LilyFrame compile.', 'Il lit la page, relie chaque style à ses éléments, décode les images et mesure les polices.'], ['Vous livrez.', '<code>app.lfb</code>, un seul fichier, que FrogLight ouvre. La structure, les styles et les images y sont déjà prêts.']],
    open: 'Ouvrir app.lfb', close: 'Refermer app.lfb', source: 'app.fletx', made: 'app.lfb', scene: 'Une feuille de code passe dans une presse et devient une seule boîte scellée',
    inside: [['Structure', 'Éléments rangés'], ['Styles', 'Règles reliées'], ['Images', 'Prêtes à dessiner'], ['Polices', 'Déjà mesurées']],
    proof: 'Le même petit écran, ouvert deux fois', ahead: 'En Froglet, compilé d’avance', usual: 'En HTML, CSS et JavaScript', to: 'à', unit: 'ms',
    note: 'Barre de vie et inventaire, 300 par 260, dessinés en mémoire par le processeur. Mac Apple silicon, 23 décembre 2026. La mise en page se recalcule quand la fenêtre change.',
  },
}
