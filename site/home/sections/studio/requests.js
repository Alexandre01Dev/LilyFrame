// What can be asked here. Three requests are ready; what is typed is read with a small list of words, and when nothing
// matches the section says so. An answer is a list of pieces: who proposes it, its title, its operations on the files.
import { perform, performAll, setting, tokens, elementOf, wordsOf, drawn, contrast, colours, ratio } from './project.js'

const { min, round, abs } = Math
const set = (style, name, value, at = '') => ({ kind: 'style', style, at, name, value }), theme = (name, value) => set('tokens', name, value)
const say = (files, style, value) => ({ kind: 'text', line: elementOf(files, style).line, value })
const piece = (who, title, ops, more = {}) => ({ who, title, ops, on: [...new Set(ops.map(o => o.style ?? more.style))], ...more })

// ---- The three requests. What a piece would not change is left out, so that asking twice tells no lie.
const LEAD = 'We mill one tonne of wheat a week and sell what comes out of the oven.'
export const PREPARED = [
  { id: 'simpler', words: { en: 'Simpler at the top, and a softer button', fr: 'Plus simple en haut, et un bouton plus doux' }, pieces: files => [
    piece('words', { en: 'Title shorter', fr: 'Titre plus court' }, [say(files, 'title', 'Bread on Wednesday.')], { style: 'title' }),
    ...(wordsOf(files, 'lead') === LEAD ? [piece('words', { en: 'Sentence cut in two', fr: 'Phrase coupée en deux' }, [say(files, 'lead', LEAD.replace(' and', '. We'))], { style: 'lead' })] : []),
    piece('layout', { en: 'Button rounder', fr: 'Bouton plus rond' }, [set('action', 'radius', '14px')]),
  ] },
  { id: 'evening', words: { en: 'Colours for the evening', fr: 'Des couleurs pour le soir' }, pieces: () => [
    piece('contrast', { en: 'Theme for the evening', fr: 'Thème pour le soir' }, [theme('paper', '#17140f'), theme('ink', '#f1e9d8'), theme('dim', '#b5aa95'), theme('wheat', '#eebb3f'), theme('flour', '#241f17')], { on: ['page'] }),
    piece('contrast', { en: 'Dark text on the yellow', fr: 'Texte sombre sur le jaune' }, [set('hero', 'color', 'paper')], { reads: 'title' }),
    piece('layout', { en: 'Button and foot stay dark', fr: 'Bouton et pied sombres' }, [set('action', 'background', 'paper'), set('action', 'color', 'ink'), set('foot', 'background', 'flour'), set('foot', 'color', 'dim')]),
  ] },
  { id: 'thumb', phone: true, words: { en: 'Easier with a thumb', fr: 'Plus facile avec le pouce' }, pieces: () => [
    piece('layout', { en: 'Button as wide as the screen', fr: 'Bouton aussi large que l’écran' }, [set('action', 'padding', '17px 20px', '@mobile'), set('action', 'align-self', 'stretch', '@mobile'), set('action', 'text-align', 'center', '@mobile')]),
    piece('layout', { en: 'Wheel gone, the bread moves up', fr: 'Roue retirée, le pain remonte' }, [set('wheel', 'display', 'none', '@mobile')]),
    piece('contrast', { en: 'Details darker', fr: 'Détails plus foncés' }, [set('detail', 'color', 'ink', '@mobile')], { reads: 'detail' }),
  ] },
]
/** The pieces that would really change something, each with only the operations that do. */
export const useful = (files, pieces) => pieces.map(p => ({ ...p, ops: p.ops.filter(o => perform(files, o) !== files) })).filter(p => p.ops.length)

