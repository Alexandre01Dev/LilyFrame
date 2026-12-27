// Halyard: a meeting around a nautical chart, one of the three windows of the first page. How it is made: call.NOTES.md.
const { sin, cos, PI, abs, min, max, hypot, atan2, round, floor, ceil, exp, sqrt } = Math
const clamp = (v, a, b) => max(a, min(b, v)), mix = (a, b, t) => a + (b - a) * t, ease = t => t * t * t * (t * (t * 6 - 15) + 10)

// ---- Words. A line of the conversation is [who, text]; {n} the length of the route, {h} its time, {d} a depth.
export const strings = {
  en: {
    dot: '.', mile: 'nm', miles: 'nm', flow: '1.6 kn', title: 'Route for Saturday', club: 'Wooden Boat Club', you: 'You', bar: 'Call', speed: 'at 3 knots',
    mic: ['Turn on the microphone', 'Turn off the microphone'], cam: ['Turn on the camera', 'Turn off the camera'], share: ['Share the chart', 'Stop sharing the chart'], shared: ['Share', 'Sharing'],
    draw: ['Draw on the chart', 'Put the pen away'], drawn: 'Draw', hand: ['Raise your hand', 'Lower your hand'], leave: 'Leave the call', left: 'Leave',
    pen: 'Pen', flag: 'Mark', undo: 'Undo', redo: 'Redo', nearer: 'Zoom in', farther: 'Zoom out', whole: 'See the whole chart', log: ['Everything said', 'Close'],
    zoom: 'Zoom', chart: 'Chart of Reed Island. The arrow keys move the cross, plus and minus zoom, Enter uses the pen or drops a mark. Tab goes to the route, Page Up and Page Down from one of its points to the next.', point: 'Point {i}, {n} from the slip', name: 'Name this mark', land: 'Land, {d} m', dries: 'Dries {d} m', deep: '{d} m', ashore: 'land',
    gone: 'You left the call.', still: 'Nour, Basile and Inès are still talking.', back: 'Come back', kept: 'The chart is kept as you left it.', recap: ['Route', 'Points', 'Your drawings', 'Your marks'],
    bed: { S: 'S', M: 'M', R: 'R', G: 'G' }, places: { island: 'Reed Island', quay: 'Old Quay', sound: 'The Sound', bay: 'Otter Bay', bank: 'Curlew Bank', stones: 'Black Stones', light: 'Lantern Point', islet: 'Gull Islet', head: 'South Head', shed: 'Boathouse', slip: 'Slip', chapel: 'Chapel', marsh: 'Marsh', well: 'Well', farm: 'Reed Farm' },
    things: { house: 'Lantern Point light: two flashes every 10 s, 22 m high, seen from 12 miles', red: 'Red buoy: one flash every 4 s. On your right as you leave', green: 'Green buoy: one flash every 4 s. On your left as you leave', red2: 'Red buoy: quick flashes. On your right as you leave', north: 'North mark: pass to the north of it', east: 'East mark: pass to the east of it', rock: 'Rock, always under water', awash: 'Rock, out of the water at low tide', wreck: 'Wreck, with 6.4 m of water over it', anchor: 'Good place to anchor', stream: 'The rising tide runs this way, up to 1.6 knots' },
    before: [['21:06', 'nour', 'Can everybody see the chart?'], ['21:09', 'ines', 'Yes. Which one is our harbour?'], ['21:14', 'nour', 'Old Quay, bottom left. The slip is next to the houses.'], ['21:31', 'basile', 'Heron draws ninety centimetres with the board down, twenty with it up.'], ['21:47', 'nour', 'So we stay where the chart gives at least a metre and a half, all the way round.'], ['22:08', 'ines', 'When is high water?'], ['22:12', 'nour', 'Just before one. We launch at ten, with the tide still coming in.'], ['22:40', 'basile', 'And the wind?'], ['22:44', 'nour', 'South-west, nine or ten knots. After lunch it goes round to the south and gets stronger.'], ['23:05', 'basile', 'Then we are home by half past one. I’ll draw it.'], ['23:48', 'basile', 'Out of the harbour, between the two buoys.']],
    script: ['Then north, up the Sound.', 'Careful, that goes over the Black Stones. They dry at low water.', 'Right. Round the buoy, then.', 'Along the north shore, and past the point.', 'Do we stop for lunch?', 'In Otter Bay. No wind in there, and plenty of water.', 'Otter Bay it is.', 'Then round South Head, and home along the south side.', 'That makes {n} miles, {h} at three knots.', 'You can move the points too, if you see something better.', 'I’ll bring soup.'],
    chat: [['ines', 'Does she still leak?'], ['basile', 'Two drops in an hour under the hose, and that plank is sealed now.'], ['ines', 'So I bring soup and leave the bucket.'], ['basile', 'Bring the bucket.'], ['nour', 'Théo follows us in the launch, just in case.'], ['basile', 'If it blows more than fifteen knots, we stay in the Sound.'], ['nour', 'The slip is ours from nine. The key is on its hook.'], ['ines', 'The name still has to be painted. Friday, once the second coat is dry.'], ['basile', 'In white, please. It has to show on the green.'], ['nour', 'And you take the tiller first, don’t forget.'], ['basile', 'I’ll hold the chart, then.'], ['ines', 'What do we tell the harbour office?'], ['nour', 'Four in Heron, two in the launch, back before two. I called them this morning.'], ['basile', 'And if there is fog?'], ['nour', 'Then we have soup on the slip.'], ['nour', 'I’ll keep the chart open, for Mint and Théo.']],
    react: { mic: ['nour', 'Good evening, we can hear you.'], cam: ['ines', 'Is that the pond? It looks cold.'], hand: ['nour', 'Yes, go ahead.'], muted: ['nour', 'You have your hand up, but your microphone is off.'], pen: [['basile', 'Is that a seal?'], ['ines', 'I like it. Leave it on.']], flag: ['basile', 'What is there? The chart gives {d} metres.'], shore: ['nour', 'That one is on land.'], fine: ['basile', 'Fine by me. {n} miles now.'], shoal: ['nour', 'Only {d} m there at low water. We would touch.'], dry: ['nour', 'It dries there at low water.'], ground: ['nour', 'That goes over the land.'], lost: ['nour', 'The chart is gone. Is it just me?'], found: ['nour', 'Ah, there it is.'], again: ['ines', 'There you are again.'] },
  },
  fr: {
    dot: ',', mile: 'M', miles: 'milles', flow: '1,6 nd', title: 'La route de samedi', club: 'Club du bateau en bois', you: 'Vous', bar: 'Appel', speed: 'à 3 nœuds',
    mic: ['Ouvrir le micro', 'Couper le micro'], cam: ['Allumer la caméra', 'Éteindre la caméra'], share: ['Partager la carte', 'Ne plus partager la carte'], shared: ['Partager', 'Partagé'],
    draw: ['Dessiner sur la carte', 'Ranger le crayon'], drawn: 'Dessiner', hand: ['Lever la main', 'Baisser la main'], leave: 'Quitter l’appel', left: 'Quitter',
    pen: 'Crayon', flag: 'Repère', undo: 'Annuler', redo: 'Rétablir', nearer: 'Agrandir', farther: 'Réduire', whole: 'Voir toute la carte', log: ['Tout ce qui s’est dit', 'Fermer'],
    zoom: 'Échelle', chart: 'Carte de l’île aux Roseaux. Les flèches déplacent la croix, plus et moins changent l’échelle, Entrée se sert du crayon ou pose un repère. Tab mène à la route, Page précédente et Page suivante vont d’un de ses points à l’autre.', point: 'Point {i}, à {n} de la cale', name: 'Nommez ce repère', land: 'Terre, {d} m', dries: 'Découvre de {d} m', deep: '{d} m', ashore: 'terre',
    gone: 'Vous avez quitté l’appel.', still: 'Nour, Basile et Inès parlent encore.', back: 'Revenir', kept: 'La carte reste comme vous l’avez laissée.', recap: ['Route', 'Points', 'Vos dessins', 'Vos repères'],
    bed: { S: 'S', M: 'V', R: 'R', G: 'G' }, places: { island: 'Île aux Roseaux', quay: 'Vieux-Quai', sound: 'Le Chenal', bay: 'Baie des Loutres', bank: 'Banc des Courlis', stones: 'Pierres Noires', light: 'Pointe du Fanal', islet: 'Îlot aux Mouettes', head: 'Tête du Sud', shed: 'Hangar', slip: 'Cale', chapel: 'Chapelle', marsh: 'Marais', well: 'Puits', farm: 'La Roselière' },
    things: { house: 'Feu de la pointe du Fanal : deux éclats toutes les 10 s, 22 m de haut, visible à 12 milles', red: 'Bouée rouge : un éclat toutes les 4 s. À droite en sortant', green: 'Bouée verte : un éclat toutes les 4 s. À gauche en sortant', red2: 'Bouée rouge : feu scintillant. À droite en sortant', north: 'Marque nord : passez au nord', east: 'Marque est : passez à l’est', rock: 'Roche, toujours sous l’eau', awash: 'Roche, hors de l’eau à marée basse', wreck: 'Épave, avec 6,4 m d’eau au-dessus', anchor: 'Bon endroit pour jeter l’ancre', stream: 'La marée montante va dans ce sens, jusqu’à 1,6 nœud' },
    before: [['21:06', 'nour', 'Tout le monde voit la carte ?'], ['21:09', 'ines', 'Oui. Notre port, c’est lequel ?'], ['21:14', 'nour', 'Vieux-Quai, en bas à gauche. La cale est à côté des maisons.'], ['21:31', 'basile', 'Heron cale quatre-vingt-dix centimètres dérive basse, vingt dérive haute.'], ['21:47', 'nour', 'Donc on reste là où la carte donne au moins un mètre cinquante, sur tout le tour.'], ['22:08', 'ines', 'La mer est haute à quelle heure ?'], ['22:12', 'nour', 'Un peu avant une heure. On met à l’eau à dix heures, ça monte encore.'], ['22:40', 'basile', 'Et le vent ?'], ['22:44', 'nour', 'Sud-ouest, neuf ou dix nœuds. Après le déjeuner il passe au sud et il forcit.'], ['23:05', 'basile', 'Alors on est rentrés à une heure et demie. Je trace.'], ['23:48', 'basile', 'On sort du port, entre les deux bouées.']],
    script: ['Puis vers le nord, par le Chenal.', 'Attention, ça passe sur les Pierres Noires. Elles découvrent à marée basse.', 'D’accord. On contourne la bouée, alors.', 'On longe la côte nord, et on passe la pointe.', 'On s’arrête pour déjeuner ?', 'Dans la baie des Loutres. Pas de vent là-dedans, et assez d’eau.', 'Va pour la baie des Loutres.', 'Ensuite la Tête du Sud, et retour par le sud de l’île.', 'Ça fait {n} milles, {h} à trois nœuds.', 'Vous pouvez déplacer les points, si vous voyez mieux.', 'J’apporte la soupe.'],
    chat: [['ines', 'Elle fuit encore ?'], ['basile', 'Deux gouttes en une heure sous le tuyau, et la planche est reprise depuis.'], ['ines', 'Donc j’apporte la soupe et je laisse le seau.'], ['basile', 'Prends le seau.'], ['nour', 'Théo nous suit avec le canot, au cas où.'], ['basile', 'S’il y a plus de quinze nœuds, on reste dans le Chenal.'], ['nour', 'La cale est à nous dès neuf heures. La clé est sur son crochet.'], ['ines', 'Il reste le nom à peindre. Vendredi, quand la deuxième couche sera sèche.'], ['basile', 'En blanc, s’il te plaît. Il faut que ça se voie sur le vert.'], ['nour', 'Et c’est vous qui barrez en premier, n’oubliez pas.'], ['basile', 'Moi, je tiens la carte.'], ['ines', 'On dit quoi à la capitainerie ?'], ['nour', 'Quatre sur Heron, deux dans le canot, retour avant deux heures. Je les ai appelés ce matin.'], ['basile', 'Et s’il y a du brouillard ?'], ['nour', 'Alors on boit la soupe sur la cale.'], ['nour', 'Je laisse la carte ouverte, pour Mint et Théo.']],
    react: { mic: ['nour', 'Bonsoir, on vous entend.'], cam: ['ines', 'C’est l’étang ? Il a l’air froid.'], hand: ['nour', 'Oui, allez-y.'], muted: ['nour', 'Vous levez la main, mais votre micro est coupé.'], pen: [['basile', 'C’est un phoque ?'], ['ines', 'J’aime bien. Laissez-le.']], flag: ['basile', 'Qu’est-ce qu’il y a là ? La carte donne {d} mètres.'], shore: ['nour', 'Celui-là est à terre.'], fine: ['basile', 'Ça me va. {n} milles maintenant.'], shoal: ['nour', 'Il n’y a que {d} m là à marée basse. On toucherait.'], dry: ['nour', 'Ça découvre là, à marée basse.'], ground: ['nour', 'Ça passe sur la terre.'], lost: ['nour', 'La carte a disparu. C’est chez moi ?'], found: ['nour', 'Ah, la voilà.'], again: ['ines', 'Vous revoilà.'] },
  },
}

// ---- The sheet, W0 by H0. One unit is one pixel at 1:30 000. F is the width of the graduated frame of the view; NORTH and WEST place its top left corner, in minutes: 50°49.2′N 1°02.3′W.
const F = 16, W0 = 624, H0 = 394, MILE = 1852 / 7.9375, LON = MILE * cos(50.8 * PI / 180), NORTH = 3049.2, WEST = 62.3, HIGH = 3, KEEL = 1.5

