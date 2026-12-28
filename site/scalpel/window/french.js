// The French of the figures and of the sample report, in the page's copy of Scalpel only. The tool writes its report in English; here the
// sentences of this one invented recording are put in French as they come on the screen. Names of files, zones and threads stay as they are.
const UNITS = [[/(\d)\.(\d+)(?=\s?(?:M[Bo]|K[Bo]|G[Bo]|ms|µs|s\b|%|à |$))/g, '$1,$2'], [/\bMB\b/g, 'Mo'], [/\bKB\b/g, 'Ko'], [/\bGB\b/g, 'Go'], [/(\d)%/g, '$1\u00a0%'], [/(\d) %/g, '$1\u00a0%'], [/\bB\/s/g, 'o/s']]
const WHOLE = {
  'Summary': 'Résumé', 'Frames': 'Images', 'Frame': 'Image', 'Zones': 'Zones', 'Zone': 'Zone', 'Thread': 'Fil', 'Length': 'Durée', 'Own time': 'Temps propre', 'At': 'À', 'Times': 'Fois', 'Share': 'Part', 'Longest': 'La plus longue', 'Allocated': 'Alloué', 'Total': 'Total', 'Mean': 'Moyenne', 'Worst': 'Pire', 'Source': 'Source', 'Memory': 'Mémoire', 'Level': 'Niveau', 'Message': 'Message', 'First': 'Première', 'Last': 'Dernière', 'What': 'Quoi', 'marker': 'repère', 'warning': 'alerte', 'error': 'erreur', 'slow frame': 'image lente',
  'Time line': 'Ligne de temps', 'The slowest frames': 'Les images les plus lentes', 'What ran in it (own time)': 'Ce qui a tourné (temps propre)', 'Markers and logs in it': 'Repères et journaux', 'The longest zones': 'Les zones les plus longues', 'Where the time goes (own time by name)': 'Où passe le temps (temps propre, par nom)', 'Statistics by zone': 'Statistiques par zone', 'The most repeated zones': 'Les zones les plus répétées', 'Each, on average': 'Chacune, en moyenne', 'Errors and warnings': 'Erreurs et alertes', 'Messages, the errors first, then the most repeated': 'Les messages\u00a0: les erreurs d’abord, puis les plus répétés', 'What happened, in order': 'Ce qui s’est passé, dans l’ordre', 'The black box\'s own summary': 'Le résumé de la boîte noire', 'The logs and the trace are on one clock: a log line names the zone and the frame it fell in.': 'Les journaux et la trace ont la même horloge\u00a0: une ligne de journal nomme la zone et l’image où elle tombe.', 'logs, black box summary, trace': 'journaux, résumé de la boîte noire, trace', 'Team Chat — slow frame': 'Team Chat, une image lente',
  'draw the page': 'dessiner la page', 'run scripts': 'exécuter les scripts', 'place the pictures': 'placer les images', 'decode a picture': 'décoder une image', 'pictures': 'images', 'decode petal-cover.jpg': 'décoder petal-cover.jpg',
}
const PHRASES = [
  [/^Team Chat\. The black box wrote this report because of: slow frame — frame of ([\d.,]+ ms) \(threshold (\d+ ms)\)\.$/, 'Team Chat. La boîte noire a écrit ce rapport à cause d’une image lente\u00a0: $1, pour une limite de $2.'],
  [/^What was recorded covers ([\d.,]+ s), from ([\d:.]+) to ([\d:.]+), on ([\d-]+)\.$/, 'L’enregistrement couvre $1, de $2 à $3, le $4.'],
  [/^The black box keeps the last ([\d.,]+ s); its buffer ends at (.+)\.$/, 'La boîte noire garde les dernières $1\u00a0; sa mémoire s’arrête au $2.'],
  [/^(\d+) frames: median ([\d.,]+ ms), 95\s%? ?under ([\d.,]+ ms), longest ([\d.,]+ ms) at ([\d:.]+)\.$/, '$1 images\u00a0: médiane $2, 95\u00a0% sous $3, la plus longue $4 à $5.'],
  [/^1 frame is slow: ([\d.,]+ ms) or more \(the black box's threshold\)\.$/, 'Une image est lente\u00a0: $1 ou plus, la limite de la boîte noire.'],
  [/^(\d+) zones under (\d+) names, ([\d.,]+ ms) of own time together\.$/, '$1 zones sous $2 noms, $3 de temps propre en tout.'],
  [/^private_mb goes from ([\d.,]+) M[Bo] to ([\d.,]+) M[Bo] \((\+[\d.,]+) M[Bo]\), highest ([\d.,]+) M[Bo] at ([\d:.]+)\.$/, 'private_mb passe de $1 à $2\u00a0Mo ($3\u00a0Mo), au plus haut $4\u00a0Mo à $5.'],
  [/^1 error and (\d+) warnings in (\d+) log lines, (\d+) different messages\.$/, '1 erreur et $1 alertes dans $2 lignes de journal, $3 messages différents.'],
  [/^Machine: (\d+) threads, (\d+) G[Bo]$/, 'Machine\u00a0: $1 fils, $2\u00a0Go'], [/^(\d+) zones on (\d+) threads, 1 marker, (\d+) counter values\.$/, '$1 zones sur $2 fils, 1 repère, $3 valeurs de compteurs.'],
  [/^… (\d+) shorter frames are not listed$/, '… $1 images plus courtes ne sont pas listées'], [/^↑ (.+) at ([\d:.]+)$/, '↑ $1 à $2'],
  [/^The (\d+) slowest frames \(what took the time, in self time\)$/, 'Les $1 images les plus lentes (ce qui a pris le temps, en temps propre)'], [/^Where the time goes \((\d+ s), self time by phase, every thread\)$/, 'Où passe le temps ($1, temps propre par phase, tous les fils)'], [/^Errors and warnings \(1 error, (\d+) warnings\)$/, 'Erreurs et alertes (1 erreur, $1 alertes)'],
  [/^a frame of (\d+ ms): '(.+)' took (\d+ ms)$/, 'une image de $1\u00a0: «\u00a0$2\u00a0» a pris $3'],
]
const PIECES = [
  [/the search service did not answer in (\d+) ms/g, 'la recherche n’a pas répondu en $1 ms'], [/(\d+) pictures of a closed window are still held/g, '$1 images d’une fenêtre fermée sont encore gardées'], [/petal-cover\.jpg is (\d+) x (\d+) and is drawn at (\d+) x (\d+)/g, 'petal-cover.jpg fait $1 × $2 et se dessine en $3 × $4'], [/photos opened: (\d+) pictures/g, 'photos ouvertes\u00a0: $1 images'],
  [/ — during '(.+?)', in a frame of ([\d.,]+ ms)/g, ', pendant «\u00a0$1\u00a0», dans une image de $2'], [/\bwarning: /g, 'alerte\u00a0: '], [/ allocated\b/g, ' alloués'], [/draw the page/g, 'dessiner la page'], [/run scripts/g, 'exécuter les scripts'], [/place the pictures/g, 'placer les images'], [/decode a picture/g, 'décoder une image'], [/decode petal/g, 'décoder petal'], [/^draw: /, 'dessin\u00a0: '], [/^layout: /, 'mise en page\u00a0: '], [/^picture: /, 'image\u00a0: '],
]
function french(s) {
  const text = s.trim(); if (!text) return s
  let t = WHOLE[text]
  if (t === undefined) { t = text; for (const [a, b] of PHRASES) if (a.test(t)) { t = t.replace(a, b); break } for (const [a, b] of PIECES) t = t.replace(a, b); for (const [a, b] of UNITS) t = t.replace(a, b) }
  return t === text ? s : s.replace(text, () => t)
}
const put = n => { if (n.parentElement?.closest('script,style,template,textarea')) return; const t = french(n.data); if (t !== n.data) n.data = t }
const all = root => { if (root.nodeType === 3) return put(root); const walk = document.createTreeWalker(root, NodeFilter.SHOW_TEXT); while (walk.nextNode()) put(walk.currentNode) }

/** `lang()` says the language of the window now: its own menu can change it. */
export function watch(lang) {
  new MutationObserver(l => { if (lang() !== 'fr') return; for (const m of l) if (m.type === 'characterData') put(m.target); else for (const n of m.addedNodes) if (n.nodeType === 1 || n.nodeType === 3) all(n) }).observe(document.body, { childList: true, characterData: true, subtree: true })
}