// ---- What is typed. The things of the page, by the words people use for them; in French, m, f, mp or fp for the agreement.
const THINGS = [
  ['title', 'Title', 'Titre', 'm', 'title|headline|heading one|gros titre|titre'],
  ['lead', 'Sentence', 'Phrase', 'f', 'sentence|lead|paragraph|introduction|intro|text|phrase|paragraphe|texte'],
  ['action', 'Button', 'Bouton', 'm', 'button|cta|bouton'],
  ['wheel', 'Wheel', 'Roue', 'f', 'mill wheel|wheel|drawing|picture|image|illustration|roue du moulin|roue|dessin'],
  ['hero', 'Band', 'Bandeau', 'm', 'yellow (?:band|part|block|banner)|band|banner|hero|bandeau jaune|(?:bloc|partie) jaune|bandeau|banniere|bande'],
  ['heading', 'Subtitle', 'Sous-titre', 'm', "this week's bread|subtitle|subheading|sous titre|intertitre"],
  ['row', 'Lines', 'Lignes', 'fp', 'rows?|lines|breads?|lignes?|pains?'],
  ['list', 'List', 'Liste', 'f', 'list|table|liste|tableau'],
  ['price', 'Prices', 'Prix', 'mp', 'prices?|prix|tarifs?'],
  ['detail', 'Details', 'Détails', 'mp', 'details?|ingredients?|small (?:print|text)|petits? textes?'],
  ['number', 'Figures', 'Chiffres', 'mp', 'figures?|numbers?|statistics|stats|chiffres?|nombres?'],
  ['figures', 'Beige band', 'Bandeau beige', 'm', 'beige (?:band|part|block)|(?:bandeau|bloc|partie) beige'],
  ['menu', 'Links', 'Liens', 'mp', 'links?|menu|navigation|liens?'],
  ['brand', 'Name', 'Nom', 'm', 'alder mill|name|brand|logo|nom|marque'],
  ['foot', 'Foot', 'Pied de page', 'm', 'foot(?:er)?(?: of the page)?|bottom|address|pied(?: de page)?|bas|adresse'],
  ['page', 'Page', 'Page', 'f', 'whole page|page|site|background|everything|everywhere|texts|fond|tout|partout|textes'], // named with something else, it is only where that thing is
]
const ALSO = { top: ['Top', 'Haut'], words: ['Words', 'Textes'], weight: ['Weights', 'Poids'], figure: ['Figure', 'Chiffre'] }
const GROUND = new Set(['action', 'hero', 'figures', 'foot', 'list', 'row']), LETTERS = s => s === 'action' || !GROUND.has(s) && s !== 'wheel' // what has a ground of its own, what is made of letters
const SHORT = { title: 'Bread on Wednesday.', lead: 'We mill our own wheat and bake it.', action: 'Order', heading: 'This week' }
const COLOURS = [['#2f6b4a', 'green', 'vert|verte|verts|vertes'], ['#24557f', 'blue', 'bleu|bleue|bleus|bleues'], ['#a8362a', 'red', 'rouge|rouge|rouges|rouges'], ['#f0a9b9', 'pink', 'rose|rose|roses|roses'], ['#d9752b', 'orange', 'orange|orange|orange|orange'], ['#5d4a86', 'purple', 'violet|violette|violets|violettes'], ['#6b4a32', 'brown', 'brun|brune|bruns|brunes'], ['wheat', 'yellow', 'jaune|jaune|jaunes|jaunes'], ['ink', 'black', 'noir|noire|noirs|noires'], ['paper', 'white', 'blanc|blanche|blancs|blanches'], ['flour', 'beige', 'beige|beige|beiges|beiges']]