// ---- The sea floor, in metres above chart datum: a few shapes joined together, bent and roughened by noise.
const SLOPES = Array.from({ length: 16 }, (_, i) => [cos(i * PI / 8) * 1.5, sin(i * PI / 8) * 1.5])
const slope = (x, y) => { let n = Math.imul(x, 374761393) ^ Math.imul(y, 668265263); n = Math.imul(n ^ (n >>> 13), 1274126177); return SLOPES[(n ^ (n >>> 16)) >>> 28] }
const noise = (x, y) => { const i = floor(x), j = floor(y), u = x - i, v = y - j, w = ease(u), a = slope(i, j), b = slope(i + 1, j), c = slope(i, j + 1), d = slope(i + 1, j + 1); return mix(mix(a[0] * u + a[1] * v, b[0] * (u - 1) + b[1] * v, w), mix(c[0] * u + c[1] * (v - 1), d[0] * (u - 1) + d[1] * (v - 1), w), ease(v)) }
/** An oval: positive inside, about the distance to its edge. */
const oval = (cx, cy, rx, ry, a = 0) => { const c = cos(a), s = sin(a), m = min(rx, ry); return (x, y) => { const dx = x - cx, dy = y - cy, u = (dx * c + dy * s) / rx, v = (dy * c - dx * s) / ry; return (1 - sqrt(u * u + v * v)) * m } }
const join = (a, b, k) => { const h = clamp(.5 + (a - b) / (2 * k), 0, 1); return mix(b, a, h) + k * h * (1 - h) }, cut = (a, b, k) => -join(-a, -b, k)
const along = (x, y, P) => { let m = 1e9; for (let i = 1; i < P.length; i++) { const [ax, ay] = P[i - 1], [bx, by] = P[i], X = bx - ax, Y = by - ay, t = clamp(((x - ax) * X + (y - ay) * Y) / (X * X + Y * Y), 0, 1), dx = x - ax - X * t, dy = y - ay - Y * t; m = min(m, dx * dx + dy * dy) } return sqrt(m) }
const BODY = oval(370, 172, 84, 45, -.08), LANTERN = oval(312, 134, 33, 15, .8), ARM = oval(446, 138, 44, 20, -.24), HEAD = oval(452, 228, 46, 15, .2), BAY = oval(488, 184, 46, 23, .1), ISLET = oval(556, 90, 15, 9, .5), COAST = oval(20, 420, 196, 150, .1), TOWN = oval(70, 300, 70, 44, .3), HARBOUR = oval(128, 300, 26, 13, -.5), BANK = oval(252, 246, 62, 17, -.32)
const ROCKS = [[279, 86, 1.4], [291, 77, .5], [283, 97, -.4], [297, 91, 2.1], [574, 104, 1.2], [516, 238, .6], [524, 246, -.8]]
const FAIRWAY = [[112, 312], [134, 294], [164, 268], [186, 232], [196, 190], [216, 146], [226, 96]], SOUTH = [[134, 294], [180, 290], [262, 300], [360, 304], [470, 292]]
function height(x, y) {
  const X = x + 15 * noise(x / 47, y / 47) + 8 * noise(x / 19 + 9, y / 19) + 4 * noise(x / 8, y / 8 + 3) + 1.6 * noise(x / 3.7, y / 3.7), Y = y + 15 * noise(x / 47 + 50, y / 47) + 8 * noise(x / 19, y / 19 + 40) + 4 * noise(x / 8 + 8, y / 8) + 1.6 * noise(x / 3.7 + 5, y / 3.7)
  const island = max(cut(join(join(join(BODY(X, Y), LANTERN(X, Y), 13), ARM(X, Y), 13), HEAD(X, Y), 13), -BAY(X, Y), 6), ISLET(X, Y)), shore = cut(join(COAST(X, Y), TOWN(X, Y), 16), -HARBOUR(X, Y), 5)
  const d = join(island, shore, 8), steep = clamp(.66 + (190 - Y) / 125 + (X - 400) / 420, .24, 1.9)
  let h
  if (d > 0) h = steep * min(d, 9) + max(0, d - 4) * (.7 + .42 * noise(x / 52, y / 52) + .16 * noise(x / 21, y / 21)) * (island > shore ? 1.05 : .72) * clamp(hypot(x - 330, y - 208) / 60, .12, 1)
  else { const far = (11 + clamp((150 - y) * .14, -1.5, 19) + clamp((x - 330) * .026, -4, 8) + 6 * noise(x / 84, y / 84)) * clamp(.44 + hypot(x - 204, y - 236) / 250, .4, 1); h = -far * (1 - exp(d * steep / far)) + 1.5 * noise(x / 13, y / 13) * clamp(-d * .035, 0, 1) + 2.6 * noise(x / 31, y / 31) * clamp(-d * .05, 0, 1) }
  const r = 1 - BANK(X, Y) / 17; if (r < 2) h = join(h, 1.6 - 5.6 * r * r + .6 * noise(x / 9, y / 9), .9)
  const rough = noise(x / 16, y / 16); h = cut(h, (along(X, Y, FAIRWAY) / 9.5) ** 2 - 5.7 + rough, 1.2); h = cut(h, (along(X, Y, SOUTH) / 12) ** 2 - 3.6 + rough, 1)
  for (const [rx, ry, top] of ROCKS) if (abs(x - rx) < 30 && abs(y - ry) < 30) h = max(h, top - (hypot(x - rx, y - ry) * (1 + .35 * noise(x / 4, y / 4))) ** 1.25)
  return h
}

// ---- What the sheet carries besides its sea floor. Positions on the sheet, sizes in pixels.
const ROSE = [84, 90, 54], LEVELS = [-30, -20, -10, -5, -2, 0, HIGH, 10, 20, 30, 40]
const NAMES = [ // word, x, y, size, first zoom, sea, angle, space between letters, bend, 1 when x is the left edge
  ['island', 380, 181, 15.5, 1, 0, 0, 3.2], ['quay', 60, 349, 11.5, 1, 0, 0, .3], ['sound', 170, 188, 11.5, 1, 1, -1.02, 3.6, .004], ['bay', 512, 168, 10.5, 1, 1, 0, .4, 0, 1], ['bank', 256, 246, 9, 1, 1, -.3, .3], ['stones', 300, 71, 9.5, 1, 1, 0, .3, 0, 1], ['islet', 560, 74, 10, 1, 0, 0, .2], ['head', 452, 250, 10, 1, 0, 0, .2],
  ['light', 332, 118, 10, 2, 0], ['shed', 92, 326, 8, 2.4, 0], ['slip', 118, 332, 8, 2.4, 0], ['chapel', 48, 306, 8, 2.4, 0], ['marsh', 332, 206, 8.5, 2.4, 0], ['well', 392, 158, 8, 2.4, 0], ['farm', 428, 164, 8, 2.4, 0]]
const HOUSES = [[92, 330, 5, 3, .2], [99, 332, 4, 3, .1], [84, 326, 4, 3, .3], [90, 338, 6, 3, -.1], [101, 339, 3, 4, 0], [78, 335, 4, 3, .5], [112, 336, 4, 3, -.4], [70, 330, 4, 3, .1], [425, 150, 4, 3, .2], [431, 153, 3, 3, .1], [420, 155, 4, 3, 0], [428, 160, 3, 4, .3]]
const ROADS = [[[0, 304], [26, 312], [48, 311], [70, 324], [88, 334], [104, 335]], [[88, 334], [92, 352], [84, 372], [90, 394]], [[48, 311], [40, 292], [44, 274]], [[424, 156], [402, 160], [368, 161], [334, 152], [312, 138], [304, 124]], [[402, 160], [398, 176], [402, 192], [410, 205]]]
const MARKS = [ // what one can point at: kind, x, y, words beside it, rhythm of the light [period, starts of the flashes]
  ['house', 303, 122, 'Fl(2)10s22m12M', [10, 0, 1.6]], ['red', 212, 222, 'Fl.R.4s', [4, 0]], ['green', 168, 234, 'Fl.G.4s', [4, 0]], ['red2', 240, 164, 'Q.R', [1, 0]], ['north', 282, 56, 'Q', [1, 0]], ['east', 538, 254, 'Q(3)10s', [10, 0, 1, 2]],
  ['awash', 279, 86], ['rock', 283, 98], ['awash', 297, 91], ['awash', 291, 77], ['awash', 516, 238], ['rock', 525, 247], ['wreck', 566, 184, '6₄'], ['anchor', 474, 178], ['stream', 102, 212, 'flow']]
const PEAKS = [[392, 152], [438, 138], [310, 146], [562, 86], [150, 372]], CABLE = [[190, 356], [214, 352], [262, 338], [318, 312], [352, 262], [362, 224], [366, 208]]

/** Measures the sea floor once: the field, its contour lines, the soundings and the small things that depend on it. It stops at each `yield`, so that the work can be done in slices. */
function* survey() {
  const G = 2.6, P = 4, NX = ceil(W0 / G) + 2 * P + 1, NY = ceil(H0 / G) + 2 * P + 1, field = new Float32Array(NX * NY).fill(-999)
  for (let j = 1; j < NY - 1; j++) { for (let i = 1; i < NX - 1; i++) field[j * NX + i] = height((i - P) * G, (j - P) * G); if (j % 8 === 0) yield }
  const heightAt = (x, y) => { const u = clamp(x / G + P, 1, NX - 3), v = clamp(y / G + P, 1, NY - 3), i = floor(u), j = floor(v), a = j * NX + i; return mix(mix(field[a], field[a + 1], u - i), mix(field[a + NX], field[a + NX + 1], u - i), v - j) }
  /** The closed lines where the field crosses a level: marching squares, joined end to end, then smoothed once. */
  const contour = level => {
    const next = new Map(), at = new Map()
    const cross = (a, k) => { // the edge k of the cell a: one key for the two cells that share it
      const p = a + (k === 1 ? 1 : k === 2 ? NX : 0), q = p + (k & 1 ? NX : 1), key = p * 2 + (k & 1)
      if (!at.has(key)) { const t = (level - field[p]) / (field[q] - field[p]), x = p % NX, y = floor(p / NX); at.set(key, k & 1 ? [(x - P) * G, (y + t - P) * G] : [(x + t - P) * G, (y - P) * G]) } return key
    }
    for (let a = 0; a < NX * (NY - 1); a++) {
      const p = field[a] >= level, q = field[a + 1] >= level, r = field[a + NX + 1] >= level, s = field[a + NX] >= level; if (p === q && q === r && r === s || a % NX === NX - 1) continue
      const up = [p, q, r, s], step = p === r && q === s && field[a] + field[a + 1] + field[a + NX] + field[a + NX + 1] >= 4 * level ? 3 : 1 // the corners, clockwise; when two opposite ones are up, the middle decides
      for (let k = 0; k < 4; k++) if (!up[k] && up[(k + 1) % 4]) { let o = (k + step) % 4; while (!(up[o] && !up[(o + 1) % 4])) o = (o + step) % 4; next.set(cross(a, k), cross(a, o)) }
    }
    const loops = []
    for (const start of [...next.keys()]) { const l = []; for (let k = start; next.has(k);) { l.push(at.get(k)); const n = next.get(k); next.delete(k); k = n } if (l.length > 5) loops.push(l.map((p, i) => { const a = l[(i || l.length) - 1], b = l[(i + 1) % l.length]; return [(a[0] + 2 * p[0] + b[0]) / 4, (a[1] + 2 * p[1] + b[1]) / 4] })) }
    return loops
  }
  const lines = {}, paths = {}
  for (const l of LEVELS) { lines[l] = contour(l); const p = paths[l] = new Path2D(); for (const c of lines[l]) c.forEach((a, i) => { const b = c[(i + 1) % c.length], z = c[(i || c.length) - 1]; if (!i) p.moveTo((z[0] + a[0]) / 2, (z[1] + a[1]) / 2); p.quadraticCurveTo(a[0], a[1], (a[0] + b[0]) / 2, (a[1] + b[1]) / 2) }); yield }
  // figures on the depth lines, then soundings: evenly spread, closer where it is shallow; the finer ones wait for a closer view
  const dice = seed => () => { seed = Math.imul(seed ^ (seed >>> 15), 2246822519) + 1 | 0; return ((seed ^ (seed >>> 13)) >>> 0) / 4294967296 }
  const bins = new Map(), key = (x, y) => floor(x / 30) + 40 * floor(y / 30), put = s => { const k = key(s.x, s.y); bins.has(k) ? bins.get(k).push(s) : bins.set(k, [s]) }
  const alone = (x, y, g) => { const c = key(x, y); for (const d of [0, -1, 1, -40, 40, -41, -39, 39, 41]) { const near = bins.get(c + d); if (near) for (const s of near) if (hypot((s.x - x) * .86, s.y - y) < g) return false } return true }
  const spots = NAMES.map(([n, a, b, size, first, , r = 0, gap = 0, , left = 0]) => { const half = 8 + max(...Object.values(strings).map(t => t.places[n].length)) * (size * .24 + gap / 2); return { a: a + left * (half - 8), b, first, c: cos(r), s: sin(r), tall: size * .5 + 6, half } }) // the longer of the two languages
  const busy = (x, y, z) => hypot(x - ROSE[0], y - ROSE[1]) < (ROSE[2] + 7) / z || MARKS.some(([k, a, b, w]) => x - a > (k === 'stream' ? -24 : k === 'green' ? -46 : -10) / z && x - a < (w && k !== 'green' ? 14 + w.length * 4.4 : 10) / z && y - b > -(k === 'north' || k === 'east' ? 25 : w ? 16 : 11) / z && y - b < 14 / z)
    || spots.some(o => { const q = max(z, o.first), u = (x - o.a) * o.c + (y - o.b) * o.s, v = (y - o.b) * o.c - (x - o.a) * o.s; return abs(u) < o.half / q && abs(v + 3) < o.tall / q })
  const figures = [], soundings = [], sand = [], reeds = [], bed = 'SSMSRSMG'
  for (const [gap, zoom] of [[190, 1], [80, 2.4]]) for (const l of [-5, -10, -20, -30, -2]) for (const p of lines[l]) { let run = gap * .4; for (let i = 6; i < p.length - 6; i++) {
    run += hypot(p[i][0] - p[i - 1][0], p[i][1] - p[i - 1][1]); if (run < gap) continue; const [x, y] = p[i], a = p[i - 5], b = p[i + 5]
    if (hypot(b[0] - a[0], b[1] - a[1]) < 17 || x < 14 || y < 14 || x > W0 - 14 || y > H0 - 14 || busy(x, y, zoom) || !alone(x, y, 26 / zoom)) continue
    let turn = atan2(b[1] - a[1], b[0] - a[0]); if (turn > PI / 2) turn -= PI; if (turn < -PI / 2) turn += PI; const f = { x, y, turn, l: -l, zoom }; figures.push(f); put(f); run = 0 } }
  yield; const rnd = dice(77), toss = dice(5), finer = [[26, 1], [17, 1.6], [11.5, 2.5], [7.6, 4]], sow = close => { while (finer[0]?.[1] <= close) { const [gap, zoom] = finer.shift(); for (let n = 0; n < 90000 / gap; n++) {
    const x = 7 + rnd() * (W0 - 14), y = 7 + rnd() * (H0 - 14), h = heightAt(x, y); if (h > 1.9 || !alone(x, y, gap * clamp(.76 - h / 46, .74, 1.3)) || busy(x, y, zoom)) continue; const s = { x, y, h, zoom, bed: h < -1 && !(n % 4) && !busy(x, y + 11 / zoom, zoom) ? bed[floor(rnd() * 8)] : '' }; soundings.push(s); put(s) } } }
  sow(1); yield; for (let n = 0; n < 9000; n++) { const x = toss() * W0, y = toss() * H0, h = heightAt(x, y); if (h > .15 && h < HIGH - .4) sand.push([x, y]); if (h > HIGH + .6 && h < 9 && hypot(x - 330, (y - 206) * 1.6) < 40 && reeds.every(r => hypot(r[0] - x, (r[1] - y) * 1.4) > 11)) reeds.push([x, y]) }
  return { heightAt, paths, figures, soundings, sow, sand, reeds }
}
const work = survey(); let known; const goOn = () => { const r = work.next(); if (r.done) known = r.value }
/** The sea floor: whoever needs it before it is ready finishes the work at once. */
const sea = () => { while (!known) goOn(); return known }
/** Prepares it in slices of a few milliseconds: the page stays free while it opens. */
const prepare = () => new Promise(done => { const slice = () => { const t = performance.now(); while (!known && performance.now() - t < 6) goOn(); known ? done() : setTimeout(slice) }; slice() })

