// The words of the section: what LilyFrame does to a page before it ships. What a .lfb holds: docs/froglight.md, "One file".
export const strings = {
  en: {
    title: 'Your page is compiled before you ship it.',
    steps: [['You write.', 'A page in HTML and CSS, or in Froglet: the file is then <code>app.fletx</code>.'], ['LilyFrame compiles.', 'It reads the page, links each style to its elements, prepares the images and measures the letters.'], ['You ship.', 'One file, <code>app.lfb</code>. FrogLight, the program that opens LilyFrame’s pages, finds that work already done in it.']],
    note: 'When the page changes, or the window does, the layout is worked out again on the spot.',
    acts: ['Compile', 'Open app.lfb', 'Start again'], said: ['', 'app.lfb is ready.', 'The page, in four sheets: structure, styles, images, fonts.'],
    source: 'app.fletx', made: 'app.lfb', layers: ['Structure', 'Styles', 'Images', 'Fonts'], page: ['Living room', '21.5°', 'Warmer'],
    scene: 'A sheet of code, a press, and the place of the file it will make',
  },
  fr: {
    title: 'Votre page est compilée avant la livraison.',
    steps: [['Vous écrivez.', 'Une page en HTML et CSS, ou en Froglet\u00a0: le fichier s’appelle alors <code>app.fletx</code>.'], ['LilyFrame compile.', 'Il lit la page, relie chaque style à ses éléments, prépare les images et mesure les lettres.'], ['Vous livrez.', 'Un seul fichier, <code>app.lfb</code>. FrogLight, le programme qui ouvre les pages de LilyFrame, y trouve ce travail déjà fait.']],
    note: 'Quand la page change, ou la fenêtre, la mise en page se refait sur place.',
    acts: ['Compiler', 'Ouvrir app.lfb', 'Recommencer'], said: ['', 'app.lfb est prêt.', 'La page, en quatre feuilles\u00a0: structure, styles, images, polices.'],
    source: 'app.fletx', made: 'app.lfb', layers: ['Structure', 'Styles', 'Images', 'Polices'], page: ['Salon', '21,5°', 'Plus chaud'],
    scene: 'Une feuille de code, une presse, et la place du fichier qu’elle fera',
  },
}
