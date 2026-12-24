// Every word of the section, once in each language.
export const strings = {
  en: {
    soon: 'Coming soon',
    film: {
      title: 'Films made with\u00a0code',
      lead: 'Write a clip in HTML and CSS, or with Remotion. LilyFrame draws every picture at its exact moment. Soon it will turn them into a video.',
      at: n => `Picture ${n} of 150`, here: 'Here your browser draws it.', play: 'Play', stop: 'Pause', ruler: 'The film, picture by picture',
      lines: 'The lines that make it', change: 'Change a word, the hour or the cloth.', cloth: 'The cloth', cloths: ['Blue', 'Green', 'Plum', 'Pink', 'Night'],
      edit: { day: 'The day', hour: 'The hour', cloth: 'The colour of the cloth', name: 'A name' }, place: name => `at ${name}’s`,
    },
    agent: {
      title: 'A browser an agent can drive',
      lead: 'FrogLight, LilyFrame’s test tool, already plays these lines on this page. Soon an agent will use them to drive Unbound Browser. Take over whenever you like: it goes on from there.',
      ask: ['Find a game for ', ', and book it for ', '.'], numbers: { 2: 'two', 3: 'three', 4: 'four', 5: 'five', 6: 'six', 7: 'seven', 8: 'eight' }, days: ['Friday', 'Saturday', 'Sunday'], number: 'How many players', day: 'Which day',
      small: 'Here a small program plays the agent.', start: 'Start', stop: 'Stop', resume: 'Resume', again: 'Again', next: 'Next step',
      yours: 'The page is yours.', done: 'Done.', none: (n, day) => `No game for ${n} is free on ${day}.`, lost: name => `“${name}” is no longer on the page. It looks again.`, stuck: 'It does not find its way here.',
      says: { read: 'It reads the page.', fill: v => `It types “${v}”.`, open: name => `It opens “${name}”.`, tick: name => `It ticks “${name}”.`, press: name => `It presses “${name}”.`, leave: why => why ? `“${why}”: it goes back.` : 'It goes back.', check: 'It checks what the page says.' },
      tree: 'The page as it reads it', change: 'Change a name: it looks for it again.', steps: 'What it does', rename: name => `Rename “${name}”`, more: n => `and ${n} more`, label: 'AI', window: 'Unbound Browser, on the game shelf',
      back: 'Back', forward: 'Forward', reload: 'Reload', address: 'shelf.example', tab: 'The game shelf',
      // what the small program looks for in a page
      page: { search: /search/i, players: /players/i, book: /^book/i, back: /back/i, fits: /(\d+)(?: to (\d+))? players/, query: n => `${n} players`, days: ['Friday 25', 'Saturday 26', 'Sunday 27'], booked: day => `Booked for ${day}`, table: 'at the table' },
    },
  },
  fr: {
    soon: 'Bientôt',
    film: {
      title: 'Des films écrits en\u00a0code',
      lead: 'Un clip s’écrit en HTML et CSS, ou avec Remotion. LilyFrame dessine chaque image à son instant exact. Bientôt, il en fera une vidéo.',
      at: n => `Image ${n} sur 150`, here: 'Ici, c’est votre navigateur qui la dessine.', play: 'Lire', stop: 'Arrêter', ruler: 'Le film, image par image',
      lines: 'Les lignes qui le font', change: 'Changez un mot, l’heure ou la nappe.', cloth: 'La nappe', cloths: ['Bleue', 'Verte', 'Prune', 'Rose', 'Nuit'],
      edit: { day: 'Le jour', hour: 'L’heure', cloth: 'La couleur de la nappe', name: 'Un prénom' }, place: name => `chez ${name}`,
    },
    agent: {
      title: 'Un navigateur qu’un agent peut piloter',
      lead: 'FrogLight, l’outil de test de LilyFrame, joue déjà ces lignes sur cette page. Bientôt, un agent s’en servira pour piloter Unbound Browser. Prenez la main quand vous voulez\u00a0: il repart de là.',
      ask: ['Trouve un jeu pour ', ', et réserve-le pour ', '.'], numbers: { 2: 'deux', 3: 'trois', 4: 'quatre', 5: 'cinq', 6: 'six', 7: 'sept', 8: 'huit' }, days: ['vendredi', 'samedi', 'dimanche'], number: 'Combien de joueurs', day: 'Quel jour',
      small: 'Ici, un petit programme joue l’agent.', start: 'Commencer', stop: 'Arrêter', resume: 'Reprendre', again: 'Recommencer', next: 'Étape suivante',
      yours: 'La page est à vous.', done: 'C’est fait.', none: (n, day) => `Aucun jeu pour ${n} n’est libre ${day}.`, lost: name => `«\u00a0${name}\u00a0» n’est plus dans la page. Il cherche à nouveau.`, stuck: 'Il ne trouve pas son chemin ici.',
      says: { read: 'Il lit la page.', fill: v => `Il écrit «\u00a0${v}\u00a0».`, open: name => `Il ouvre «\u00a0${name}\u00a0».`, tick: name => `Il coche «\u00a0${name}\u00a0».`, press: name => `Il appuie sur «\u00a0${name}\u00a0».`, leave: why => why ? `«\u00a0${why}\u00a0»\u00a0: il revient.` : 'Il revient.', check: 'Il vérifie ce que dit la page.' },
      tree: 'La page, comme il la lit', change: 'Changez un nom\u00a0: il le cherche à nouveau.', steps: 'Ce qu’il fait', rename: name => `Renommer «\u00a0${name}\u00a0»`, more: n => n === 1 ? 'et un autre' : `et ${n} autres`, label: 'IA', window: 'Unbound Browser, sur l’étagère à jeux',
      back: 'Précédent', forward: 'Suivant', reload: 'Recharger', address: 'etagere.example', tab: 'L’étagère à jeux',
      page: { search: /chercher/i, players: /joueurs/i, book: /^réserver/i, back: /revenir/i, fits: /(\d+)(?: à (\d+))? joueurs/, query: n => `${n} joueurs`, days: ['Vendredi 25', 'Samedi 26', 'Dimanche 27'], booked: day => `Réservé pour ${day}`, table: 'à table' },
    },
  },
}