// ---- Drawing the sheet, as printed charts are: tints, lines, figures, then the marks and the frame.
const INK = { deep: '#FDFDF9', ten: '#E4F1F6', five: '#CBE5EF', two: '#ADD5E6', dry: '#C7D3A3', land: '#F2E1AE', line: '#6E9FB5', coast: '#463F30', text: '#36414A', magenta: '#B4307E', hill: '#CDB06E', paper: '#FCFBF5', black: '#23211C' }
const SHAPES = {
  flare: 'M0 0C3.4 1 8.6 4.4 12.4 8.6C14.8 11.4 12.2 14.2 9.4 11.8C5.2 8.2 1.6 3.6 0 0Z', star: 'M0-5L1.4-1.7L5-1.5L2.2.8L3.1 4.3L0 2.3L-3.1 4.3L-2.2.8L-5-1.5L-1.4-1.7Z', can: 'M-2.9-8.6H2.9V-1.4H-2.9Z', cone: 'M0-9.2L3.7-1.4H-3.7Z', post: 'M-1.1-9.5H1.1L2.5-1.2H-2.5Z',
  ups: 'M0-14.4L2.4-11H-2.4ZM0-18.4L2.4-15H-2.4Z', apart: 'M0-19L2.4-15.6H-2.4ZM0-10.8L2.4-14.2H-2.4Z', foot: 'M-4.2 0H-1.3M1.3 0H4.2M1.3 0A1.3 1.3 0 1 1-1.3 0A1.3 1.3 0 1 1 1.3 0', anchor: 'M1.7-5A1.7 1.7 0 1 1-1.7-5A1.7 1.7 0 1 1 1.7-5M0-3.3V6.4M-3.2-.9H3.2M-5.4 2.2C-4.8 5-2.6 6.4 0 6.4C2.6 6.4 4.8 5 5.4 2.2',
  rock: 'M-2.6 0H2.6M0-2.6V2.6', awash: 'M-2.6 0H2.6M-1.4-2.3L1.4 2.3M1.4-2.3L-1.4 2.3', wreck: 'M-6 0H6M-3.2-2V2M0-3V3M3.2-2V2', reeds: 'M-3.4 0H3.4M0-.8V-4M-1.7-.8L-2.8-3.2M1.7-.8L2.8-3.2', church: 'M0-3.6V3.6M-2.4-1.2H2.4', stream: 'M-17 0H16M11-3L17 0L11 3M-17 0L-20.5-3M-14 0L-17.5-3M-11 0L-14.5-3', slip: 'M-1.6 0V13M1.6 0V13M-1.6 3H1.6M-1.6 6H1.6M-1.6 9H1.6M-1.6 12H1.6',
}
const shapes = {}, measured = new Map(), wide = (x, s) => { const k = x.font + s; if (!measured.has(k)) measured.set(k, x.measureText(s).width); return measured.get(k) }
const STEPS = [.5, .25, .1, .05, .025], NICE = [.01, .02, .05, .1, .2, .5, 1], every = (d, from, to) => { const r = []; for (let i = ceil(from / d - 1e-6); i * d <= to + 1e-6; i++) r.push(i * d); return r }
/** A word along a line or a slight curve, letter by letter: canvas letter spacing is not everywhere. */
function word(x, s, cx, cy, turn, gap, bend) { let u = -([...s].reduce((w, c) => w + wide(x, c) + gap, -gap)) / 2; for (const c of s) { const w = wide(x, c), m = u + w / 2, q = bend * m * m / 2; x.save(); x.translate(cx + cos(turn) * m - sin(turn) * q, cy + sin(turn) * m + cos(turn) * q); x.rotate(turn + bend * m); x.fillText(c, -w / 2, 0); x.restore(); u += w + gap } }

