// What can be asked here. Three requests are ready; what is typed is read with a small list of words, and when nothing
// matches the section says so. An answer is a list of pieces: who proposes it, its title, its operations on the files.
import { perform, performAll, setting, tokens, elementOf, wordsOf, textsOf, drawn, contrast, colours, ratio } from './project.js'

const { max, min, round, abs } = Math
const set = (style, name, value, at = '') => ({ kind: 'style', style, at, name, value }), theme = (name, value) => set('tokens', name, value)
const say = (files, style, value) => ({ kind: 'text', line: elementOf(files, style).line, value })
const piece = (who, title, ops, more = {}) => ({ who, title, ops, on: [...new Set(ops.map(o => o.style ?? more.style))], ...more })

// ---- The three requests. What a piece would not change is left out, so that asking twice tells no lie.
const LEAD = 'We mill one tonne of wheat a week and sell what comes out of the oven.'
export const PREPARED = [
  { id: 'simpler', words: { en: 'Simpler at the top, and a softer button', fr: 'Plus simple en haut, et un bouton plus doux' }, pieces: files => [
    piece('words', { en: 'Shorter title', fr: 'Titre plus court' }, [say(files, 'title', 'Bread on Wednesday.')], { style: 'title' }),
    ...(wordsOf(files, 'lead') === LEAD ? [piece('words', { en: 'Sentence cut in two', fr: 'Phrase coupée en deux' }, [say(files, 'lead', LEAD.replace(' and', '. We'))], { style: 'lead' })] : []),
    piece('layout', { en: 'Rounder button', fr: 'Bouton plus rond' }, [set('action', 'radius', '14px')]),
  ] },
  { id: 'evening', words: { en: 'Colours for the evening', fr: 'Des couleurs pour le soir' }, pieces: () => [
    piece('contrast', { en: 'Evening theme', fr: 'Thème pour le soir' }, [theme('paper', '#17140f'), theme('ink', '#f1e9d8'), theme('dim', '#b5aa95'), theme('wheat', '#eebb3f'), theme('flour', '#241f17')], { on: ['page'] }),
    piece('contrast', { en: 'Dark text on the yellow', fr: 'Texte sombre sur le jaune' }, [set('hero', 'color', 'paper')], { reads: 'title' }),
    piece('layout', { en: 'Button and footer stay dark', fr: 'Bouton et pied sombres' }, [set('action', 'background', 'paper'), set('action', 'color', 'ink'), set('foot', 'background', 'flour'), set('foot', 'color', 'dim')]),
  ] },
  { id: 'thumb', phone: true, words: { en: 'Easier with a thumb', fr: 'Plus facile avec le pouce' }, pieces: () => [
    piece('layout', { en: 'Button as wide as the screen', fr: 'Bouton aussi large que l’écran' }, [set('action', 'padding', '17px 20px', '@mobile'), set('action', 'align-self', 'stretch', '@mobile'), set('action', 'text-align', 'center', '@mobile')]),
    piece('layout', { en: 'Wheel gone, the bread moves up', fr: 'Roue retirée, le pain remonte' }, [set('wheel', 'display', 'none', '@mobile')]),
    piece('contrast', { en: 'Darker details', fr: 'Détails plus foncés' }, [set('detail', 'color', 'ink', '@mobile')], { reads: 'detail' }),
  ] },
]
/** The pieces that would really change something, each with only the operations that do. */
export const useful = (files, pieces) => pieces.map(p => ({ ...p, ops: p.ops.filter(o => perform(files, o) !== files) })).filter(p => p.ops.length)

