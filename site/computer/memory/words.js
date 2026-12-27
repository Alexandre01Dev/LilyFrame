// Every word of the scene, once in each language.
export const strings = {
  en: {
    title: 'Where does the memory go?',
    lead: 'Scalpel looks inside an application while it runs, on a Mac. It shows what takes memory, and which part of the application it comes from.',
    invented: 'The application and its figures are invented for the demonstration.',
    parts: ['main', 'window', 'search', 'album'], unit: 'MB', app: 'Team Chat',
    open: 'Open the album', close: 'Close the album', mend: 'Repair the leak', again: 'Start again',
    all: n => `${n} MB in all`,
    said: { start: 'The height is the memory each part takes.', open: 'The album is open: 74 MB more.', left: (now, before) => `The album is closed, and main still holds ${now - before} MB of it.`, leak: 'Three times, 8 MB each time: that is a leak. main keeps the pictures of an album that is closed.', mended: 'One line in main, and closing the album gives everything back.', clean: 'The album is closed. Nothing is left behind.' },
    code: 'album.on(\'closed\', () => photos.clear())',
    chat: [['Lily', 'Who takes the last share?'], ['Mint', 'Too late. Sorry.'], ['Moss', 'The photos are in the album!']], album: 'The album', place: 'The delivery',
    picture: 'On a large lily pad, at night, the lit window of a team’s chat. In front of it, four blocks of coloured glass: main, window, search and album. Their height is the memory each one takes. When the album opens, a pink block goes up; when it closes, a pink slab stays on main.',
    more: 'Open Scalpel’s own window', tool: 'This is Scalpel’s window, running in this page. The application it measures is the same chat.',
  },
  fr: {
    title: 'Où passe la mémoire\u00a0?',
    lead: 'Scalpel regarde dans une application pendant qu’elle tourne, sur un Mac. Il montre ce qui pèse, et de quelle partie de l’application cela vient.',
    invented: 'L’application et ses chiffres sont inventés pour la démonstration.',
    parts: ['main', 'fenêtre', 'recherche', 'album'], unit: 'Mo', app: 'Team Chat',
    open: 'Ouvrir l’album', close: 'Fermer l’album', mend: 'Réparer la fuite', again: 'Recommencer',
    all: n => `${n}\u00a0Mo en tout`,
    said: { start: 'La hauteur, c’est la mémoire que prend chaque partie.', open: 'L’album est ouvert\u00a0: 74\u00a0Mo de plus.', left: (now, before) => `L’album est fermé, et main en garde encore ${now - before}\u00a0Mo.`, leak: 'Trois fois, 8\u00a0Mo à chaque fois\u00a0: c’est une fuite. main garde les images d’un album fermé.', mended: 'Une ligne dans main, et fermer l’album rend tout.', clean: 'L’album est fermé. Il ne reste rien.' },
    code: 'album.on(\'closed\', () => photos.clear())',
    chat: [['Lily', 'Qui prend la dernière part\u00a0?'], ['Mint', 'Trop tard. Désolé.'], ['Moss', 'Les photos sont dans l’album\u00a0!']], album: 'L’album', place: 'La livraison',
    picture: 'Sur un grand nénuphar, la nuit, la fenêtre allumée d’une messagerie d’équipe. Devant elle, quatre blocs de verre coloré\u00a0: main, fenêtre, recherche et album. Leur hauteur est la mémoire que prend chacun. Quand l’album s’ouvre, un bloc rose monte\u00a0; quand il se ferme, une tranche rose reste sur main.',
    more: 'Ouvrir la vraie fenêtre de Scalpel', tool: 'C’est la fenêtre de Scalpel, en marche dans cette page. L’application qu’il mesure est la même messagerie.',
  },
}