/** Draws the sheet for a view { x, y, z, w, h, left }: the point shown at the top left, the zoom, the size of the view, and where the scale may start. k is the canvas's pixels per CSS pixel. */
function drawSheet(x, v, t, k) {
  const { w: CW, h: CH } = v, { paths, figures, soundings, sow, sand, reeds } = sea(), X = u => F + (u - v.x) * v.z, Y = u => F + (u - v.y) * v.z, g = v.z ** .22, close = v.z * 1.02; sow(close)
  const seen = (a, b, m = 30) => a > F - m && a < CW - F + m && b > F - m && b < CH - F + m, font = (size, style = '', face = 'Fira') => { x.font = `${style} ${size.toFixed(2)}px ${face}` }
  const shape = (n, a, b, s, fill, stroke, width = .8, turn = 0) => { const p = shapes[n] ??= new Path2D(SHAPES[n]); x.save(); x.translate(a, b); x.scale(s, s); x.rotate(turn); if (fill) { x.fillStyle = fill; x.fill(p) } if (stroke) { x.strokeStyle = stroke; x.lineWidth = width; x.stroke(p) } x.restore() }
  x.setTransform(k, 0, 0, k, 0, 0); x.fillStyle = INK.deep; x.fillRect(0, 0, CW, CH); x.lineJoin = x.lineCap = 'round'; x.textBaseline = 'alphabetic'; x.textAlign = 'left'
  // tints and lines, drawn at the scale of the sheet
  x.setTransform(k * v.z, 0, 0, k * v.z, k * (F - v.x * v.z), k * (F - v.y * v.z))
  for (const [l, c] of [[-10, INK.ten], [-5, INK.five], [-2, INK.two], [0, INK.dry], [HIGH, INK.land]]) { x.fillStyle = c; x.fill(paths[l], 'evenodd') }
  for (const [c, w, ls] of [[INK.hill, .6, [10, 20, 30, 40]], [INK.line, .7, [-30, -20, -10, -5, -2]], ['#6F7F55', .6, [0]], [INK.coast, 1, [HIGH]]]) { x.strokeStyle = c; x.lineWidth = w / v.z; for (const l of ls) x.stroke(paths[l]) }
  x.setTransform(k, 0, 0, k, 0, 0)
  x.strokeStyle = '#8F7C4C'; x.lineWidth = .8 * g; x.setLineDash([]); for (const r of ROADS) { x.beginPath(); r.forEach(([a, b], i) => { const n = r[i + 1]; i ? n ? x.quadraticCurveTo(X(a), Y(b), X((a + n[0]) / 2), Y((b + n[1]) / 2)) : x.lineTo(X(a), Y(b)) : x.moveTo(X(a), Y(b)) }); x.stroke() }
  x.fillStyle = '#7D8A5C'; for (const [a, b] of sand) { const p = X(a), q = Y(b); if (seen(p, q, 0)) x.fillRect(p, q, .8, .8) }
  for (const [a, b] of reeds) shape('reeds', X(a), Y(b), .9 * g, null, '#6B7A44', .7)
  // the cable that brings electricity to the island: a wavy line
  x.strokeStyle = INK.magenta; x.globalAlpha = .7; x.lineWidth = .8; x.beginPath(); let run = 0; for (let i = 1; i < CABLE.length; i++) { const [a, b] = CABLE[i - 1].map((c, j) => (j ? Y : X)(c)), [c, d] = CABLE[i].map((c, j) => (j ? Y : X)(c)), n = hypot(c - a, d - b); for (let s = 0; s < n; s += 1.4, run += 1.4) { const w = 1.7 * sin(run * .72), p = mix(a, c, s / n) - (d - b) / n * w, q = mix(b, d, s / n) + (c - a) / n * w; run ? x.lineTo(p, q) : x.moveTo(p, q) } } x.stroke(); x.globalAlpha = 1
  // latitude and longitude, closer together as one zooms
  const pick = (px, least) => NICE.find(s => s * px * v.z >= least) || 1, lonX = m => X((WEST - m) * LON), latY = m => Y((NORTH - m) * MILE), east = WEST - (v.x + (CW - 2 * F) / v.z) / LON, west = WEST - v.x / LON, south = NORTH - (v.y + (CH - 2 * F) / v.z) / MILE, north = NORTH - v.y / MILE
  const dx = pick(LON, 86), dy = pick(MILE, 86), M = every(dx, east, west), N = every(dy, south, north)
  x.strokeStyle = '#33424C'; x.globalAlpha = .4; x.lineWidth = .5; x.beginPath(); for (const m of M) { x.moveTo(lonX(m), F); x.lineTo(lonX(m), CH - F) } for (const m of N) { x.moveTo(F, latY(m)); x.lineTo(CW - F, latY(m)) } x.stroke(); x.globalAlpha = 1
  // the compass rose: true north outside, magnetic north inside
  const [ra, rb, r] = ROSE, cx = X(ra), cy = Y(rb), around = (turn, f) => { x.save(); x.translate(cx, cy); x.rotate(turn); f(); x.restore() }
  if (seen(cx, cy, 70)) {
    x.strokeStyle = x.fillStyle = INK.magenta; x.globalAlpha = .78; x.lineWidth = .6; x.beginPath()
    for (const [R, long, small, off] of [[r, 6, 3, 0], [r - 17, 5, 2.4, .0175]]) { x.moveTo(cx + R, cy); x.arc(cx, cy, R, 0, 2 * PI); for (let i = 0; i < 72; i++) { const w = i / 36 * PI + off, l = i % 6 ? i % 2 ? small : small + .8 : long; x.moveTo(cx + sin(w) * R, cy - cos(w) * R); x.lineTo(cx + sin(w) * (R - l), cy - cos(w) * (R - l)) } } x.stroke()
    font(6.6); for (let i = 30; i < 360; i += 30) around(i * PI / 180, () => { const s = String(i).padStart(3, '0'); x.fillText(s, -wide(x, s) / 2, 12.4 - r) })
    around(0, () => { x.beginPath(); x.moveTo(0, -r - 5); x.lineTo(3.2, 9 - r); x.lineTo(0, 6.4 - r); x.lineTo(-3.2, 9 - r); x.closePath(); x.fill() })
    around(.0175, () => { x.beginPath(); x.moveTo(0, 19 - r); x.lineTo(0, r - 19); x.moveTo(19 - r, 0); x.lineTo(r - 19, 0); x.stroke(); font(6.4); const s = '1°00′E 2026 (11′E)'; x.fillText(s, -wide(x, s) / 2, -3) }); x.globalAlpha = 1
  }
  // figures of the depth lines; then soundings, metres large, tenths small and lower, underlined where the sea floor dries
  font(7.6 * g, 'italic'); for (const f of figures) { if (f.zoom > close) continue; const a = X(f.x), b = Y(f.y); if (!seen(a, b, 8)) continue; const s = String(f.l), w = wide(x, s); x.save(); x.translate(a, b); x.rotate(f.turn); x.fillStyle = f.l > 10 ? INK.deep : f.l > 5 ? INK.ten : f.l > 2 ? INK.five : INK.two; x.fillRect(-w / 2 - 1.6, -2, w + 3.2, 4); x.fillStyle = '#4A7F98'; x.fillText(s, -w / 2, 2.7 * g); x.restore() }
  for (const s of soundings) {
    if (s.zoom > close) continue; const a = X(s.x), b = Y(s.y); if (!seen(a, b, -9)) continue
    const n = abs(s.h), m = String(n < 20 ? floor(n) : round(n)), d = n < 20 ? floor(n % 1 * 10) : 0, z = 9 * g; font(z, 'italic'); const w = wide(x, m)
    x.fillStyle = s.h > 0 ? '#4A5836' : INK.text; x.fillText(m, a - w / 2, b + z * .35); if (d) { font(z * .74, 'italic'); x.fillText(d, a + w / 2 + .2, b + z * .59) } if (s.h > 0) x.fillRect(a - w / 2, b + z * .48, w, .7)
    if (s.bed && b + z * 1.4 < CH - F) { font(z * .78, 'italic'); x.fillText(t.bed[s.bed], a - w / 2, b + z * 1.32) }
  }
  // names: upright on land, slanted at sea
  for (const [n, a, b, size, first, wet, turn = 0, gap = 0, bend = 0, left = 0] of NAMES) { if (first > close) continue; const p = X(a), q = Y(b); if (!seen(p, q, 90)) continue; wet ? font(size * g, 'italic') : font(size * g * 1.06, size > 10.5 ? '500' : '400', 'News'); x.fillStyle = wet ? '#2B647F' : '#2A261D'; const s = t.places[n]; word(x, s, p + left * ([...s].reduce((w, c) => w + wide(x, c) + gap * g, 0)) / 2, q, turn, gap * g, bend) }
  // houses, chapel, slip; then buoys, lights, rocks
  const big = v.z ** .55; x.fillStyle = '#3A3428'; for (const [a, b, w, h, turn] of HOUSES) { x.save(); x.translate(X(a), Y(b)); x.rotate(turn); x.fillRect(-w / 2 * big, -h / 2 * big, w * big, h * big); x.restore() }
  for (const [a, b] of PEAKS) { const p = X(a), q = Y(b); if (!seen(p, q, 0)) continue; x.beginPath(); x.arc(p, q, .9 * g, 0, 7); x.fill(); font(7.4 * g); x.fillText(round(sea().heightAt(a, b)), p + 2.6 * g, q + 2.6 * g) }
  shape('church', X(48), Y(300), 1.1 * g, null, '#2A261D', 1.1); shape('slip', X(106), Y(332), .62 * big, null, '#3A3428', 1, 2.5)
  for (const [n, a, b, words] of MARKS) {
    const p = X(a), q = Y(b); if (!seen(p, q)) continue; const red = n === 'red' || n === 'red2', pole = n === 'north' || n === 'east', lit = n === 'house' ? 1.5 : red || pole || n === 'green' ? .86 : 0
    if (lit) shape('flare', p, q, lit * g, INK.magenta); if (n === 'house') shape('star', p, q, g, '#1F1C17')
    if (red) shape('can', p, q, g, '#D8372E', '#2B2620', .7, .24); if (n === 'green') shape('cone', p, q, g, '#2E9A57', '#2B2620', .7, .24)
    if (pole) { shape('post', p, q, g, '#F3C531', '#2B2620', .7); x.fillStyle = '#1F1C17'; if (n === 'north') x.fillRect(p - 1.8 * g, q - 9.6 * g, 3.6 * g, 4.2 * g); else { x.fillRect(p - 1.3 * g, q - 9.6 * g, 2.6 * g, 2.7 * g); x.fillRect(p - 2.5 * g, q - 3.8 * g, 5 * g, 2.7 * g) } shape(n === 'north' ? 'ups' : 'apart', p, q, g, '#1F1C17') }
    if (lit && n !== 'house') shape('foot', p, q, g, '#fff', '#2B2620', .7)
    if (n === 'rock' || n === 'awash' || n === 'wreck') { shape(n, p, q, g, null, '#2B2620', .9); x.setLineDash([.1, 2.1]); x.lineWidth = 1; x.strokeStyle = '#2B2620'; x.beginPath(); x.ellipse(p, q, (n === 'wreck' ? 9.5 : 5.4) * g, 5.4 * g, 0, 0, 2 * PI); x.stroke(); x.setLineDash([]) }
    if (n === 'anchor') shape(n, p, q, g, null, INK.magenta, 1); if (n === 'stream') shape(n, p, q, g, null, '#4B5C68', .8, -1.1)
    if (words) { const s = t[words] || words; font(7.4 * g, n === 'wreck' ? 'italic' : ''); x.fillStyle = lit ? '#7E2259' : INK.text; x.fillText(s, n === 'green' ? p - 9 * g - wide(x, s) : p + (n === 'house' ? 21 : n === 'wreck' ? 12 : 9) * g, q + (n === 'house' ? 17 : lit ? 5.5 : 2.5) * g) }
  }
  // the frame, over everything: a black and white scale of tenths of a minute, and its figures
  x.fillStyle = INK.paper; for (const b of [[0, 0, CW, F], [0, CH - F, CW, F], [0, 0, F, CH], [CW - F, 0, F, CH]]) x.fillRect(...b)
  const bars = (d, from, to, at, lo, hi, draw) => { x.fillStyle = INK.black; for (const m of every(d, from - d, to)) if (round(m / d) % 2 === 0) { const a = max(min(at(m), at(m + d)), lo), b = min(max(at(m), at(m + d)), hi); if (b > a) draw(a, b - a) } }
  bars(pick(LON, 11), east, west, lonX, F, CW - F, (a, w) => { x.fillRect(a, F - 3.6, w, 3); x.fillRect(a, CH - F + .6, w, 3) }); bars(pick(MILE, 11), south, north, latY, F, CH - F, (a, w) => { x.fillRect(F - 3.6, a, 3, w); x.fillRect(CW - F + .6, a, 3, w) })
  x.strokeStyle = INK.black; x.lineWidth = .7; x.strokeRect(F - .3, F - .3, CW - 2 * F + .6, CH - 2 * F + .6); x.strokeRect(F - 3.9, F - 3.9, CW - 2 * F + 7.8, CH - 2 * F + 7.8)
  const figure = (m, d, whole, side) => { const deg = floor(m / 60 + 1e-9), s = (m - deg * 60).toFixed(d < .1 ? 2 : d < 1 ? 1 : 0).split('.'); return (whole || abs(m - deg * 60) < 1e-6 ? deg + '°' : '') + s[0].padStart(2, '0') + (+s[1] ? t.dot + s[1] : '') + '′' + (whole ? side : '') }
  font(7.8); x.fillStyle = INK.black; M.forEach((m, i) => { const s = figure(m, dx, i === M.length - 1, 'W'), a = lonX(m), w = wide(x, s); if (a - w / 2 < F || a + w / 2 > CW - F) return; x.fillText(s, a - w / 2, 9.2); x.fillText(s, a - w / 2, CH - 4.2) })
  N.forEach((m, i) => { const s = figure(m, dy, i === N.length - 1, 'N'), b = latY(m), w = wide(x, s); if (b - w / 2 < F || b + w / 2 > CH - F) return; for (const [a, turn] of [[9.2, -PI / 2], [CW - 9.2, PI / 2]]) { x.save(); x.translate(a, b); x.rotate(turn); x.fillText(s, -w / 2, 0); x.restore() } })
  if (CH < 200) return // no room for the scale
  const unit = STEPS.find(u => u * 2 * MILE * v.z <= 124), px = unit * MILE * v.z, x0 = v.left + 10, y0 = CH - F - 14; x.fillStyle = INK.paper; x.fillRect(x0 - 10, y0 - 19, px * 2 + 32, 26)
  x.fillStyle = INK.black; x.fillRect(x0, y0, px, 3); x.strokeRect(x0, y0, px * 2, 3); font(7.6); [0, unit, unit * 2].forEach((n, i) => { const s = String(n).replace('.', t.dot); x.fillText(s + (i === 2 ? ' ' + t.mile : ''), x0 + i * px - wide(x, s) / 2, y0 - 5) })
}

// ---- Icons: one set, 18 by 18, lines of 1.5. `off` adds the stroke that crosses out a microphone or a camera.
const ICONS = {
  mic: 'M9 2.2a2.3 2.3 0 0 0-2.3 2.3v4a2.3 2.3 0 0 0 4.6 0v-4A2.3 2.3 0 0 0 9 2.2M4.3 8.4a4.7 4.7 0 0 0 9.4 0M9 13.1v2.7M6.7 15.8h4.6', cam: 'M3.7 4.3h6.4a1.5 1.5 0 0 1 1.5 1.5v6.4a1.5 1.5 0 0 1-1.5 1.5H3.7a1.5 1.5 0 0 1-1.5-1.5V5.8a1.5 1.5 0 0 1 1.5-1.5M11.6 8l4.2-2.4v6.8L11.6 10',
  share: 'M3.7 3.2h10.6a1.5 1.5 0 0 1 1.5 1.5v6.2a1.5 1.5 0 0 1-1.5 1.5H3.7a1.5 1.5 0 0 1-1.5-1.5V4.7a1.5 1.5 0 0 1 1.5-1.5M6.4 15.4h5.2M9 10V5.9M7.1 7.6L9 5.7l1.9 1.9', pen: 'M2.9 15.1l.8-3.3 8.5-8.5a1.5 1.5 0 0 1 2.1 0l.4.4a1.5 1.5 0 0 1 0 2.1l-8.5 8.5zM10.8 4.7l2.5 2.5',
  hand: 'M6 9.6V4.7a1 1 0 0 1 2 0v3.6M8 8.2V3.2a1 1 0 0 1 2 0v5M10 8.3V4a1 1 0 0 1 2 0v4.8M12 8.9V6.1a1 1 0 0 1 2 0v4.6a5.1 5.1 0 0 1-5.1 5.1c-2.2 0-3.5-.9-4.5-2.7l-1.6-2.9c-.6-1.1.8-2 1.6-1.1L6 11', flag: 'M4.6 15.8V2.7M4.6 3.4h8.8l-2.2 3 2.2 3H4.6',
  undo: 'M6.2 4.1L3 7.3l3.2 3.2M3.2 7.3h7.4a3.6 3.6 0 0 1 0 7.2H7.4', redo: 'M11.8 4.1L15 7.3l-3.2 3.2M14.8 7.3H7.4a3.6 3.6 0 0 0 0 7.2h3.2', more: 'M9 4.4v9.2M4.4 9h9.2', less: 'M4.4 9h9.2', log: 'M3 4.8h12M3 9h12M3 13.2h7.4', shut: 'M4.8 4.8l8.4 8.4M13.2 4.8l-8.4 8.4',
}
const icon = (n, off = false) => `<svg class="icon" viewBox="0 0 18 18" aria-hidden="true"><path d="${ICONS[n]}"/>${off ? '<path class="gap" d="M4.3 2.1l12.2 12.2"/><path class="bar" d="M2.6 2.6l12.8 12.8"/>' : ''}</svg>`

// ---- The people: a colour on the chart, a lighter one on the dark, a small drawing.
const P = (fill, d) => `<path fill="${fill}" d="${d}"/>`, O = (fill, x, y, r) => `<circle fill="${fill}" cx="${x}" cy="${y}" r="${r}"/>`, L = (stroke, w, d) => `<path fill="none" stroke="${stroke}" stroke-width="${w}" stroke-linecap="round" stroke-linejoin="round" d="${d}"/>`
const FACES = { // the drawings of the club's chat (chat.js): one person, one drawing
  nour: O('#453E55', 20, 20, 20) + O('#F1DFAE', 20, 20, 11.5) + P('#DCC58C', 'M25.7 10a11.5 11.5 0 1 1-15 16.9A13.5 13.5 0 0 0 25.7 10Z') + O('#CDB479', 16.4, 16.3, 2.3) + O('#CDB479', 22.6, 23.7, 3) + O('#D8C088', 15.2, 23.2, 1.3) + O('#D8C088', 22.3, 14.6, 1.1),
  basile: O('#5C6B66', 20, 20, 20) + P('#3F4B47', 'M7.6 27.2c2.6 5.3 20.6 6 25.4.6 1.2 3.7-5.3 6.5-12.7 6.5S6.4 31.2 7.6 27.2Z') + P('#CFC5B3', 'M7.3 23.3c.4-6.6 6.6-12.4 14.3-12.4 7.3 0 12.3 5.6 11.9 11.3-.4 6-6.6 8.8-13.7 8.8-7 0-12.8-2.5-12.5-7.7Z') + P('#B3A894', 'M7.4 24.6c4.3 3 18.3 3.6 26-1.2-.9 5.2-6.8 7.6-13.6 7.6-6.6 0-12.1-2.2-12.4-6.4Z') + L('#F4EEE1', 1.7, 'M14.2 12.9c2.5 4.3 8.8 6.9 18.5 5.3') + L('#F4EEE1', .9, 'M11.8 14.8c1.5 3.4 4.3 5.6 7.3 6.7'),
  ines: O('#F4E4C6', 20, 20, 20) + P('#E07B22', 'M6.7 14.3h26.6a13.3 13.3 0 0 1-26.6 0Z') + P('#FCEFD2', 'M8.5 14.3h23a11.5 11.5 0 0 1-23 0Z') + P('#F59B33', 'M9.9 15.3h8.6l-6.3 6.1a10 10 0 0 1-2.3-6.1ZM30.1 15.3h-8.6l6.3 6.1a10 10 0 0 0 2.3-6.1ZM13.2 22.4l6.2-6v8.7a10 10 0 0 1-6.2-2.7ZM26.8 22.4l-6.2-6v8.7a10 10 0 0 0 6.2-2.7Z') + O('#FFD08A', 16.7, 21, .8) + O('#FFD08A', 23.8, 20, .8) + O('#FFD08A', 13, 17.7, .7),
  you: O('#A8483A', 20, 20, 20) + P('#8E3A2E', 'M6 26.8c4.3 2.7 23.7 2.7 28 0A15.7 15.7 0 0 1 20 35.6 15.7 15.7 0 0 1 6 26.8Z') + P('#F6EFE2', 'M20 9.3 27.3 21H12.7Z') + P('#DACDB6', 'M20 9.3 27.3 21H20Z') + P('#F6EFE2', 'M5.7 19.3 13 21h14l7.3-1.7-5.5 9.2H11.2Z') + P('#DACDB6', 'M5.7 19.3 13 21l4.7 7.5h-6.5ZM34.3 19.3 27 21l-4.7 7.5h6.5Z') + L('#B8A78B', .7, 'M13 21l4.7 7.5M27 21l-4.7 7.5M12.7 21h14.6'),
}
const COLOURS = { nour: ['#1C5DB8', '#93BDF8'], basile: ['#CF4320', '#FF9F80'], ines: ['#C77413', '#FFC374'], you: ['#0C7A62', '#74D9BE'] }, ORDER = ['nour', 'basile', 'ines', 'you'], NAME = { nour: 'Nour', basile: 'Basile', ines: 'Inès' }
const tile = (w, t) => `<li class="${w}"><div>${w === 'you' ? '<i class="sea"></i><canvas hidden></canvas>' : ''}<svg class="face" viewBox="0 0 40 40" aria-hidden="true">${FACES[w]}</svg><b>${NAME[w] || t.you}</b><i class="hand" hidden>${icon('hand')}</i><i class="mute">${icon('mic', true)}</i><svg class="level" viewBox="0 0 12 12" aria-hidden="true"><rect x="0" y="4.2" width="2" height="3.6"/><rect x="4" y="2.6" width="2" height="6.8"/><rect x="8" y="4.2" width="2" height="3.6"/></svg></div></li>`
const button = (what, icons, tip, key = '', word = '') => `<button type="button" data-do="${what}" data-tip="${tip}" data-key="${key}" aria-label="${tip}">${icons}${word && `<span>${word}</span>`}</button>`
const MAC = /Mac|iP/.test(navigator.platform) // the names of the keys