// ---- What is typed. The things of the page, by the words people use for them; in French, m, f, mp or fp for the agreement.
const THINGS = [
  ['title', 'Title', 'Titre', 'm', 'title|headline|heading one|gros titre|titre'],
  ['lead', 'Sentence', 'Phrase', 'f', 'sentence|lead|paragraph|introduction|intro|phrase|paragraphe'],
  ['action', 'Button', 'Bouton', 'm', 'button|cta|bouton'],
  ['wheel', 'Wheel', 'Roue', 'f', 'mill wheel|wheel|drawing|picture|image|illustration|roue du moulin|roue|dessin'],
  ['hero', 'Band', 'Bandeau', 'm', 'yellow (?:band|part|block|banner)|band|banner|hero|bandeau jaune|(?:bloc|partie) jaune|bandeau|banniere|bande'],
  ['heading', 'Subtitle', 'Sous-titre', 'm', "this week's bread|subtitle|subheading|list title|title of the (?:list|table)|sous titre|intertitre|titre (?:de la liste|du tableau)"],
  ['row', 'Lines', 'Lignes', 'fp', 'rows?|lines|breads?|lignes?|pains?'],
  ['list', 'List', 'Liste', 'f', 'list|table|liste|tableau'],
  ['price', 'Prices', 'Prix', 'mp', 'prices?|prix|tarifs?'],
  ['detail', 'Details', 'Détails', 'mp', 'details?|ingredients?|small (?:print|text)|petits? textes?'],
  ['number', 'Figures', 'Chiffres', 'mp', 'figures?|numbers?|statistics|stats|chiffres?|nombres?'],
  ['figures', 'Beige band', 'Bandeau beige', 'm', 'beige (?:band|part|block)|(?:bandeau|bloc|partie) beige'],
  ['menu', 'Links', 'Liens', 'mp', 'links?|menu|navigation|liens?'],
  ['brand', 'Name', 'Nom', 'm', 'alder mill|name|brand|logo|nom|marque'],
  ['foot', 'Footer', 'Pied de page', 'm', 'foot(?:er)?(?: of the page)?|bottom|address|pied(?: de page)?|bas|adresse'],
  ['page', 'Page', 'Page', 'f', 'whole page|page|site|background|everything|everywhere|texts?|letters?|fonts?|typeface|fond|tout|partout|textes?|lettres?|polices?'], // named with something else, it is only where that thing is
]
const ALSO = { top: ['Top', 'Haut'], words: ['Words', 'Textes'], weight: ['Weights', 'Poids'], figure: ['Figure', 'Chiffre'] }
const GROUND = new Set(['action', 'hero', 'figures', 'foot', 'list', 'row']), LETTERS = s => s === 'action' || !GROUND.has(s) && s !== 'wheel' // what has a ground of its own, what is made of letters
const SHORT = { title: 'Bread on Wednesday.', lead: 'We mill our own wheat and bake it.', action: 'Order', heading: 'This week' }
const COLOURS = [['#2f6b4a', 'green', 'vert|verte|verts|vertes'], ['#24557f', 'blue', 'bleu|bleue|bleus|bleues'], ['#a8362a', 'red', 'rouge|rouge|rouges|rouges'], ['#f0a9b9', 'pink', 'rose|rose|roses|roses'], ['#d9752b', 'orange', 'orange|orange|orange|orange'], ['#5d4a86', 'purple', 'violet|violette|violets|violettes'], ['#6b4a32', 'brown', 'brun|brune|bruns|brunes'], ['wheat', 'yellow', 'jaune|jaune|jaunes|jaunes'], ['ink', 'black', 'noir|noire|noirs|noires'], ['paper', 'white', 'blanc|blanche|blancs|blanches'], ['flour', 'beige', 'beige|beige|beiges|beiges']]

