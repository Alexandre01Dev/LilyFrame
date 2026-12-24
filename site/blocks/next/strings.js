// Every word of the museum, in English and in French. (`\u00a0` keeps two words on the same line.)
export const strings = {
  en: {
    museum: 'Square Museum', what: 'A museum of squares. The page is its plan, and one can walk in it.',
    about: ['A museum of squares, open at night. Each block is a room. The lit square is its door.', 'Tuesday to Sunday, 8\u00a0pm to 2\u00a0am. There is no ticket, you walk\u00a0in.'],
    other: 'Français', number: { chessboards: 'Chessboards', tiles: 'Tiles', windows: 'Windows', fields: 'Fields', show: '176 by 176' }, until: 'Exhibition, until 28\u00a0February', walk: 'Walk in', out: 'Museum',
    rooms: {
      chessboards: ['A chessboard has 64 squares. Count the larger ones made by the same lines and there are 204.', 'A bishop never leaves its colour. Here the pale squares are high and the dark ones are water: once you are up, you walk as it does, from corner to corner.'],
      tiles: ['Twenty-one squares, no two of the same size, make one square. The numbers are their sides.', 'A.\u00a0J.\u00a0W. Duijvestijn found it with a computer in 1978. With fewer squares it cannot be done.'],
      windows: ['From 1696 to 1851, a house in England was taxed by the number of its windows.', 'Many were closed with bricks, and some still are. Here the open ones hold water and the closed ones stand. There is light in one of them.'],
      fields: ['Roman surveyors cut the land into squares, about 710 metres on a side, and each square into strips.', 'Near Padua and near Cesena the roads still follow them.'],
      show: ['In 1957, in Washington, a computer was given a photograph for the first time: the face of a child, in 176 squares by 176, each one black or white.', 'The picture here has 16 by 16. Among its squares you see walls. From the front you see the moon.'],
    },
    hud: { page: 'Back to the page', flat: 'Lay it flat', turn: 'Drag to turn the page. A block opens its room.', back: 'Drag to turn the page. The black block leads back to the museum.', walk: 'walk', run: 'run', jump: 'jump', keys: ['Shift', 'Space', 'Esc'], lent: 'Look around with the mouse.', look: 'Click to look around with the mouse.', drag: 'Hold the mouse button to look around.', thumbs: 'The left thumb walks and the right one looks around. A tap jumps.' },
  },
  fr: {
    museum: 'Musée du carré', what: 'Un musée des carrés. La page en est le plan, et l’on peut y marcher.',
    about: ['Un musée des carrés, ouvert la nuit. Chaque bloc est une salle. Sa porte est allumée.', 'Du mardi au dimanche, de 20\u00a0h à 2\u00a0h. Il n’y a pas de billet, on entre à\u00a0pied.'],
    other: 'English', number: { chessboards: 'Échiquiers', tiles: 'Carreaux', windows: 'Fenêtres', fields: 'Champs', show: '176 sur 176' }, until: 'Exposition, jusqu’au 28\u00a0février', walk: 'Entrer', out: 'Musée',
    rooms: {
      chessboards: ['Un échiquier a 64 cases. Comptez aussi les carrés plus grands que forment les mêmes lignes, et il y en a 204.', 'Un fou ne quitte jamais sa couleur. Ici les cases claires sont hautes et les sombres sont de l’eau\u00a0: une fois monté, vous marchez comme lui, d’angle en angle.'],
      tiles: ['Vingt et un carrés, tous de taille différente, forment un carré. Les nombres sont leurs côtés.', 'A.\u00a0J.\u00a0W. Duijvestijn l’a trouvé par ordinateur en 1978. Avec moins de carrés, c’est impossible.'],
      windows: ['De 1696 à 1851, une maison anglaise payait l’impôt d’après le nombre de ses fenêtres.', 'Beaucoup ont été murées, et certaines le sont encore. Ici les fenêtres ouvertes tiennent de l’eau et les murées sont debout. Il y a de la lumière dans l’une d’elles.'],
      fields: ['Les arpenteurs romains découpaient la terre en carrés d’environ 710 mètres de côté, et chaque carré en bandes.', 'Près de Padoue et près de Cesena, les routes les suivent encore.'],
      show: ['En 1957, à Washington, on a donné pour la première fois une photographie à un ordinateur\u00a0: le visage d’un enfant, en 176 carrés sur 176, chacun noir ou blanc.', 'L’image de cette salle en a 16 sur 16. Entre ses carrés, on voit des murs. De face, on voit la lune.'],
    },
    hud: { page: 'Retour à la page', flat: 'Remettre à plat', turn: 'Tirez la page pour la tourner. Un bloc ouvre sa salle.', back: 'Tirez la page pour la tourner. Le bloc noir ramène au musée.', walk: 'marcher', run: 'courir', jump: 'sauter', keys: ['Maj', 'Espace', 'Échap'], lent: 'Regardez autour de vous avec la souris.', look: 'Cliquez pour regarder avec la souris.', drag: 'Gardez le bouton de la souris enfoncé pour regarder.', thumbs: 'Le pouce gauche fait marcher et le droit fait regarder. Un appui bref fait sauter.' },
  },
};