export const app = {
  id: 'call', name: { en: 'Halyard', fr: 'Halyard' }, width: 800, height: 520, small: { width: 292, height: 224 }, glow: '#C2C4C1',
  html: t => `
<header>
  <svg class="wins" viewBox="0 0 48 12" aria-hidden="true"><circle cx="6" cy="6" r="6"/><circle cx="24" cy="6" r="6"/><circle cx="42" cy="6" r="6"/></svg>
  <div class="what"><b>${t.title}</b><p><time>24:07</time><span>${t.club}</span></p></div>
  <div class="tools" role="toolbar" aria-label="${t.bar}">${button('mic', icon('mic', true), t.mic[0], 'M')}${button('cam', icon('cam', true), t.cam[0], 'C')}${button('share', icon('share'), t.share[1], 'S', t.shared[1])}${button('draw', icon('pen'), t.draw[0], 'D', t.drawn)}${button('hand', icon('hand'), t.hand[0], 'H')}<button type="button" class="leave" data-do="leave" data-tip="${t.leave}">${t.left}</button></div>
</header>
<div class="stage">
  <canvas class="sheet"></canvas><canvas class="ink"></canvas><i class="tick x" hidden></i><i class="tick y" hidden></i>${[[0, 0], [100, 0], [100, 100], [0, 100]].map(([a, b]) => `<i class="corner" style="left:${a}%;top:${b}%"></i>`).join('')}
  <div class="pad" role="application" tabindex="0" aria-label="${t.chart}"></div>
  <div class="zoom" role="toolbar" aria-label="${t.zoom}">${button('less', icon('less'), t.farther, '−')}<button type="button" class="scale" data-do="whole" data-tip="${t.whole}" data-key="0"></button>${button('more', icon('more'), t.nearer, '+')}</div>
  <div class="place" hidden></div>
  <div class="pens" role="toolbar" aria-label="${t.drawn}" hidden>${button('pen', icon('pen'), t.pen, 'P')}${button('flag', icon('flag'), t.flag, 'F')}<i></i>${button('undo', icon('undo'), t.undo, MAC ? '⌘Z' : 'Ctrl Z')}${button('redo', icon('redo'), t.redo, MAC ? '⇧⌘Z' : 'Ctrl Y')}</div>
</div>
<ul class="people">${ORDER.map(w => tile(w, t)).join('')}</ul>
<footer><div class="said"><b></b><p></p></div>${button('log', icon('log'), t.log[0], 'T')}</footer>
<div class="sum"><b></b><span></span></div>
<section class="log" aria-label="${t.log[0]}" tabindex="0" hidden><ol></ol></section>
<section class="gone" hidden><canvas></canvas><div><b>${t.gone}</b><p>${t.still}</p><dl></dl><button type="button" data-do="back">${t.back}</button><p class="kept">${t.kept}</p></div></section>
<span class="tip" role="tooltip" hidden></span>`,

  mount(el, changed, t) {
    const $ = s => el.querySelector(s), $$ = s => [...el.querySelectorAll(s)], calm = matchMedia('(prefers-reduced-motion: reduce)').matches, num = (v, d = 1) => v.toFixed(d).replace('.', t.dot), fill = (s, o) => s.replace(/\{(\w)\}/g, (_, k) => o[k])
    const pad = $('.pad'), sheet = $('.sheet').getContext('2d'), ink = $('.ink').getContext('2d'), heightAt = (x, y) => sea().heightAt(x, y)
    const on = { mic: false, cam: false, share: true, draw: false, hand: false }, live = { nour: true, basile: true, ines: false, you: false }, view = { x: 0, y: 0, z: 1, w: 656, h: 426, left: 0 }
    let CW = 656, CH = 426, least = 1, taken = -1e5, ready = false, k = 0, tool = 'pen', away = false, raf = 0, last = 0, began = performance.now(), stale = { sheet: true, ink: true, dom: true }

    // ---- The sheet and the window: where a point of one is on the other
    const X = u => F + (u - view.x) * view.z, Y = u => F + (u - view.y) * view.z, back = (a, b) => [(a - F) / view.z + view.x, (b - F) / view.z + view.y], inside = (a, b, m = 0) => a >= F - m && a <= CW - F + m && b >= F - m && b <= CH - F + m
    const wide0 = () => (CW - 2 * F) / view.z, tall0 = () => (CH - 2 * F) / view.z, roams = () => wide0() < W0 - 1 || tall0() < H0 - 1 // what the view holds of the sheet, and whether there is more
    const hold = () => { view.x = clamp(view.x, 0, max(0, W0 - wide0())); view.y = clamp(view.y, 0, max(0, H0 - tall0())); stale.sheet = true }
    let glide = null // { z, a, b, u, v }: the zoom to reach, keeping the point u v of the sheet under a b of the window
    const zoomTo = (z, a = CW / 2, b = CH / 2) => { const [u, v] = back(a, b); glide = { z: clamp(z, least, 7), a, b, u, v }; if (calm) while (glide) slide(1); need() }
    const slide = dt => { const s = glide; view.z = mix(view.z, s.z, 1 - exp(-dt * 13)); if (abs(view.z / s.z - 1) < .002) { view.z = s.z; glide = null } view.x = s.u - (s.a - F) / view.z; view.y = s.v - (s.b - F) / view.z; hold() }

    // ---- The route: its points, the leg being drawn, and what each leg crosses
    const route = [[112, 318], [188, 236]].map(([x, y]) => ({ x, y })); let closed = false, free = null
    const legs = () => { const r = free ? [...route, free] : closed ? [...route, route[0]] : route; return r.slice(1).map((b, i) => [r[i], b]) }
    const long = (a, b) => hypot(b.x - a.x, b.y - a.y) / MILE, course = (a, b) => String(round((atan2(b.x - a.x, a.y - b.y) * 180 / PI + 360) % 360) % 360).padStart(3, '0') + '°', total = () => legs().reduce((s, [a, b]) => s + long(a, b), 0), hours = n => { const m = round(n / 3 * 60); return m < 60 ? `${m} min` : `${floor(m / 60)} h ${String(m % 60).padStart(2, '0')}` }
    /** Follows a leg every two thirds of a pixel of the sheet and gives the parts that lack water, and the highest ground met. */
    const check = (a, b) => { const n = ceil(hypot(b.x - a.x, b.y - a.y) * 1.5), bad = []; let top = -99, at = 0; for (let i = 0; i <= n; i++) { const h = heightAt(mix(a.x, b.x, i / n), mix(a.y, b.y, i / n)); if (h > top) { top = h; at = i / n } if (h > -KEEL) { const l = bad[bad.length - 1]; l && l[1] >= (i - 1.5) / n ? l[1] = i / n : bad.push([i / n, i / n]) } } return { bad, top, at } }
    const sum = () => { const n = total(); $('.sum b').textContent = `${num(n)} ${t.miles}`; $('.sum span').textContent = `${hours(n)} ${t.speed}` }

    // ---- What people leave on the chart: strokes, marks, and the way back
    const strokes = [], marks = [], done = [], undone = []
    const did = (undo, redo) => { done.push({ undo, redo }); undone.length = 0; arrows() }, step = (from, to, what) => { const a = from.pop(); if (!a) return; a[what](); to.push(a); arrows(); stale.ink = stale.dom = true; need() }, able = (n, yes) => $(n).setAttribute('aria-disabled', !yes), arrows = () => { able('[data-do=undo]', done.length); able('[data-do=redo]', undone.length) } // not `disabled`, which would drop the focus and the keys with it

    /** Everything drawn over the sheet: strokes, then the route with its courses and distances. */
    const drawInk = () => {
      const x = ink; x.setTransform(k, 0, 0, k, 0, 0); x.clearRect(0, 0, CW, CH); x.lineJoin = x.lineCap = 'round'
      for (const s of strokes) { x.strokeStyle = s.colour; x.lineWidth = 2.4; x.beginPath(); const p = s.points.map(([a, b]) => [X(a), Y(b)]); x.moveTo(...p[0]); if (p.length < 3) x.lineTo(p[p.length - 1][0] + .1, p[p.length - 1][1]); else { for (let i = 1; i < p.length - 1; i++) x.quadraticCurveTo(...p[i], (p[i][0] + p[i + 1][0]) / 2, (p[i][1] + p[i + 1][1]) / 2); x.lineTo(...p[p.length - 1]) } x.stroke() }
      const [red] = COLOURS.basile, L = legs().map(([a, b]) => ({ a, b, A: [X(a.x), Y(a.y)], B: [X(b.x), Y(b.y)], ...check(a, b) })), path = l => { x.beginPath(); x.moveTo(...l.A); x.lineTo(...l.B) }
      for (const l of L) { x.strokeStyle = '#fffffc'; x.globalAlpha = .7; x.lineWidth = 4.6; path(l); x.stroke(); x.globalAlpha = 1 }
      for (const l of L) for (const [p, q] of l.bad) { x.strokeStyle = '#E3173E'; x.globalAlpha = .34; x.lineWidth = 10; x.beginPath(); x.moveTo(mix(l.A[0], l.B[0], p), mix(l.A[1], l.B[1], p)); x.lineTo(mix(l.A[0], l.B[0], q), mix(l.A[1], l.B[1], q)); x.stroke(); x.globalAlpha = 1 }
      for (const l of L) { x.strokeStyle = red; x.lineWidth = 1.9; path(l); x.stroke() }
      const taken = []; for (const l of L) { // no label over another one
        const [ax, ay] = l.A, [bx, by] = l.B, size = hypot(bx - ax, by - ay); let p = 1, q = 0; for (let i = 0; i <= 30; i++) if (inside(mix(ax, bx, i / 30), mix(ay, by, i / 30), -8)) { p = min(p, i / 30); q = max(q, i / 30) } if (q <= p || size * (q - p) < 30) continue
        const turn = atan2(by - ay, bx - ax), flip = abs(turn) > PI / 2, c = flip ? turn + PI : turn, spot = (m, y, d = 0) => [mix(ax, bx, m) - sin(c) * y + cos(c) * d, mix(ay, by, m) + cos(c) * y + sin(c) * d]
        const crowd = m => [9, -9].reduce((n, y) => n + 3 * taken.filter(([a, b]) => hypot(a - spot(m, y)[0], b - spot(m, y)[1]) < 27).length + [-16, 0, 16].filter(d => L.some(o => o !== l && along(...spot(m, y, d), [o.A, o.B]) < 8)).length, abs(m - (p + q) / 2))
        const m = [.5, .42, .58, .34, .66, .27, .73].map(i => mix(p, q, i)).sort((a, b) => crowd(a) - crowd(b))[0]; x.save(); x.translate(mix(ax, bx, m), mix(ay, by, m)); x.rotate(c)
        x.fillStyle = red; const w = min(size * (q - m) - 10, 26) * (flip ? -1 : 1), s = flip ? -1 : 1; if (size * (q - p) > 62) { x.beginPath(); x.moveTo(w + 5.5 * s, 0); x.lineTo(w - 3 * s, -3.6); x.lineTo(w - 3 * s, 3.6); x.closePath(); x.fill() }
        if (size * (q - p) > 44) { x.font = '500 9.8px Fira'; x.lineWidth = 3.4; x.strokeStyle = '#FFFFFCE0'; x.fillStyle = '#8F2A10'; for (const [s, y] of [[`${num(long(l.a, l.b), 2)} ${t.mile}`, 12.2], [course(l.a, l.b), -5.4]]) { const w = x.measureText(s).width, at = spot(m, y - 3.4); if (taken.some(([a, b, o]) => o !== l && hypot(a - at[0], b - at[1]) < 23)) continue; taken.push([...at, l]); x.strokeText(s, -w / 2, y); x.fillText(s, -w / 2, y) } } x.restore()
        if (l.bad.length) { const a = mix(ax, bx, l.at), b = mix(ay, by, l.at); if (inside(a, b, -6)) { const s = l.top >= HIGH ? t.ashore : fill(l.top >= 0 ? t.dries : t.deep, { d: num(abs(l.top)) }); x.font = '500 10px Fira'; const w = x.measureText(s).width + 11, right = a - 12 - w > F ? -12 - w : 12; x.fillStyle = '#C8102E'; x.beginPath(); x.roundRect(a + right, b - 8, w, 16, 3); x.fill(); x.fillStyle = '#fff'; x.fillText(s, a + right + 5.5, b + 3.5) } }
      }
      for (const b of [[0, 0, CW, F], [0, CH - F, CW, F], [0, 0, F, CH], [CW - F, 0, F, CH]]) x.clearRect(...b) // no clip(): what runs over the frame is wiped
    }

    // ---- The other people's pointers. Each has a list of gestures to make, one after the other.
    const hands = { nour: { x: 352, y: 312 }, basile: { x: 188, y: 236 } }; for (const [w, h] of Object.entries(hands)) { h.todo = []; h.still = 1.5; h.el = document.createElement('div'); h.el.className = `pointer ${w}`; h.el.innerHTML = `<svg viewBox="0 0 16 18" aria-hidden="true"><path d="M2.2 1.8L13.6 9.4L8.3 10.6L5.4 15.4Z"/></svg><b>${NAME[w]}</b>`; pad.append(h.el) }
    const go = (w, to, more = {}) => hands[w].todo.push({ to, ...more }), pause = (w, time) => go(w, null, { time })
    const gesture = (h, dt, real) => {
      const g = h.todo[0]; if (!g) { if ((h.still -= real) < 0) { h.still = (2 + Math.random() * 5) * (turn < t.chat.length ? 1 : 3); h.home ??= [h.x, h.y]; const a = Math.random() * 7, r = 3 + Math.random() * 11; h.todo.push({ to: [clamp(h.home[0] + cos(a) * r, 8, W0 - 40), clamp(h.home[1] + sin(a) * r, 8, H0 - 24)], idle: true, time: .3 + r * .02 }) } return } // at rest a hand still moves a little, around the same place
      if (!g.p) { g.p = 0; g.from = [h.x, h.y]; if (typeof g.to === 'function') g.to = g.to(); g.time ??= .34 + hypot(g.to[0] - h.x, g.to[1] - h.y) * .0036; g.bend ??= (Math.random() - .5) * .28; g.start?.() }
      g.p = min(1, g.p + dt / g.time); const e = ease(g.p); if (g.round) { const [cx, cy, rx, ry, n] = g.round, a = -2.2 + e * n * 2 * PI, r = 1 + .06 * noise(a * .7, cx) + .05 * e; [h.x, h.y] = [cx + cos(a) * rx * r, cy + sin(a) * ry * r] } else if (g.to) { const [a, b] = g.from, [c, d] = g.to, q = 4 * e * (1 - e) * g.bend; h.x = mix(a, c, e) - (d - b) * q; h.y = mix(b, d, e) + (c - a) * q }
      if (g.round || g.to) stale.dom = true; g.move?.(h.x, h.y); if (g.p === 1) { h.todo.shift(); if (!g.idle) h.home = null; g.end?.() }
    }
    /** Basile draws a leg: he goes near the point, corrects, and clicks. Without a point he closes the route on its start. */
    const leg = (x, y) => { const to = x === undefined ? [route[0].x, route[0].y] : [x, y], move = (a, b) => { free = { x: a, y: b }; stale.ink = true }; go('basile', [to[0] + 5, to[1] - 4], { time: .8 + hypot(to[0] - route[route.length - 1].x, to[1] - route[route.length - 1].y) * .0048, bend: .05, move, start: () => { hands.basile.x = route[route.length - 1].x; hands.basile.y = route[route.length - 1].y } }); go('basile', to, { time: .34, bend: 0, move, end: () => { free = null; x === undefined ? closed = true : route.push({ x, y }); knots(); sum(); stale.ink = stale.dom = true } }); pause('basile', .3) }
    const circle = (w, round, colour) => { const s = { colour, points: [] }, [cx, cy, rx, ry] = round, a = -2.2; go(w, [cx + cos(a) * rx, cy + sin(a) * ry]); go(w, null, { round, time: round[4] * 1.15, start: () => colour && strokes.push(s), move: (x, y) => { if (colour) { s.points.push([x, y]); stale.ink = true } } }) }

    // ---- The conversation: a line at a time, word by word, with the outline of whoever talks
    let line = null, rest = calm ? 0 : 1.4, turn = 0, loud = 0; const queue = [], log = $('.log ol'), said = {}
    const clock = () => 24 * 60 + 7 + floor((performance.now() - began) / 1000), time = s => `${floor(s / 60)}:${String(s % 60).padStart(2, '0')}`
    const note = (at, who, text) => { const end = $('.log').scrollTop + $('.log').clientHeight > $('.log').scrollHeight - 30, li = document.createElement('li'); li.className = who; li.innerHTML = '<time></time><b></b><p></p>'; li.children[0].textContent = at; li.children[1].textContent = NAME[who]; li.children[2].textContent = text; log.append(li); if (end) $('.log').scrollTop = 1e6 }
    const speak = ([who, words, acts]) => {
      const text = fill(words, { n: num(total()), h: hours(total()) }), W = text.split(' '); let at = 0; line = { who, W, at: W.map(w => { const a = at; at += .13 + w.length * .05 + (/[.,?]$/.test(w) ? .2 : 0); return a }), end: 0, t: 0, n: 0, keep: !!acts }; line.end = at + .25
      $('footer .said').className = `said ${who}`; $('.said b').textContent = NAME[who]; $('.said p').textContent = calm ? text : ''; note(time(clock()), who, text); if (!live[who]) sound(who, true); acts?.()
    }
    const sound = (w, open) => { live[w] = open; $(`.people .${w}`).classList.toggle('open', open) }
    const talk = dt => {
      if (line) {
        line.t += dt; let n = line.n; while (n < line.W.length && line.at[n] <= line.t) n++; if (n !== line.n) { line.n = n; const p = $('.said p'); p.textContent = line.W.slice(0, n).join(' '); p.scrollTop = p.scrollHeight; stale.dom = true }
        if (line.t > line.end) { if (line.who === 'ines') sound('ines', false); line = null; rest = queue.length ? .7 + Math.random() * .8 : 1.5 + Math.random() * 3.5 }
      } else if ((rest -= dt) < 0 && !(on.share && Object.values(hands).some(h => h.todo.some(g => !g.idle)))) { while (queue[0]?.good && !queue[0].good()) queue.shift(); const next = on.share || !queue[0]?.[2] ? queue.shift() || t.chat[turn++] : null; if (next) speak(next) } // what is said is said once; then the call is quiet, and people only answer
      const w = line?.who, aim = line && line.t < line.end - .25 ? clamp(.62 + .7 * noise(line.t * 5.2, 3), .25, 1) : 0; loud += (aim - loud) * min(1, dt * (aim > loud ? 22 : 9))
      for (const p of ORDER) voice(p, p === w ? loud : p === 'you' && on.mic ? max(0, .15 * noise(performance.now() / 260, 1)) : 0)
    }
    const heard = {}, voice = (w, v) => { v = round(v * 24) / 24; if (heard[w] === v) return; heard[w] = v; const li = $(`.people .${w}`), c = COLOURS[w][1]; li.style.backgroundColor = v > .2 ? c + round(60 + v * 195).toString(16).padStart(2, '0') : 'transparent'; li.querySelectorAll('.level rect').forEach((r, i) => { const h = [3.6, 6.8, 3.6][i] + v * [6, 5.2, 7][i]; r.setAttribute('height', h.toFixed(1)); r.setAttribute('y', (6 - h / 2).toFixed(1)) }); stale.dom = true }
    /** Someone answers what the visitor did: not twice in ten seconds, and before the talk goes on. One answer waits at a time, and it is dropped if it comes late or is no longer true. */
    const STILL = { mic: () => on.mic, cam: () => on.cam, hand: () => on.hand, muted: () => on.hand && !on.mic, lost: () => !on.share, found: () => on.share }
    const react = (kind, o = {}, which = t.react[kind]) => { const now = performance.now(); if (away || now - (said[kind] ?? -1e5) < 1e4) return; said[kind] = now; const l = [which[0], fill(which[1], { n: num(total()), h: hours(total()), ...o })]; if (calm) { speak(l); return need() } l.good = () => performance.now() - now < 9e3 && (STILL[kind]?.() ?? true); if (queue[0]?.good) queue.shift(); queue.unshift(l); rest = min(rest, .5); if (line && !line.keep && line.end - line.t > 1.6) line.end = line.t + 1.6 }

    const planned = [[262, 34], [520, 110], [478, 188], [586, 262], [166, 284]], S = t.script, scene = [
      ['basile', S[0], () => { leg(290, 72); go('basile', [404, 30]) }], ['nour', S[1], () => { circle('nour', [287, 88, 21, 19, 1.12], COLOURS.nour[0]); go('nour', [160, 50]) }],
      ['basile', S[2], () => { go('basile', () => [route[2].x, route[2].y]); go('basile', planned[0], { time: 1.5, bend: .12, move: (x, y) => { Object.assign(route[2], { x, y }); sum(); stale.ink = stale.dom = true } }) }],
      ['basile', S[3], () => leg(...planned[1])], ['ines', S[4]], ['nour', S[5], () => { circle('nour', [484, 182, 20, 12, 1.6]); go('nour', [572, 158]) }], ['basile', S[6], () => leg(...planned[2])], ['basile', S[7], () => { leg(...planned[3]); leg(...planned[4]); leg(); go('basile', [172, 292]) }], ['nour', S[8], () => go('nour', [392, 318])], ['nour', S[9]], ['ines', S[10]]]

    // ---- The points of the route: real buttons over the chart, dragged or moved with the arrow keys
    const dots = []
    const knots = () => { while (dots.length < route.length) { const b = document.createElement('button'); b.type = 'button'; b.className = 'knot'; b.innerHTML = '<i></i>'; b.tabIndex = dots.length ? -1 : 0; dots.push(b); pad.append(b) } route.forEach((p, i) => { let n = 0; for (let j = 1; j <= i; j++) n += long(route[j - 1], route[j]); dots[i].setAttribute('aria-label', p.words = fill(t.point, { i: i + 1, n: `${num(n)} ${t.mile}` })) }) }
    const moved = (i, x, y) => { Object.assign(route[i], { x: clamp(x, 2, W0 - 2), y: clamp(y, 2, H0 - 2) }); knots(); sum(); stale.ink = stale.dom = true; need() }
    const judge = i => { const worst = legs().filter(([a, b]) => a === route[i] || b === route[i]).map(([a, b]) => check(a, b).top).reduce((a, b) => max(a, b), -99); react(worst >= HIGH ? 'ground' : worst >= 0 ? 'dry' : worst > -KEEL ? 'shoal' : 'fine', { d: num(-worst) }) }
    const settle = (i, a) => { const b = { ...route[i] }; if (hypot(a.x - b.x, a.y - b.y) < .5) return; did(() => moved(i, a.x, a.y), () => moved(i, b.x, b.y)); judge(i) }

    // ---- Marks: a flag, and a name one can type
    const mark = (x, y) => { const m = { x, y, name: '', el: document.createElement('div') }; m.el.className = 'mark'; m.el.innerHTML = `<button type="button">${icon('flag')}<span></span></button><input maxlength="48" placeholder="${t.name}" aria-label="${t.name}" spellcheck="false">`
      const [b, i] = m.el.children, say = () => { const h = heightAt(m.x, m.y); b.lastChild.textContent = m.name || fill(h >= HIGH ? t.land : h >= 0 ? t.dries : t.deep, { d: num(abs(h)) }) }, edit = open => { m.el.classList.toggle('edit', open); if (open) { i.value = m.name; i.focus({ preventScroll: true }) } else say(); stale.dom = true; need() }
      i.onkeydown = e => { e.stopPropagation(); if (e.key !== 'Enter' && e.key !== 'Escape') return; e.preventDefault(); if (e.key === 'Enter') m.name = i.value.trim(); edit(false); b.focus({ preventScroll: true }) }; i.onblur = () => { if (m.el.classList.contains('edit')) { m.name = i.value.trim(); edit(false) } }; i.oninput = () => { stale.dom = true; need() }; b.onclick = () => edit(true)
      const add = () => { marks.push(m); pad.append(m.el) }, drop = () => { marks.splice(marks.indexOf(m), 1); m.el.remove() }; say(); add(); did(drop, add); stale.dom = true; place(); edit(true); const h = heightAt(x, y); react(h >= HIGH ? 'shore' : h >= 0 ? 'dry' : 'flag', { d: num(max(0, -h), abs(h) < 10 ? 1 : 0) }) }

    // ---- What the pointer reads: the depth, or the thing under it, and its position on the frame
    const read = document.createElement('div'); read.className = 'read'; read.hidden = true; read.setAttribute('role', 'status'); pad.append(read); const beam = document.createElement('i'); beam.className = 'beam'; beam.hidden = true; pad.append(beam); const cross = document.createElement('i'); cross.className = 'cross'; cross.hidden = true; pad.append(cross)
    let at = null, lamp = null, lit = 0
    const look = (a, b, words) => {
      at = a === undefined || !inside(a, b) ? null : [a, b]; const quiet = !at || held?.stroke; read.hidden = quiet || !!held?.pan; for (const e of [$('.place'), ...$$('.tick')]) e.hidden = !at; stale.dom = true; need(); if (!at) { lamp = null; beam.hidden = true; return }
      const [u, v] = back(a, b), h = heightAt(u, v), near = MARKS.filter(m => hypot(X(m[1]) - a, Y(m[2]) - 4 - b) < 12).sort((m, n) => hypot(X(m[1]) - a, Y(m[2]) - b) - hypot(X(n[1]) - a, Y(n[2]) - b))[0], thing = words || near && t.things[near[0]]
      if (near !== lamp) { lamp = near; lit = performance.now() - 200 } read.textContent = thing || fill(h >= HIGH ? t.land : h >= 0 ? t.dries : t.deep, { d: num(abs(h), h < -20 || h > HIGH ? 0 : 1) }); read.className = thing ? 'read thing' : 'read'
      const w = read.offsetWidth, l = read.offsetHeight; read.style.transform = `translate(${a + 16 + w < CW - F ? a + 14 : a - 10 - w}px,${b + 18 + l < CH - F - 42 ? b + 16 : b - 12 - l}px)`
      const m = (v, d) => { const n = floor(v / 60); return `${n}°${num(v - n * 60, 2).padStart(5, '0')}′${d}` }; $('.place').textContent = `${m(NORTH - v / MILE, 'N')}  ${m(WEST - u / LON, 'W')}`; $('.tick.x').style.transform = `translateX(${a}px)`; $('.tick.y').style.transform = `translateY(${b}px)`
    }

    // ---- The hand on the chart: draw, drop a mark, drag a point, or move the sheet; two fingers zoom
    let held = null; const fingers = new Map(), size = () => pad.getBoundingClientRect().width / pad.offsetWidth || 1
    /** From the screen to the stage, exactly, even when the window is scaled and turned in perspective: where the four corners of the stage are on the screen gives the way back (a square seen as a quadrilateral). */
    const corners = $$('.corner'), way = () => {
      const [[x0, y0], [x1, y1], [x2, y2], [x3, y3]] = corners.map(c => { const r = c.getBoundingClientRect(); return [r.left, r.top] }), ax = x1 - x2, ay = y1 - y2, bx = x3 - x2, by = y3 - y2, sx = x0 - x1 + x2 - x3, sy = y0 - y1 + y2 - y3, n = ax * by - bx * ay, g = (sx * by - bx * sy) / n, h = (ax * sy - sx * ay) / n
      return e => { const a = x1 - x0 + g * (x1 - e.clientX), b = x3 - x0 + h * (x3 - e.clientX), c = y1 - y0 + g * (y1 - e.clientY), d = y3 - y0 + h * (y3 - e.clientY), p = e.clientX - x0, q = e.clientY - y0, m = a * d - b * c; return [(p * d - b * q) / m * CW, (a * q - p * c) / m * CH] }
    }, where = e => way()(e)
    const start = (a, b) => { const [u, v] = back(a, b); if (!inside(a, b)) return; if (on.draw && tool === 'flag') held = { flag: [u, v] }; else if (on.draw) { held = { stroke: { colour: COLOURS.you[0], points: [[u, v]] } }; strokes.push(held.stroke); stale.ink = true; need() } else held = { pan: [a, b, view.x, view.y] } }
    const drag = (a, b) => { const [u, v] = back(a, b); if (held?.stroke) { const p = held.stroke.points, [c, d] = p[p.length - 1]; if (hypot(c - u, d - v) * view.z > 1.2) { p.push([u, v]); stale.ink = true; need() } } else if (held?.pan && roams()) { glide = null; taken = performance.now(); view.x = held.pan[2] - (a - held.pan[0]) / view.z; view.y = held.pan[3] - (b - held.pan[1]) / view.z; hold(); need() } else if (held?.knot !== undefined) moved(held.knot, u + held.off[0], v + held.off[1]) }
    const stop = () => { const h = held; held = null; el.classList.remove('dragging'); if (h?.stroke) { const s = h.stroke; did(() => strokes.splice(strokes.indexOf(s), 1), () => strokes.push(s)); const l = t.react.pen; if (s.points.length > 6) react('pen', {}, l[strokes.length % l.length]) } if (h?.knot !== undefined) settle(h.knot, h.from); if (h?.flag) mark(...h.flag) }
    pad.addEventListener('pointerdown', e => {
      if (e.button || e.target.closest('.mark')) return; const n = dots.indexOf(e.target.closest('.knot')); cross.hidden = true
      if (n >= 0) { const [u, v] = back(...where(e)), p = route[n]; held = { knot: n, from: { ...p }, off: [p.x - u, p.y - v] }; e.target.closest('.knot').focus({ preventScroll: true }) } else { fingers.set(e.pointerId, where(e)); if (fingers.size === 2) { if (held?.stroke) strokes.pop(); const [p, q] = [...fingers.values()]; held = { pinch: hypot(p[0] - q[0], p[1] - q[1]), z: view.z }; stale.ink = true } else start(...where(e)); pad.focus({ preventScroll: true }) }
      if (held && (held.knot !== undefined || held.pan && roams())) el.classList.add('dragging'); pad.setPointerCapture(e.pointerId); e.preventDefault()
    })
    pad.addEventListener('pointermove', e => {
      cross.hidden = true; if (fingers.has(e.pointerId)) fingers.set(e.pointerId, where(e)); if (held?.pinch) { const [p, q] = [...fingers.values()]; if (q) zoomTo(held.z * hypot(p[0] - q[0], p[1] - q[1]) / held.pinch, (p[0] + q[0]) / 2, (p[1] + q[1]) / 2); return }
      const n = dots.indexOf(e.target.closest?.('.knot')), over = n >= 0 ? n : held?.knot; if (held) { const to = way(), all = held.stroke && e.getCoalescedEvents?.() || []; for (const m of all.length ? all : [e]) drag(...to(m)) }
      e.target.closest?.('.mark') ? look() : look(...where(e), over >= 0 ? route[over].words : undefined)
    })
    for (const n of ['pointerup', 'pointercancel']) pad.addEventListener(n, e => { fingers.delete(e.pointerId); if (held?.pinch) { if (!fingers.size) held = null } else stop() }); pad.addEventListener('pointerleave', e => { if (!held && e.pointerType !== 'touch') look() })
    // the wheel zooms only when the hand is really on the chart, and gives the page back its scroll once the whole sheet is seen
    let moves = 0, scrolled = 0, wheeled = 0; pad.addEventListener('pointermove', () => { moves = performance.now() }); addEventListener('scroll', () => { scrolled = performance.now() }, { passive: true })
    pad.addEventListener('wheel', e => { const now = performance.now(), z = glide?.z ?? view.z, out = e.deltaY > 0; if (moves < scrolled && !e.ctrlKey) return; if (out && z <= least || !out && z >= 7) { if (now - wheeled < 260) e.preventDefault(); return } e.preventDefault(); wheeled = taken = now; const [a, b] = where(e); zoomTo(z * exp(-clamp(e.deltaY * (e.deltaMode ? 18 : 1) * (e.ctrlKey ? 4 : 1), -120, 120) * .0042), a, b) }, { passive: false })

    // ---- The keyboard: a cross for the hand, arrows for the points, one letter for each button
    let pin = [CW / 2, CH / 2]; const ARROWS = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }
    pad.addEventListener('keydown', e => {
      const d = ARROWS[e.key], n = dots.indexOf(e.target); if (e.target.closest('.mark')) return
      if (d && n >= 0) { e.preventDefault(); const p = { ...route[n] }, s = (e.shiftKey ? 12 : 2) / view.z; moved(n, p.x + d[0] * s, p.y + d[1] * s); settle(n, p); return look(X(route[n].x), Y(route[n].y), route[n].words) }
      if (n >= 0 && (e.key === 'PageDown' || e.key === 'PageUp')) { // to the next point, which comes into view if it is not
        e.preventDefault(); const p = route[(n + (e.key === 'PageDown' ? 1 : route.length - 1)) % route.length]; if (!inside(X(p.x), Y(p.y), -8)) { taken = performance.now(); view.x = p.x - wide0() / 2; view.y = p.y - tall0() / 2; hold(); paint() } return dots[route.indexOf(p)].focus({ preventScroll: true }) }
      if (e.target !== pad) return
      if (d) { e.preventDefault(); const s = e.shiftKey ? 32 : 6; if (cross.hidden && at) pin = [...at]; pin = [pin[0] + d[0] * s, pin[1] + d[1] * s]; const c = [clamp(pin[0], F + 1, CW - F - 1), clamp(pin[1], F + 1, CH - F - 1)]; if (roams()) { taken = performance.now(); view.x += (pin[0] - c[0]) / view.z; view.y += (pin[1] - c[1]) / view.z; hold() } pin = c; cross.hidden = false; drag(...pin); look(...pin) }
      if ((e.key === 'Enter' || e.key === ' ') && !e.repeat) { e.preventDefault(); if (cross.hidden) { cross.hidden = false; look(...pin) } if (held) stop(); else if (on.draw) { start(...pin); if (held?.flag) stop() } }
    })
    pad.addEventListener('focusin', e => { const n = dots.indexOf(e.target); if (n >= 0) dots.forEach((b, i) => { b.tabIndex = i === n ? 0 : -1 }); if (n >= 0 && !held && e.target.matches(':focus-visible')) look(X(route[n].x), Y(route[n].y), route[n].words) }); pad.addEventListener('focusout', () => { if (held?.stroke && !fingers.size) stop(); cross.hidden = true; if (!fingers.size) look() })
    const KEYS = { m: 'mic', c: 'cam', s: 'share', d: 'draw', h: 'hand', t: 'log', p: 'pen', f: 'flag', '+': 'more', '=': 'more', '-': 'less', 0: 'whole' }
    el.addEventListener('keydown', e => {
      if (e.target.matches('input')) return; const bar = e.target.closest('[role=toolbar]'), next = { ArrowLeft: -1, ArrowRight: 1, Home: -9, End: 9 }[e.key]
      if (bar && next) { e.preventDefault(); const l = [...bar.querySelectorAll('button')]; return l[clamp(l.indexOf(e.target) + next, 0, l.length - 1)].focus() }
      const z = (e.metaKey || e.ctrlKey) && { z: e.shiftKey ? 'redo' : 'undo', y: 'redo' }[e.key.toLowerCase()]; if (z && !away) { e.preventDefault(); return act(z) }
      if (e.metaKey || e.ctrlKey || e.altKey || away) return; if (e.key === 'Escape') { if (!$('.log').hidden) act('log'); else if (on.draw) act('draw'); else return; return e.preventDefault() } // the page sees that this key is taken const a = KEYS[e.key.toLowerCase()]; if (a) { e.preventDefault(); if ((a === 'pen' || a === 'flag') && !on.draw) act('draw'); act(a) }
    })

    // ---- The buttons
    const show = () => {
      for (const n of ['mic', 'cam', 'share', 'draw', 'hand']) { const b = $(`header [data-do=${n}]`), s = t[n][+on[n]]; b.classList.toggle('on', on[n]); b.setAttribute('aria-pressed', on[n]); b.dataset.tip = s; b.setAttribute('aria-label', s); if (n === 'mic' || n === 'cam') b.innerHTML = icon(n, !on[n]) } $('[data-do=share] span').textContent = t.shared[+on.share]
      el.classList.toggle('alone', !on.share); el.classList.toggle('drawing', on.draw && on.share); $('.pens').hidden = !on.draw || !on.share; able('header [data-do=draw]', on.share); for (const n of ['pen', 'flag']) { $(`.pens [data-do=${n}]`).classList.toggle('on', tool === n); $(`.pens [data-do=${n}]`).setAttribute('aria-pressed', tool === n) }
      const y = $('.people .you'); y.querySelector('canvas').hidden = !on.cam; y.querySelector('.face').style.display = on.cam ? 'none' : ''; y.querySelector('.hand').hidden = !on.hand; sound('you', on.mic); pond(1e9); measure(); stale.dom = true; need()
    }
    const only = b => { for (const o of b.closest('[role=toolbar]').querySelectorAll('button')) o.tabIndex = o === b ? 0 : -1 } // a bar is one stop of the Tab key: the arrows go from button to button
    const act = what => {
      if (what in on) { if (what === 'draw' && !on.share) return; on[what] = !on[what]; if (what === 'mic' && on.mic) react('mic'); if (what === 'cam' && on.cam) react('cam'); if (what === 'hand' && on.hand) on.mic ? react('hand') : react('muted'); if (what === 'share') { if (!on.share) on.draw = false; react(on.share ? 'found' : 'lost') } return show() }
      if (what === 'pen' || what === 'flag') { tool = what; return show() } if (what === 'undo') return step(done, undone, 'undo'); if (what === 'redo') return step(undone, done, 'redo')
      if (what === 'more' || what === 'less') return zoomTo((glide?.z ?? view.z) * (what === 'more' ? 1.6 : 1 / 1.6)); if (what === 'whole') return zoomTo(least)
      if (what === 'log') { const s = $('.log'), b = $('[data-do=log]'); s.hidden = !s.hidden; b.classList.toggle('on', !s.hidden); b.setAttribute('aria-expanded', !s.hidden); b.dataset.tip = t.log[+!s.hidden]; if (!s.hidden) s.scrollTop = 1e6; stale.dom = true; return need() }
      if (what === 'leave') { away = true; el.classList.add('left'); const c = $('.gone canvas'), x = c.getContext('2d'); c.width = 684; c.height = round(684 * CH / CW); for (const s of ['.sheet', '.ink']) x.drawImage($(s), 0, 0, c.width, c.height)
        x.scale(c.width / CW, c.height / CH); x.font = '600 11px Inter'; x.lineWidth = 1.9; x.strokeStyle = COLOURS.you[0]; for (const m of marks) { const a = X(m.x), b = Y(m.y), s = m.el.querySelector('span').textContent; if (!inside(a, b)) continue; x.save(); x.translate(a - 5, b - 16); x.stroke(new Path2D(ICONS.flag)); x.fillStyle = COLOURS.you[0]; x.fillRect(21, 0, x.measureText(s).width + 10, 16); x.fillStyle = '#fff'; x.fillText(s, 26, 12); x.restore() }
        const own = strokes.filter(s => s.colour === COLOURS.you[0]).length; $('.gone dl').innerHTML = [`${num(total())} ${t.miles}`, route.length, own, marks.length].map((v, i) => v || i < 2 ? `<div><dt>${t.recap[i]}</dt><dd>${v}</dd></div>` : '').join(''); $('.gone').hidden = false; tip(); $('.gone button').focus({ preventScroll: true }); for (const p of ORDER) voice(p, 0); stale.dom = true; return need() }
      if (what === 'back') { away = false; el.classList.remove('left'); $('.gone').hidden = true; $('header [data-do=mic]').focus({ preventScroll: true }); line = null; react('again'); return show() }
    }
    el.addEventListener('click', e => { const b = e.target.closest('[data-do]'); if (b && b.getAttribute('aria-disabled') !== 'true') act(b.dataset.do) })
    let wait = 0; const tip = b => { clearTimeout(wait); const s = $('.tip'); if (!b?.dataset.tip) { s.hidden = true; return } wait = setTimeout(() => { s.innerHTML = '<span></span><b></b>'; s.firstChild.textContent = b.dataset.tip; s.lastChild.textContent = b.dataset.key || ''; s.lastChild.hidden = !b.dataset.key; s.hidden = false; let x = 0, y = 0; for (let n = b; n && n !== el; n = n.offsetParent) { x += n.offsetLeft; y += n.offsetTop } const w = s.offsetWidth, below = y < el.offsetHeight / 2; s.style.transform = `translate(${round(clamp(x + b.offsetWidth / 2 - w / 2, 6, el.offsetWidth - 6 - w))}px,${below ? y + b.offsetHeight + 7 : y - s.offsetHeight - 7}px)` }, 420) }
    el.addEventListener('pointerover', e => { if (e.pointerType !== 'touch') tip(e.target.closest('[data-tip]')) }); el.addEventListener('pointerleave', () => tip()); el.addEventListener('focusin', e => { if (e.target.matches('[role=toolbar] button')) only(e.target); tip(e.target.matches(':focus-visible') ? e.target.closest('[data-tip]') : null) }); el.addEventListener('pointerdown', () => tip())

    // ---- Your camera: it looks at the pond, in the poor light of the night
    const film = $('.you canvas').getContext('2d'), grain = document.createElement('canvas'); let shot = 0
    const pond = now => {
      const x = film, c = x.canvas, s = performance.now() / 1000, H = 196, W = round(H * c.offsetWidth / c.offsetHeight) || 256, moon = W * .7; if (!on.cam || now - shot < 80) return; shot = now === 1e9 ? 0 : now
      if (!grain.width || grain.width !== 128) { grain.width = grain.height = 128; const g = grain.getContext('2d'); for (let i = 0; i < 5000; i++) { g.fillStyle = i % 2 ? 'rgba(214,236,232,.06)' : 'rgba(0,8,10,.12)'; g.fillRect(floor(Math.random() * 128), floor(Math.random() * 128), 1, 1) } } if (c.width !== W) { c.width = W; c.height = H }
      const sky = x.createLinearGradient(0, 0, 0, 92); sky.addColorStop(0, '#0B1E26'); sky.addColorStop(1, '#2A4A50'); x.fillStyle = sky; x.fillRect(0, 0, W, 92); const water = x.createLinearGradient(0, 88, 0, H); water.addColorStop(0, '#24444A'); water.addColorStop(1, '#0A171C'); x.fillStyle = water; x.fillRect(0, 88, W, 108)
      const halo = x.createRadialGradient(moon, 40, 3, moon, 40, 70); halo.addColorStop(0, 'rgba(238,240,214,.8)'); halo.addColorStop(.14, 'rgba(238,240,214,.28)'); halo.addColorStop(.45, 'rgba(238,240,214,.08)'); halo.addColorStop(1, 'rgba(238,240,214,0)'); x.fillStyle = halo; x.fillRect(moon - 72, 0, 144, 92); x.fillStyle = '#F1F0D8'; x.beginPath(); x.arc(moon, 40, 8.5, 0, 7); x.fill()
      x.fillStyle = '#081418'; x.beginPath(); x.moveTo(0, 92); for (let i = 0; i * 8 <= W + 8; i++) x.lineTo(i * 8, 80 - 7 * noise(i * .42, 2) - 4 * noise(i * 1.3, 5)); x.lineTo(W, 92); x.fill()
      for (let i = 0; i < 120; i++) { const q = (i / 120) ** 1.7, a = .42 - q * .22 + .8 * noise(i * 3.7, s * 1.5), w = 2 + q * 8 + 4 * noise(i * .9, 7), at = moon + noise(i * 1.9, s * .5 + 9) * (9 + q * 44); if (a > .04) { x.fillStyle = `rgba(236,238,214,${min(.85, a).toFixed(2)})`; x.fillRect(at - w, 94 + q * 100, w * 2, .8 + q) } } // the path of the moon on the water
      x.strokeStyle = '#040B0D'; x.lineCap = 'round'; for (let i = 0; i < 11; i++) { const b = W * (.02 + i * .043) + 7 * noise(i, 9), tall = 92 + 46 * noise(i * .9, 4), sway = 5 * sin(s * .9 + i * .7) + 9 * noise(i, 1); x.lineWidth = 2.2; x.beginPath(); x.moveTo(b, H + 2); x.quadraticCurveTo(b, H + 2 - tall * .6, b + sway, H + 2 - tall); x.stroke(); if (i % 3 !== 1) { x.lineWidth = 6; x.beginPath(); x.moveTo(b + sway * .92, H + 2 - tall * .97); x.lineTo(b + sway * .7, H + 2 - tall * .8); x.stroke() } }
      const [a, b] = [0, 0].map(() => floor(Math.random() * 128)); for (let i = -a; i < W; i += 128) for (let j = -b; j < H; j += 128) x.drawImage(grain, i, j); stale.dom = true
    }

    // ---- Painting: only what has changed, then the water is told
    const fit = again => { const want = clamp(ceil((devicePixelRatio || 1) * size() - .15), 2, 3); if (want === k && !again) return; k = want; for (const x of [sheet, ink]) { x.canvas.width = CW * k; x.canvas.height = CH * k } stale.sheet = true }
    const place = () => {
      for (const [w, h] of Object.entries(hands)) { const a = X(h.x), b = Y(h.y), out = !inside(a, b), e = h.el; e.classList.toggle('out', out); e.style.transform = `translate(${clamp(a, F + 2, CW - F - (w === 'nour' ? 42 : 48)).toFixed(1)}px,${clamp(b, F + 2, CH - F - (out ? 54 : 22)).toFixed(1)}px)` }
      dots.forEach((d, i) => { const a = X(route[i].x), b = Y(route[i].y); d.hidden = !inside(a, b, 4); d.style.transform = `translate(${a.toFixed(1)}px,${b.toFixed(1)}px)` }); for (const m of marks) { const a = X(m.x), b = Y(m.y); m.el.hidden = !inside(a, b, 2); m.el.classList.toggle('left', a > CW - 190); m.el.style.transform = `translate(${a.toFixed(1)}px,${b.toFixed(1)}px)` }
      if (!cross.hidden) cross.style.transform = `translate(${pin[0]}px,${pin[1]}px)`
      if (lamp) { const r = MARKS.find(m => m === lamp)[4]; if (r) { const s = (performance.now() - lit) / 1000 % r[0]; beam.hidden = !r.slice(1).some(f => s >= f + .2 && s < f + .55); beam.style.transform = `translate(${X(lamp[1])}px,${Y(lamp[2])}px)`; beam.className = `beam ${lamp[0]}` } else beam.hidden = true }
    }
    /** The view takes the size that the layout leaves it: the whole sheet on a desk, a part of it on a phone. */
    const measure = () => {
      const s = $('.stage'), w = s.offsetWidth, h = s.offsetHeight; if (!w || w === CW && h === CH && view.left) return; const whole = view.z <= least * 1.001; CW = view.w = w; CH = view.h = h; least = max(1, (CW - 2 * F) / W0, (CH - 2 * F) / H0)
      if (whole || view.z < least) view.z = least; glide = null; pin = [CW / 2, CH / 2]; view.left = 32 + $('.zoom').offsetWidth; hold(); fit(true); stale.ink = stale.dom = true; need()
    }
    /** When the view shows only a part of the sheet, it goes along with whoever draws or points, unless the visitor has just moved it. */
    const follow = dt => {
      if (held || performance.now() - taken < 9000 || !roams()) return; const h = [hands.basile, hands.nour].find(h => h.todo.some(g => !g.idle && (g.to || g.round))); if (!h) return
      const x = clamp(h.x - wide0() / 2, 0, max(0, W0 - wide0())), y = clamp(h.y - tall0() / 2, 0, max(0, H0 - tall0())); if (hypot(x - view.x, y - view.y) < 1) return; const e = 1 - exp(-dt * 2.2); view.x = mix(view.x, x, e); view.y = mix(view.y, y, e); hold()
    }
    const paint = () => {
      if (on.share && !away) { if (ready && stale.sheet) { drawSheet(sheet, view, t, k); $('.scale').textContent = `1:${String(round(30000 / view.z / 500) * 500).replace(/(\d)(\d{3})$/, '$1\u00a0$2')}`; able('[data-do=less]', view.z > least); able('[data-do=more]', view.z < 7); pad.classList.toggle('near', roams()) } if (ready && (stale.sheet || stale.ink)) drawInk(); if (stale.sheet || stale.dom || lamp) place() }
      if (stale.sheet || stale.ink || stale.dom) changed(); stale = { sheet: false, ink: false, dom: false }
    }
    let awake = false, nap = 0, once = 0, second = 0; const need = () => { if (awake) wake(); else if (!once) once = requestAnimationFrame(() => { once = 0; paint() }) }, wake = () => { if (!raf) { clearTimeout(nap); raf = requestAnimationFrame(frame) } }
    const frame = now => {
      const real = min(1, (now - last) / 1000), dt = min(.05, real); raf = 0; last = now; if (!away) { talk(real); if (on.share) { for (const h of Object.values(hands)) gesture(h, dt, real); follow(dt) } pond(now) } if (glide) slide(dt)
      const s = clock(); if (s !== second) { second = s; $('header time').textContent = time(s); stale.dom = true; fit() } paint()
      if (!awake) return; if (glide || lamp || !away && (line || on.cam || on.mic || loud > .01 || on.share && Object.values(hands).some(h => h.todo.length))) wake(); else nap = setTimeout(wake, 200) // nobody moves nor speaks: five looks a second are enough
    }

    // ---- The start: a call that has been going on for twenty-four minutes
    $('[data-do=log]').setAttribute('aria-expanded', false); for (const b of $$('[role=toolbar]')) only(b.querySelector('button')); for (const l of t.before) note(...l); $('.log').scrollTop = 1e6; knots(); sum(); show(); arrows(); for (const w of ORDER) { sound(w, live[w]); voice(w, 0) } const l = t.before[t.before.length - 1]; $('footer .said').className = `said ${l[1]}`; $('.said b').textContent = NAME[l[1]]; $('.said p').textContent = l[2]
    if (calm) { for (const [x, y] of planned) route.push({ x, y }); closed = true; hands.basile.x = 172; hands.basile.y = 292; strokes.push({ colour: COLOURS.nour[0], points: Array.from({ length: 60 }, (_, i) => { const a = -2.2 + i / 59 * 7, r = 1 + .06 * noise(a * .7, 287) + .05 * i / 59; return [287 + cos(a) * 21 * r, 88 + sin(a) * 19 * r] }) }); knots(); sum(); speak(['nour', S[8]]) } else queue.push(...scene)
    measure(); fit(); place(); need() // the chart follows as soon as it is prepared and its fonts are there; a slow font does not hold it back more than half a second
    const fonts = Promise.allSettled(['italic 10px Fira', '10px Fira', '500 10px Fira', '10px News', '500 10px News'].map(f => document.fonts?.load(f))), draw = () => { ready = true; el.classList.add('ready'); measured.clear(); stale.sheet = true; need() }
    Promise.all([prepare(), Promise.race([fonts, new Promise(r => setTimeout(r, 500))])]).then(() => { draw(); fonts.then(draw) })
    const api = { pause() { awake = false; cancelAnimationFrame(raf); clearTimeout(nap); raf = 0 }, resume() { if (!awake && !calm) { awake = true; last = performance.now(); wake() } }, /** The page has changed the layout or the size. */ shape() { measure(); if (el.classList.contains('small') && on.draw) act('draw'); pond(1e9); stale.dom = true; need() } }; api.resume(); return api
  },
}