const unit = v => v ? `${v}px` : '0', times = (v, k) => v.split(' ').map(x => /^[\d.]+(px)?$/.test(x) ? unit(round(parseFloat(x) * k)) : x).join(' ')
/** A size made larger or smaller wherever it is set: for every device, and for phones when they have their own. */
const scaled = (files, style, name, k, first) => ['', '@mobile'].flatMap(at => { const v = setting(files, style, name, false, at) ?? (at ? undefined : first); return v === undefined ? [] : [set(style, name, times(v, k), at)] })
const mixed = (files, style, name, k) => { const c = colours(files, style)[name === 'background' ? 'ground' : 'text'], to = k > 0 ? 255 : 0; return '#' + [1, 3, 5].map(i => round(parseInt(c.slice(i, i + 2), 16) * (1 - abs(k)) + to * abs(k)).toString(16).padStart(2, '0')).join('') }
const styles = files => [...new Set(drawn(files).list.map(e => e.style).filter(Boolean))], everywhere = (files, name, k, first) => styles(files).flatMap(s => scaled(files, s, name, k, s === 'page' ? first : undefined)) // for the whole page: each size that is set, and the one the rest inherits
const sized = k => (f, s) => s === 'page' ? everywhere(f, 'font-size', k, '18px') : s === 'wheel' ? [...scaled(f, s, 'width', k), ...scaled(f, s, 'height', k)] : s === 'action' ? [...scaled(f, s, 'font-size', k, '18px'), ...scaled(f, s, 'padding', k)] : GROUND.has(s) ? scaled(f, s, 'padding', k) : scaled(f, s, 'font-size', k, '18px')
const roomy = k => (f, s) => s === 'page' ? everywhere(f, 'padding', k) : s === 'menu' ? scaled(f, s, 'gap', k) : setting(f, s, 'padding') ? scaled(f, s, 'padding', k) : s === 'title' || s === 'lead' ? scaled(f, 'lead', 'margin', k) : []
const shade = k => (f, s) => s === 'wheel' || s === 'page' ? [] : GROUND.has(s) ? [set(s, 'background', mixed(f, s, 'background', k))] : [set(s, 'color', k < 0 && s === 'detail' ? 'ink' : mixed(f, s, 'color', k))]
const letters = (name, value) => (f, s) => LETTERS(s) ? [set(s, name, value)] : []
const COLUMN = new Set(['title', 'lead', 'action', 'hero']), column = (align, text) => [set('words', 'align', align), set('words', 'text-align', text)] // the words of the band stand in one column
const centred = (f, s) => COLUMN.has(s) ? column('center', 'center') : s === 'page' ? [...column('center', 'center'), set(s, 'text-align', 'center')] : s === 'wheel' ? [] : [set(s === 'number' ? 'figures' : s, 'text-align', 'center')]
const aside = (order, align, text) => (f, s) => s === 'wheel' ? [set(s, 'order', order)] : COLUMN.has(s) ? column(align, text) : []
const DAY = [theme('paper', '#ffffff'), theme('ink', '#1c1b18'), theme('dim', '#5b5850'), theme('flour', '#f3ede0')]
/** A colour for a ground, or for its text. A black page is the evening, a white one the day: the whole theme follows. */
const dyed = value => (f, s, text) => s === 'wheel' ? [] : s !== 'page' || text ? [set(s, GROUND.has(s) && !text ? 'background' : 'color', value)] : value === 'ink' ? [] : value === 'paper' ? DAY : [set(s, 'background', value)]
// what can be wished: the words for it, how the panel says it, who does it, what it writes
const WISHES = [
  ['smaller|small|tiny|reduce|shrink|(?:plus |tres )?petite?s?|reduire|reduis\\w*|rapetiss\\w*', 'smaller', 'plus petit|plus petite|plus petits|plus petites', 'layout', sized(.8)],
  ['larger|large|bigger|big|huge|enlarge|(?:plus |tres )?grande?s?|(?:plus |tres )?gros(?:se)?s?|agrandi\\w*', 'larger', 'plus grand|plus grande|plus grands|plus grandes', 'layout', sized(1.22)],
  ['(?:more )?visible|stands? out|pop\\w*|(?:can ?not|can t|don t|do not|hard to) (?:see|notice)|(?:plus )?visibles?|en avant|ressort\\w*|voi[ts] (?:pas|mal|a peine)', 'more visible', 'plus visible|plus visible|plus visibles|plus visibles', 'layout', sized(1.4)],
  ['shorter|short|brief\\w*|shorten|fewer words|simpler|simple|(?:plus )?courte?s?|raccourci\\w*|moins de mots', 'shorter', 'plus court|plus courte|plus courts|plus courtes', 'words', (f, s) => SHORT[s] ? [say(f, s, SHORT[s])] : []],
  ['squarer|square|sharp\\w*|(?:plus )?carree?s?|angles? droits?', 'square', 'carré|carrée|carrés|carrées', 'layout', (f, s) => GROUND.has(s) ? [set(s, 'radius', '0')] : []],
  ['round\\w*|soft\\w*|arrondi\\w*|(?:plus )?ronde?s?|(?:plus )?dou(?:x|ce)s?', 'rounder', 'plus rond|plus ronde|plus ronds|plus rondes', 'layout', (f, s) => GROUND.has(s) ? [set(s, 'radius', unit(min(40, (parseFloat(setting(f, s, 'radius')) || 0) + (s === 'action' ? 14 : 24))))] : []],
  ['bold\\w*|thick\\w*|heav\\w*|(?:plus )?gras(?:se)?s?|(?:plus )?epaisse?s?', 'bolder', 'plus gras|plus grasse|plus gras|plus grasses', 'words', (f, s) => letters('font-weight', setting(f, s, 'font-weight') >= 700 ? '800' : '700')(f, s)],
  ['thin\\w*|light weight|(?:plus )?fine?s?|(?:plus )?maigres?', 'thinner', 'plus fin|plus fine|plus fins|plus fines', 'words', letters('font-weight', '400')],
  ['italic\\w*|slanted|(?:en )?italiques?|penchee?s?', 'in italics', 'en italique|en italique|en italique|en italique', 'words', letters('font-style', 'italic')],
  ['upper ?case|capitals?|(?:en )?majuscules?|(?:en )?capitales?', 'in capitals', 'en capitales|en capitales|en capitales|en capitales', 'words', letters('text-transform', 'uppercase')],
  ['cent(?:er|re)[dz]?|centre[rz]|(?:au )?centree?s?|(?:au )?milieu', 'centred', 'centré|centrée|centrés|centrées', 'layout', centred],
  ['darker|dark|(?:plus )?foncee?s?|(?:plus )?sombres?', 'darker', 'plus foncé|plus foncée|plus foncés|plus foncées', 'contrast', shade(-.35)],
  ['lighter|light|paler|pale|bright\\w*|(?:plus )?claire?s?|eclairci\\w*', 'lighter', 'plus clair|plus claire|plus clairs|plus claires', 'contrast', shade(.35)],
  ['tight\\w*|compact|closer|denser|(?:plus )?serree?s?', 'tighter', 'plus serré|plus serrée|plus serrés|plus serrées', 'layout', roomy(.65)],
  ['(?:more )?(?:padding|room\\w*|air\\w*|space\\w*)|breathe|further apart|(?:plus )?aeree?s?|(?:plus )?ecartee?s?|respir\\w*|(?:plus )?(?:d.?espace|d.?air|de place)', 'with more room', 'plus aéré|plus aérée|plus aérés|plus aérées', 'layout', roomy(1.45)],
  ['no|without|remove|delete|hide|drop|get rid of|sans|pas d[eu]?|enlev\\w*|retir\\w*|supprim\\w*|cach\\w*', 'gone', 'retiré|retirée|retirés|retirées', 'layout', (f, s) => s === 'page' ? [] : [set(s, 'display', 'none')]],
  ['(?:on|to) the left|left|(?:a )?gauche', 'on the left', 'à gauche|à gauche|à gauche|à gauche', 'layout', aside('-1', 'flex-start', null)],
  ['(?:on|to) the right|right|(?:a )?droite', 'on the right', 'à droite|à droite|à droite|à droite', 'layout', aside(null, 'flex-end', 'right')],
  ...COLOURS.map(([value, en, fr]) => [`${en}|${fr}`, en, fr, 'contrast', dyed(value)]),
  ['colou?rs?|couleurs?', 'in another colour', 'd’une autre couleur|d’une autre couleur|d’une autre couleur|d’une autre couleur', 'contrast', (f, s, text) => dyed((s === 'page' ? ['flour', '#f0a9b9'] : ['#2f6b4a', '#24557f']).find(v => performAll(f, dyed(v)(f, s, text)) !== f))(f, s, text)], // the last one: only when no colour is named
]
// "less bold", "too big": the opposite is meant, when there is one. "Not visible" and "not big enough" are complaints: the wish itself is meant.
const LESS = 'less|too|moins|trop', NOT = 'not|not so|not as|not too|not in|no|without|pas|pas si|pas aussi|pas trop|pas d[eu]?|pas en|sans'
const OPPOSITE = { larger: 'smaller', smaller: 'larger', 'more visible': 'smaller', bolder: 'thinner', thinner: 'bolder', rounder: 'square', square: 'rounder', darker: 'lighter', lighter: 'darker', tighter: 'with more room', 'with more room': 'tighter' }
const whole = s => new RegExp(`(?<![a-z])(?:${s})(?![a-z])`, 'g'), plain = s => s.toLowerCase().normalize('NFD').replace(/[\u0300-\u036f]/g, '').replace(/[’'`-]/g, ' ').replace(/\s+/g, ' ')
const THING = THINGS.map(t => ({ style: t[0], en: t[1], fr: t[2], of: ['m', 'f', 'mp', 'fp'].indexOf(t[3]), re: whole(plain(t[4])) }))
const WISH = WISHES.map(w => ({ is: w[0], re: whole(w[0]), less: whole(`(?:${w[1] === 'more visible' ? LESS : `${LESS}|${NOT}`}) (?:${w[0]})`), en: w[1], fr: w[2].split('|'), who: w[3], ops: w[4] }))
const PHONE = 'phones?|mobiles?|smartphones?|telephones?|portables?', COMPUTER = 'computers?|desktops?|laptops?|ordinateurs?', LETTER = 'texts?|words|letters|textes?|mots|lettres|ecriture', has = (s, words) => whole(words).test(s)
const KEEP = "(?:do not|don t)(?! see| notice)|never|keep|leave|gard\\w*|laiss\\w*|ne? (?!est|sont|voi)\\w+ pas" // "leave the wheel": nothing is asked of it
const SMALL = new Set('the a an my your this that these those also too as well both make put on in for is are it i want would like le la les l un une des de du d mon ma mes ce cette ces aussi tous toutes sur dans pour est sont mets mettez je veux voudrais'.split(' '))
export const nameOf = (style, lang) => THING.find(t => t.style === style)?.[lang] ?? ALSO[style]?.[lang === 'fr' ? 1 : 0] ?? style

/** The things a clause names, the longest names first, and what is left of the clause without them. */
function things(clause) {
  const all = THING.flatMap(t => [...clause.matchAll(t.re)].map(m => ({ t, at: m.index, end: m.index + m[0].length })))
  const kept = all.filter(x => !all.some(y => y !== x && y.at <= x.at && y.end >= x.end && y.end - y.at > x.end - x.at)).sort((a, b) => a.at - b.at)
  return { about: [...new Set(kept.map(x => x.t))], rest: kept.reduce((s, x) => s.slice(0, x.at) + ' '.repeat(x.end - x.at) + s.slice(x.end), clause) }
}
/** One clause: what it is about, what it wishes, on which device. `bare`: it names things and says nothing more. */
function read([text, link]) {
  let { about, rest } = things(text); if (about.length > 1) about = about.filter(t => t.style !== 'page'); const wishes = [], letters = has(text, LETTER) && about.some(t => GROUND.has(t.style) || t.style === 'page') // "the text of the button"
  const where = has(rest, PHONE) ? '@mobile' : has(rest, COMPUTER) ? '@desktop' : '', take = re => { const found = re.test(rest); re.lastIndex = 0; rest = rest.replace(re, ' '); return found }
  if (letters) about = about.filter(t => t.style !== 'lead')
  if (!take(whole(KEEP))) { if (!has(text, 'enough|assez')) for (const w of WISH) if (take(w.less)) wishes.push(WISH.find(x => x.en === OPPOSITE[w.en])); for (const w of WISH) if ((w !== WISH.at(-1) || !wishes.length) && take(w.re)) wishes.push(w) } else rest = 'kept'
  return { about, wishes: wishes.filter(Boolean), where, letters, tied: / (?:and|et) /.test(link), bare: rest.replace(whole(`${PHONE}|${COMPUTER}`), ' ').split(' ').every(w => !w || SMALL.has(w)) }
}
/** "Change the title to Fresh bread": what follows is the new text, unless it is itself a wish ("to green", "en gras"). */
function newWords(sentence) {
  const m = /^\s*(?:please |can you |could you )?(?:change|replace|rename|rewrite|set|make|let|remplace\w*|renomme\w*|r[ée][ée]cri\w*|mets|mettez|[ée]cri\w*)\s(.+?)\s(?:to|into|with|by|say|says|par|en|dise)\s+(?!(?:some\w*|any\w*|an?|the|une?|quelque|le|la|les|be)\b)(.{2,90}?)\s*$/i.exec(sentence); if (!m) return null
  const tail = plain(` ${m[2]} `); return things(plain(` ${m[1]} `)).about.length === 1 && !WISH.some(w => has(tail, w.is)) && !has(tail, `${PHONE}|${COMPUTER}`) ? [m[2], m[2]] : null
}
/** Reads a sentence: every "thing + wish" it holds becomes a piece. `chosen`: the style the visitor has selected, if any. */
export function understand(sentence, files, chosen) {
  const quoted = /["“«]\s*([^"”»]{1,90}?)\s*["”»]/.exec(sentence) ?? newWords(sentence), all = plain(` ${quoted ? sentence.replace(quoted[0], ' ') : sentence} `), ready = id => ({ pieces: useful(files, PREPARED.find(p => p.id === id).pieces(files)), prepared: id })
  const same = PREPARED.find(p => Object.values(p.words).some(w => plain(w).trim() === all.trim())); if (same) return ready(same.id)
  const pieces = [], choice = chosen ? THING.filter(t => t.style === chosen) : []; let named = null, now = files, already = false, wished = false
  const add = (who, t, en, fr, ops, more) => { if (performAll(now, ops) === now) { already ||= ops.length > 0; return } now = performAll(now, ops); pieces.push(piece(who, { en: `${t.en} ${en}`, fr: `${t.fr} ${fr}` }, ops, { style: t.style, ...more })) }
  if (quoted) { // words between quotes are the new words of the thing named
    const t = things(all).about.concat(choice).find(t => LETTERS(t.style) && wordsOf(files, t.style)); if (t) add('words', t, 'rewritten', ['réécrit', 'réécrite'][t.of] ?? 'réécrits', [say(files, t.style, /\.$/.test(wordsOf(files, t.style)) ? quoted[1] : quoted[1].replace(/\.$/, ''))]) // the full stop of a request is not a word for a button
  } else {
    const cut = all.split(/([,.;:!?]| and | et | then | puis | but | mais )/), list = cut.filter((_, i) => i % 2 === 0).map((text, i) => read([` ${text} `, cut[2 * i - 1] ?? ''])).filter(c => c.about.length || c.wishes.length || c.where)
    const everywhere = list.find(c => !c.about.length && !c.wishes.length)?.where ?? '' // "on the phone, a larger title"
    list.forEach((c, i) => { // "remove the prices and the foot": a thing alone shares the wish beside it
      c.asks = c.wishes.length || !c.bare || !c.about.length ? c.wishes : [c.tied && list[i - 1], list[i + 1]?.tied && list[i + 1], ...list.slice(0, i).reverse(), ...list.slice(i + 1)].find(x => x && x.wishes.length)?.wishes ?? []
      c.at = c.where || list[i + 1]?.tied && list[i + 1].where || everywhere; wished ||= c.wishes.length > 0
    })
    for (const { about, asks, letters, at } of list) {
      const of = about.length ? about : named ?? choice; if (about.length) named = about
      for (const t of of) for (const w of asks) {
        let ops = w.ops(now, t.style, letters); if (at) ops = ops.filter(o => o.kind !== 'text') // the words are the same on every device
        ops = at === '@mobile' ? [...new Map(ops.map(o => [o.name, { ...o, at }])).values()] : at ? ops.filter(o => !o.at).map(o => ({ ...o, at })) : ops
        const of = !letters ? t : t.style === 'page' ? { ...t, en: 'Texts', fr: 'Textes', of: 2 } : { ...t, en: `${t.en} text`, fr: `${t.fr}, texte`, of: 0 }; add(w.who, of, w.en, w.fr[of.of], ops, { phone: at === '@mobile', ...(t.style === 'page' ? { on: ['page'] } : {}), ...(ops.some(o => o.name === 'color') ? { reads: t.style } : {}) })
      }
    }
  }
  const general = !named || named.every(t => t.style === 'page')
  if (!pieces.length && !already && general) { // nothing smaller than the page was named: perhaps one of the three
    if (has(all, 'evening|night|dark\\w*|black|soir\\w*|nuit|sombres?|noire?s?|foncee?s?')) return ready('evening')
    if (has(all, `${PHONE}|thumbs?|fingers?|pouces?|doigts?|touch|responsive`)) return ready('thumb')
    if (has(all, 'contraste?s?|accessib\\w*|readab\\w*|legib\\w*|lisib\\w*')) { const p = useful(files, [piece('contrast', { en: 'Details darker', fr: 'Détails plus foncés' }, [set('detail', 'color', 'ink')], { reads: 'detail' })]); return { pieces: p, already: !p.length } }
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
    for (const e of drawn(after).list) {
      if (!e.style || !e.kids.some(k => typeof k === 'string')) continue
      const lost = [false, true].filter(phone => contrast(after, e.style, phone) < 4.5 && contrast(before, e.style, phone) >= 4.5); if (!lost.length) continue // on the computer, on the phone
      let owner = e; while (owner.up?.style && !lost.some(phone => setting(after, owner.style, 'color', phone) || setting(after, owner.style, 'background', phone))) owner = owner.up
      if (asked.has(owner.style) || ops.some(o => o.style === owner.style)) continue // this very colour was asked for, or it is being cured
      const best = lost.map(phone => { const { ground } = colours(after, e.style, phone); return ratio(T.paper, ground) > ratio(T.ink, ground) ? 'paper' : 'ink' }), same = lost.length === 2 && best[0] === best[1]
      ops.push(...(same ? [set(owner.style, 'color', best[0])] : lost.map((phone, i) => set(owner.style, 'color', best[i], phone ? '@mobile' : '@desktop')))); reads ??= e.style
    }
    if (!ops.length) break; cure.push(...ops); after = performAll(after, ops)
  }
  const owners = new Set(cure.map(o => o.style)), many = owners.size > 1
  return cure.length ? [piece('contrast', many ? { en: 'Texts readable again', fr: 'Textes de nouveau lisibles' } : { en: 'Text readable again', fr: 'Texte de nouveau lisible' }, cure, { reads, ...(owners.has('page') ? { on: ['page'] } : {}) })] : []
}