const unit = v => v ? `${v}px` : '0', times = (v, k) => v.split(' ').map(x => /^[\d.]+(px)?$/.test(x) ? unit(round(parseFloat(x) * k)) : x).join(' ')
/** A size made larger or smaller wherever it is set: for every device, and for phones when they have their own. */
const scaled = (files, style, name, k, first) => ['', '@mobile'].flatMap(at => { const v = setting(files, style, name, false, at) ?? (at ? undefined : first); return v === undefined ? [] : [set(style, name, times(v, k), at)] })
const channels = hex => [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16)), hexOf = v => '#' + v.map(x => round(x).toString(16).padStart(2, '0')).join('')
const blend = (hex, k) => hexOf(channels(hex).map(v => v * (1 - abs(k)) + (k > 0 ? 255 : 0) * abs(k))), mixed = (files, style, name, k) => blend(colours(files, style)[name === 'background' ? 'ground' : 'text'], k)
/** The wheel is a drawing: its colour is written in home.fletx, on its strokes and on its hub. */
const drawing = (files, to) => drawn(files).list.flatMap(e => Object.entries(e.attrs).filter(([k, v]) => /^(?:stroke|fill)$/.test(k) && v[0] === '#').map(([name, v]) => ({ kind: 'attribute', line: e.line, name, value: to(v) })))
const styles = files => [...new Set(drawn(files).list.map(e => e.style).filter(Boolean))], everywhere = (files, name, k, first) => styles(files).flatMap(s => scaled(files, s, name, k, s === 'page' ? first : undefined)) // for the whole page: each size that is set, and the one the rest inherits
const sizeOf = (files, style) => { for (let e = elementOf(files, style); e; e = e.up) { const v = e.style && setting(files, e.style, 'font-size'); if (v) return v } return '18px' }
const within = (files, style) => styles(files).filter(s => { for (let e = elementOf(files, s).up; e; e = e.up) if (e.style === style) return true; return false })
const sized = k => (f, s, text) => s === 'page' ? everywhere(f, 'font-size', k, '18px') : text ? [...scaled(f, s, 'font-size', k, sizeOf(f, s)), ...within(f, s).flatMap(x => scaled(f, x, 'font-size', k))] : s === 'wheel' ? [...scaled(f, s, 'width', k), ...scaled(f, s, 'height', k)] : s === 'action' ? [...scaled(f, s, 'font-size', k, sizeOf(f, s)), ...scaled(f, s, 'padding', k)] : GROUND.has(s) ? scaled(f, s, 'padding', k) : scaled(f, s, 'font-size', k, sizeOf(f, s))
const roomy = k => (f, s) => s === 'page' ? everywhere(f, 'padding', k) : s === 'menu' ? scaled(f, s, 'gap', k) : setting(f, s, 'padding') ? scaled(f, s, 'padding', k) : s === 'title' || s === 'lead' ? scaled(f, 'lead', 'margin', k) : []
const shade = k => (f, s) => s === 'page' ? [] : s === 'wheel' ? drawing(f, v => blend(v, k)) : GROUND.has(s) ? [set(s, 'background', mixed(f, s, 'background', k))] : [set(s, 'color', k < 0 && s === 'detail' ? 'ink' : mixed(f, s, 'color', k))]
const letters = (name, value) => (f, s) => LETTERS(s) ? [set(s, name, value)] : []
const COLUMN = new Set(['title', 'lead', 'action', 'hero']), column = (align, text) => [set('words', 'align', align), set('words', 'text-align', text)] // the words of the band stand in one column
const centred = (f, s) => COLUMN.has(s) ? column('center', 'center') : s === 'page' ? [...column('center', 'center'), set(s, 'text-align', 'center')] : s === 'wheel' ? [] : [set(s === 'number' ? 'figures' : s, 'text-align', 'center')]
const aside = (order, align, text) => (f, s) => s === 'wheel' ? [set(s, 'order', order)] : COLUMN.has(s) ? column(align, text) : []
/** The grey that gives as much light: a page in black and white keeps the contrast of each of its texts. */
const grey = hex => { const l = (ratio(hex, '#000000') - 1) * .05, v = 255 * (l <= .0031308 ? 12.92 * l : 1.055 * l ** (1 / 2.4) - .055); return hexOf([v, v, v]) }
const vivid = v => /^#[0-9a-f]{6}$/i.test(v ?? '') && max(...channels(v)) - min(...channels(v)) > 14
const colourless = files => [...Object.entries(tokens(files)).filter(([, v]) => vivid(v)).map(([k, v]) => theme(k, grey(v))), ...styles(files).flatMap(s => ['background', 'color'].flatMap(name => ['', '@desktop', '@mobile'].flatMap(at => { const v = setting(files, s, name, false, at); return vivid(v) ? [set(s, name, grey(v), at)] : [] }))), ...drawing(files, v => vivid(v) ? grey(v) : v)]
const DAY = [theme('paper', '#ffffff'), theme('ink', '#1c1b18'), theme('dim', '#5b5850'), theme('flour', '#f3ede0')]
/** A colour for a ground, or for its text. A black page is the evening, a white one the day: the whole theme follows. */
const dyed = value => (f, s, text) => s === 'wheel' ? drawing(f, () => tokens(f)[value] ?? value) : s !== 'page' || text ? [set(s, GROUND.has(s) && !text ? 'background' : 'color', value)] : value === 'ink' ? [] : value === 'paper' ? DAY : [set(s, 'background', value)]
// what can be wished: the words for it, how the panel says it, who does it, what it writes
const WISHES = [
  ['smaller|small|tiny|reduce|shrink|(?:plus |tres )?petite?s?|reduire|reduis\\w*|rapetiss\\w*', 'smaller', 'plus petit|plus petite|plus petits|plus petites', 'layout', sized(.8)],
  ['larger|large|bigger|big|huge|enlarge|(?:plus |tres )?grande?s?|(?:plus |tres )?gros(?:se)?s?|agrandi\\w*', 'larger', 'plus grand|plus grande|plus grands|plus grandes', 'layout', sized(1.22)],
  ['(?:more )?visible|stands? out|pop\\w*|(?:can ?not|can t|don t|do not|hard to) (?:see|notice)|(?:plus )?visibles?|en avant|ressort\\w*|voi[ts] (?:pas|mal|a peine)', 'more visible', 'plus visible|plus visible|plus visibles|plus visibles', 'layout', sized(1.4)],
  ['shorter|short|brief\\w*|shorten|(?:too|less) long|simpler|simple|(?:plus )?courte?s?|raccourci\\w*|(?:trop|moins) longu?e?s?', 'shorter', 'plus court|plus courte|plus courts|plus courtes', 'words', (f, s) => SHORT[s] ? [say(f, s, SHORT[s])] : []],
  ['squarer|square|sharp\\w*|(?:plus )?carree?s?|angles? droits?', 'square', 'carré|carrée|carrés|carrées', 'layout', (f, s) => GROUND.has(s) ? [set(s, 'radius', '0')] : []],
  ['round\\w*|soft\\w*|arrondi\\w*|(?:plus )?ronde?s?|(?:plus )?dou(?:x|ce)s?', 'rounder', 'plus rond|plus ronde|plus ronds|plus rondes', 'layout', (f, s) => GROUND.has(s) ? [set(s, 'radius', unit(min(40, (parseFloat(setting(f, s, 'radius')) || 0) + (s === 'action' ? 14 : 24))))] : []],
  ['bold\\w*|thick\\w*|heav\\w*|(?:plus )?gras(?:se)?s?|(?:plus )?epaisse?s?', 'bolder', 'plus gras|plus grasse|plus gras|plus grasses', 'words', (f, s) => letters('font-weight', setting(f, s, 'font-weight') >= 700 ? '800' : '700')(f, s)],
  ['thin\\w*|light weight|(?:plus )?fine?s?|(?:plus )?maigres?', 'thinner', 'plus fin|plus fine|plus fins|plus fines', 'words', letters('font-weight', '400')],
  ['italic\\w*|slanted|(?:en )?italiques?|penchee?s?', 'in italics', 'en italique|en italique|en italique|en italique', 'words', letters('font-style', 'italic')],
  ['upper ?case|capitals?|(?:en )?majuscules?|(?:en )?capitales?', 'in capitals', 'en capitales|en capitales|en capitales|en capitales', 'words', letters('text-transform', 'uppercase')],
  ['cent(?:er|re)[dz]?|centre[rz]|(?:in |to )?the middle|middle|(?:au )?centree?s?|(?:au )?milieu', 'centred', 'centré|centrée|centrés|centrées', 'layout', centred],
  ['darker|dark|(?:plus )?foncee?s?|(?:plus )?sombres?', 'darker', 'plus foncé|plus foncée|plus foncés|plus foncées', 'contrast', shade(-.35)],
  ['lighter|light|paler|pale|bright\\w*|(?:plus )?claire?s?|eclairci\\w*', 'lighter', 'plus clair|plus claire|plus clairs|plus claires', 'contrast', shade(.35)],
  ['tight\\w*|compact|closer|denser|(?:plus )?serree?s?', 'tighter', 'plus serré|plus serrée|plus serrés|plus serrées', 'layout', roomy(.65)],
  ['(?:more )?(?:padding|room\\w*|air\\w*|space\\w*)|breathe|further apart|(?:plus )?aeree?s?|(?:plus )?ecartee?s?|respir\\w*|(?:plus )?(?:d.?espace|d.?air|de place)', 'with more room', 'plus aéré|plus aérée|plus aérés|plus aérées', 'layout', roomy(1.45)],
  ['no|without|remove|delete|hide|drop|get rid of|sans|ni|pas d[eu]?|enlev\\w*|retir\\w*|supprim\\w*|cach\\w*', 'gone', 'retiré|retirée|retirés|retirées', 'layout', (f, s) => s === 'page' ? [] : [set(s, 'display', 'none')]],
  ['(?:on|to) the left|left|(?:a )?gauche', 'on the left', 'à gauche|à gauche|à gauche|à gauche', 'layout', aside('-1', 'flex-start', null)],
  ['(?:on|to) the right|right|(?:a )?droite', 'on the right', 'à droite|à droite|à droite|à droite', 'layout', aside(null, 'flex-end', 'right')],
  ...COLOURS.map(([value, en, fr]) => [`${en}|${fr}`, `in ${en}`, fr, 'contrast', dyed(value)]),
  ['colou?rs?|couleurs?', 'in another colour', 'd’une autre couleur|d’une autre couleur|d’une autre couleur|d’une autre couleur', 'contrast', (f, s, text) => dyed((s === 'page' ? ['flour', '#f0a9b9'] : ['#2f6b4a', '#24557f']).find(v => performAll(f, dyed(v)(f, s, text)) !== f))(f, s, text)], // the last one: only when no colour is named
]
// "less bold", "too big": the opposite is meant, when there is one. "Not visible" and "not big enough" are complaints: the wish itself is meant.
const LESS = 'less|too|moins|trop', NOT = 'not|not so|not as|not too|not in|no|without|pas|pas si|pas aussi|pas trop|pas d[eu]?|pas en|sans'
const OPPOSITE = { larger: 'smaller', smaller: 'larger', 'more visible': 'smaller', bolder: 'thinner', thinner: 'bolder', rounder: 'square', square: 'rounder', darker: 'lighter', lighter: 'darker', tighter: 'with more room', 'with more room': 'tighter' }
/** In English an adjective stands before its thing ("Larger title"), the rest after it ("Title in italics"). */
const ADJECTIVES = new Set([...Object.keys(OPPOSITE), 'shorter'].filter(w => w !== 'with more room')), titled = (thing, wish) => ADJECTIVES.has(wish) ? `${wish[0].toUpperCase()}${wish.slice(1)} ${thing.toLowerCase()}` : `${thing} ${wish}`
const whole = s => new RegExp(`(?<![a-z])(?:${s})(?![a-z])`, 'g'), plain = s => s.toLowerCase().normalize('NFD').replace(/[\u0300-\u036f]/g, '').replace(/[’'`-]/g, ' ').replace(/\s+/g, ' ')
const THING = THINGS.map(t => ({ style: t[0], en: t[1], fr: t[2], of: ['m', 'f', 'mp', 'fp'].indexOf(t[3]), re: whole(plain(t[4])) }))
const WISH = WISHES.map(w => ({ is: w[0], re: whole(w[0]), less: whole(`(?:${w[1] === 'more visible' ? LESS : `${LESS}|${NOT}`}) (?:${w[0]})`), en: w[1], fr: w[2].split('|'), who: w[3], ops: w[4] }))
const PHONE = 'phones?|mobiles?|smartphones?|telephones?|portables?', COMPUTER = 'computers?|desktops?|laptops?|ordinateurs?', LETTER = 'texts?|words|letters|fonts?|textes?|mots|lettres|polices?|ecriture', has = (s, words) => whole(words).test(s)
const KEEP = "(?:do not|don t)(?! see| notice)|never|keep|leave|gard\\w*|laiss\\w*|ne? (?!est|sont|voi)\\w+ pas" // "leave the wheel": nothing is asked of it
// Turns of phrase, said the way the lists above know them: "the yellow" is the yellow band, "the line under the title" is the sentence.
const NAMES = plain(THINGS.map(t => t[4]).join('|')), TURNS = [
  [`(?:no|less|too much|without|remove the|(?:do not|don t) (?:like|want)(?: the)?|hate(?: the)?|sans(?: le)?|pas de|moins de|trop de|(?:aime|veux) pas(?: le| de| du)?|enlev\\w* le) (yellow|beige|jaune)(?! (?:${NAMES}))`, (_, c) => ` ${c.replace('jaune', 'yellow')} band in another colour `],
  [`(?:the|that|this|your|(?:change|replace|turn)(?: all)?(?: the)?) (yellow|beige)(?: colou?r)?(?! (?:${NAMES}))`, ' change the $1 band '], ['(?:le|ce|du|au|votre) (jaune|beige)', ' le bandeau $1 '],
  ['(?:the |le |la |les )?(?:text|texts|line|words|texte|ligne|mots) (?:under|below|beneath|sous|en dessous d[eu]) (?:the |le |la )?(?:title|headline|titre)', ' the sentence '],
  ['(?:less|fewer|too much|too many|moins de|trop de) (?:text|words|texte|mots)', ' shorter text '], ['(?:smaller|less|narrower|moins de) (?:margins?|spacing|marges?)', ' page tighter '], ['(?:bigger|larger|more|wider|plus de|plus grandes) (?:margins?|spacing|marges?)', ' page more space '],
].map(([a, b]) => [new RegExp(` ${a}(?= |[,.;:!?])`, 'g'), b])
const COLOURLESS = '(?:black and white|noir et blanc|gr[ea]y ?scale|(?:niveaux?|nuances?) de gris|(?:no|without|remove the) colou?rs|(?:sans|enlev\\w* les) couleurs)'
// After a word of place, a thing only says where: in "the sentence under the title", the title is left alone.
const BESIDE = 'under|below|beneath|above|over|beside|next to|near|before|after|behind|between|sous|au dessus|en dessous|au dessous|a cote|pres|avant|apres|derriere|entre', PLACE = ['', `${BESIDE}|in|inside|of|from|on|at|dans|sur|du|de|des|en`, BESIDE].map(s => s && new RegExp(` (?:${s})(?: (?:of|de|du|des|the|le|la|les|l|your|my|votre|mon|ma|mes|vos|this|that|ce|cette))* $`))
const SMALL = new Set('the a an my your this that these those also too as well both make put on in for is are it i want would like le la les l un une des de du d mon ma mes ce cette ces aussi tous toutes sur dans pour est sont mets mettez je veux voudrais'.split(' '))
export const nameOf = (style, lang) => THING.find(t => t.style === style)?.[lang] ?? ALSO[style]?.[lang === 'fr' ? 1 : 0] ?? style

/** The things a clause names, the longest names first, and what is left of the clause without them. */
function things(clause) {
  const all = THING.flatMap(t => [...clause.matchAll(t.re)].map(m => ({ t, at: m.index, end: m.index + m[0].length })))
  const kept = all.filter(x => !all.some(y => y !== x && y.at <= x.at && y.end >= x.end && y.end - y.at > x.end - x.at)).sort((a, b) => a.at - b.at)
  const placed = t => Math.min(...kept.filter(x => x.t === t).map(x => { const s = clause.slice(0, x.at); return PLACE[2].test(s) ? 2 : +PLACE[1].test(s) })) // 2: beside it, 1: in it, 0: it is the thing itself
  return { about: [...new Set(kept.map(x => x.t))], placed, rest: kept.reduce((s, x) => s.slice(0, x.at) + ' '.repeat(x.end - x.at) + s.slice(x.end), clause) }
}
/** One clause: what it is about, what it wishes, on which device. `bare`: it names things and says nothing more. */
function read([text, link]) {
  let { about, rest, placed } = things(text); if (about.length > 1) about = about.filter(t => t.style !== 'page'); if (about.some(t => !placed(t))) about = about.filter(t => !placed(t)); const wishes = [], letters = has(text, LETTER) && about.some(t => GROUND.has(t.style) || t.style === 'page') // "the text of the button"
  const where = has(rest, PHONE) ? '@mobile' : has(rest, COMPUTER) ? '@desktop' : '', take = re => { const found = re.test(rest); re.lastIndex = 0; rest = rest.replace(re, ' '); return found }
  if (!take(whole(KEEP))) { if (!has(text, 'enough|assez')) for (const w of WISH) if (take(w.less)) wishes.push(WISH.find(x => x.en === OPPOSITE[w.en])); for (const w of WISH) if ((w !== WISH.at(-1) || !wishes.length) && take(w.re)) wishes.push(w) } else rest = 'kept'
  if (!wishes.some(w => /room|tighter/.test(w?.en))) about = about.filter(t => placed(t) < 2) // "more space under the title" is about the title, "in red under the title" is not
  return { about, wishes: wishes.filter(Boolean), where, letters, tied: / (?:and|et) /.test(link), held: / (?:with|avec) /.test(link), bare: rest.replace(whole(`${PHONE}|${COMPUTER}`), ' ').split(' ').every(w => !w || SMALL.has(w)) }
}
/** "Change the title to Fresh bread": what follows is the new text, unless it is itself a wish ("to green", "en gras"). */
function newWords(sentence) {
  const m = /^\s*(?:please |can you |could you )?(?:change|replace|rename|rewrite|set|make|let|remplace\w*|renomme\w*|r[ée][ée]cri\w*|mets|mettez|[ée]cri\w*)\s(.+?)\s(to|into|with|by|say|says|par|en|dise)\s+(?!(?:some\w*|any\w*|an?|the|une?|quelque|le|la|les|be)\b)(.{2,90}?)\s*$/i.exec(sentence) ?? /^\s*([^:]+?)\s*(:)\s*(.{2,90}?)\s*$/.exec(sentence); if (!m) return null
  const tail = plain(` ${m[3]} `), { about, rest } = things(plain(` ${m[1]} `)), of = about.filter(t => about.length === 1 || t.style !== 'page') // "the button text" is the button
  if (of.length !== 1 || m[2] === ':' && rest.split(' ').some(w => w && !SMALL.has(w)) || /^en$/i.test(m[2]) && !/^[^\p{L}]*\p{Lu}/u.test(m[3])) return null // "en bas", "en anglais" are no new words
  return !WISH.some(w => has(tail, w.is)) && !has(tail, `${PHONE}|${COMPUTER}|bottom|top|end|first|last|english|french|german|spanish|italian`) ? [m[3], m[3]] : null
}
/** Reads a sentence: every "thing + wish" it holds becomes a piece. `chosen`: the style the visitor has selected, if any. */
export function understand(sentence, files, chosen) {
  const quoted = /["“«]\s*([^"”»]{1,90}?)\s*["”»]/.exec(sentence) ?? newWords(sentence), all = TURNS.reduce((s, [a, b]) => s.replace(a, b), plain(` ${quoted ? sentence.replace(quoted[0], ' ') : sentence} `)).replace(/\s+/g, ' '), ready = id => ({ pieces: useful(files, PREPARED.find(p => p.id === id).pieces(files)), prepared: id })
  const same = PREPARED.find(p => Object.values(p.words).some(w => plain(w).trim() === plain(sentence).trim())); if (same) return ready(same.id)
  if (has(all, COLOURLESS)) { if (things(all.replace(whole(COLOURLESS), ' ')).about.some(t => t.style !== 'page')) return { pieces: [] }; const p = useful(files, [piece('contrast', { en: 'Page in black and white', fr: 'Page en noir et blanc' }, colourless(files), { on: ['page'] })]); return { pieces: p, already: !p.length } }
  const pieces = [], choice = chosen ? THING.filter(t => t.style === chosen) : []; let named = null, now = files, already = false, wished = false
  const add = (who, t, en, fr, ops, more) => { if (performAll(now, ops) === now) { already ||= ops.length > 0; return } now = performAll(now, ops); pieces.push(piece(who, { en: titled(t.en, en), fr: `${t.fr} ${fr}` }, ops, { style: t.style, ...more })) }
  if (quoted) { // words between quotes are the new words of the thing named
    const t = things(all).about.concat(choice).find(t => LETTERS(t.style) && wordsOf(files, t.style)); if (t) add('words', t, 'rewritten', ['réécrit', 'réécrite'][t.of] ?? 'réécrits', [say(files, t.style, /\.$/.test(wordsOf(files, t.style)) ? quoted[1] : quoted[1].replace(/\.$/, ''))]) // the full stop of a request is not a word for a button
  } else {
    const cut = all.split(/([,.;:!?]| and | et | then | puis | but | mais | with | avec )/), list = cut.filter((_, i) => i % 2 === 0).map((text, i) => read([` ${text} `, cut[2 * i - 1] ?? ''])).filter(c => c.about.length || c.wishes.length || c.where)
    const everywhere = list.find(c => !c.about.length && !c.wishes.length)?.where ?? '' // "on the phone, a larger title"
    list.forEach((c, i) => { // "a green button with white text": it is the text of the button
      const of = c.held && c.about.length === 1 && c.about[0].style === 'page' && list[i - 1]?.about; if (of?.length) Object.assign(c, { about: of, letters: of.every(t => GROUND.has(t.style)) })
    })
    list.forEach((c, i) => { // "remove the prices and the foot": a thing alone shares the wish beside it
      const from = c.wishes.length || !c.bare || !c.about.length ? c : [c.tied && list[i - 1], list[i + 1]?.tied && list[i + 1], ...list.slice(0, i).reverse(), ...list.slice(i + 1)].find(x => x && x.wishes.length)
      const next = list.findIndex((x, j) => j > i && (x.about.length || x.wishes.length)); c.asks = !from || from !== c && from === list[next] && !from.about.length ? [] : from.wishes // "the title, bigger": the wish comes next, and only once
      c.at = c.where || list[i + 1]?.tied && list[i + 1].where || everywhere; wished ||= c.wishes.length > 0
    })
    for (const { about, asks, letters, at } of list) {
      const of = about.length ? about : named ?? choice; if (about.length) named = about
      const texts = letters && asks.some(w => w.en === 'shorter') && of.every(t => t.style === 'page') // "less text": the title and the sentence
      for (const t of texts ? THING.filter(t => t.style === 'title' || t.style === 'lead') : of) for (const w of asks) {
        let ops = w.ops(now, t.style, letters); if (at) ops = ops.filter(o => o.kind === 'style') // the words and the drawing are the same on every device
        ops = at === '@mobile' ? [...new Map(ops.map(o => [`${o.style}/${o.name}`, { ...o, at }])).values()] : at ? ops.filter(o => !o.at).map(o => ({ ...o, at })) : ops
        const of = !letters || texts ? t : t.style === 'page' ? { ...t, en: 'Texts', fr: 'Textes', of: 2 } : { ...t, en: `${t.en} text`, fr: `${t.fr}, texte`, of: 0 }; add(w.who, of, w.en, w.fr[of.of], ops, { phone: at === '@mobile', ...(t.style === 'page' ? { on: ['page'] } : {}), ...(ops.some(o => o.name === 'color') ? { reads: t.style } : {}) })
      }
    }
  }
  const general = !named || named.every(t => t.style === 'page')
  if (!pieces.length && !already && general) { // nothing smaller than the page was named: perhaps one of the three
    if (has(all, 'evening|night|dark\\w*|black|soir\\w*|nuit|sombres?|noire?s?|foncee?s?')) return ready('evening')
    if (has(all, `${PHONE}|thumbs?|fingers?|pouces?|doigts?|touch|responsive`)) return ready('thumb')
    if (has(all, 'contraste?s?|accessib\\w*|readab\\w*|legib\\w*|lisib\\w*')) { const p = useful(files, [piece('contrast', { en: 'Darker details', fr: 'Détails plus foncés' }, [set('detail', 'color', 'ink')], { reads: 'detail' })]); return { pieces: p, already: !p.length } }
    if (has(all, 'simpl\\w*|shorter|clearer|plus court\\w*|top|haut')) return ready('simpler')
  }
  return { pieces: [...pieces, ...readable(files, now, pieces)], already, which: wished && general && !choice.length }
}
/** After a change of colours, the texts that can no longer be read: whoever watches the contrast proposes a cure, in one piece. */
function readable(before, after, pieces) {
  if (!pieces.some(p => p.ops.some(o => o.name === 'color' || o.name === 'background'))) return []
  const asked = new Set(pieces.flatMap(p => p.ops).filter(o => o.name === 'color').map(o => o.style)), cure = []; let reads = null
  for (let turn = 0; turn < 4; turn++) { // a cure is inherited: it can spoil a text further in, which is then cured in its turn
    const T = tokens(after), ops = []
    for (const e of textsOf(after)) {
      const lost = [false, true].filter(phone => contrast(after, e, phone) < 4.5 && contrast(before, e, phone) >= 4.5); if (!lost.length) continue // on the computer, on the phone
      const holds = x => x.style && lost.some(phone => setting(after, x.style, 'color', phone) || setting(after, x.style, 'background', phone)); let owner = e; while (owner.up && !holds(owner)) owner = owner.up
      if (asked.has(owner.style) || ops.some(o => o.style === owner.style)) continue // this very colour was asked for, or it is being cured
      const best = lost.map(phone => { const { ground } = colours(after, e, phone); return ratio(T.paper, ground) > ratio(T.ink, ground) ? 'paper' : 'ink' }), same = lost.length === 2 && best[0] === best[1]
      ops.push(...(same ? [set(owner.style, 'color', best[0])] : lost.map((phone, i) => set(owner.style, 'color', best[i], phone ? '@mobile' : '@desktop')))); if (!reads) { let x = e; while (!x.style) x = x.up; reads = x.style } // a text without a style looks like what it is in
    }
    if (!ops.length) break; cure.push(...ops); after = performAll(after, ops)
  }
  const owners = new Set(cure.map(o => o.style)), many = owners.size > 1
  return cure.length ? [piece('contrast', many ? { en: 'Texts readable again', fr: 'Textes de nouveau lisibles' } : { en: 'Text readable again', fr: 'Texte de nouveau lisible' }, cure, { reads, ...(owners.has('page') ? { on: ['page'] } : {}) })] : []
}
