// The reading of typed requests, under Node: node test/requests.mjs. A sentence, and what it must write; nothing when the section must say that it has no answer.
import { readFileSync } from 'node:fs'
import { openFile, performAll, contrast, textsOf } from '../project.js'
import { understand } from '../requests.js'
const F = Object.fromEntries(['home.fletx', 'shared.fletx', 'site.moss'].map(f => [f, openFile(f, readFileSync(new URL(`../alder-mill/${f}`, import.meta.url), 'utf8'))]))
const op = o => o.kind === 'text' ? `"${o.value}"` : `${o.style ?? o.line}${o.at ?? ''} ${o.name}: ${o.value}`, written = (s, chosen) => { const r = understand(s, F, chosen); return r.prepared ?? r.pieces.flatMap(p => p.ops.map(op)).join(' | ') }
const TITLE = 'title font-size: 93px | title@mobile font-size: 46px', BUTTON = 'action font-size: 22px | action padding: 20px 32px | action@mobile padding: 16px 24px', SMALL = 'title font-size: 61px | title@mobile font-size: 30px'
const SENTENCES = {
  // one thing, one wish
  'a larger title': TITLE, 'un titre plus grand': TITLE, 'the button in green': 'action background: #2f6b4a', 'le bouton en vert': 'action background: #2f6b4a', 'no wheel': 'wheel display: none', 'pas de roue': 'wheel display: none', 'sans la roue': 'wheel display: none',
  'wheel on the left': 'wheel order: -1', 'title in italics': 'title font-style: italic', 'shorter title': '"Bread on Wednesday."', 'white text on the yellow band': 'hero color: paper', 'un logo plus gros': 'brand font-size: 27px | brand@mobile font-size: 23px',
  // two things, two wishes, one wish for two things
  'make the title bigger and the button green': `${TITLE} | action background: #2f6b4a`, 'title bigger and bolder': `${TITLE} | title font-weight: 800`, 'remove the prices and the foot': 'price display: none | foot display: none', 'the title and the button larger': `${TITLE} | ${BUTTON}`,
  'enlève les prix, les chiffres et le pied': 'price display: none | number display: none | foot display: none', 'title in red, the sentence too': 'title color: #a8362a | lead color: #a8362a',
  // the opposite, a complaint, something to leave alone
  'le bouton ne se voit pas': 'action font-size: 25px | action padding: 22px 36px | action@mobile padding: 18px 28px', 'I can’t see the button': 'action font-size: 25px | action padding: 22px 36px | action@mobile padding: 18px 28px',
  'the title less bold': 'title font-weight: 400', 'titre moins gras': 'title font-weight: 400', 'the title is too big': SMALL, 'titre moins gros': SMALL, 'the title is not big enough': TITLE, 'le titre n’est pas assez grand': TITLE, 'less space in the list': 'list padding: 36px edge 26px | list@mobile padding: 20px 13px 16px',
  'the button is not visible': 'action font-size: 25px | action padding: 22px 36px | action@mobile padding: 18px 28px', 'agrandis le titre mais n’enlève pas la roue': TITLE, 'don’t remove the wheel': '', 'title not in capitals': '',
  // one device
  'no wheel on the phone': 'wheel@mobile display: none', 'on the phone, a larger title and a rounder button': 'title@mobile font-size: 46px | action@mobile radius: 14px', 'larger title and button on the phone': 'title@mobile font-size: 46px | action@mobile font-size: 22px | action@mobile padding: 16px 24px', 'the band black on the computer': 'hero@desktop background: ink | hero@desktop color: paper',
  // the page itself, sides, a colour that is not said
  'fond noir': 'evening', 'un fond plus sombre': 'evening', 'black background': 'evening', 'fond blanc': '', 'page plus courte': 'simpler', 'le fond du bouton en rouge': 'action background: #a8362a', 'tout en italique': 'page font-style: italic', 'un fond beige': 'page background: flour',
  'fond bleu': 'page background: #24557f | page color: paper | detail color: paper | weight color: paper | hero color: ink', 'pas du tout': '', 'textes en bleu': 'page color: #24557f', 'change la couleur du bouton': 'action background: #2f6b4a', 'change la couleur du bouton en rouge': 'action background: #a8362a',
  'title on the right': 'words align: flex-end | words text-align: right', 'title on the left': '', 'wheel on the right': '',
  // new words
  'title “Fresh bread”': '"Fresh bread"', 'change the title to Fresh bread daily': '"Fresh bread daily"', 'remplace le titre par Bonjour à tous': '"Bonjour à tous"', 'rename the button to Order now.': '"Order now"', 'change the title to green': 'title color: #2f6b4a', 'set the title to something nice': '',
  'change the button text to Buy bread': '"Buy bread"', 'change le texte du bouton en Commander': '"Commander"', 'title: Good bread': '"Good bread"', 'titre : Bon pain': '"Bon pain"', 'mets le titre en bas': '', 'mets le titre en anglais': '', 'title: bigger': TITLE, 'the title, bigger': TITLE,
  // a thing that only says where, and what goes with a thing
  'remove the sentence under the title': 'lead display: none', 'enlève la phrase sous le titre': 'lead display: none', 'remove the line under the title': 'lead display: none', 'remove the prices from the list': 'price display: none', 'the button under the title in green': 'action background: #2f6b4a',
  'more space under the title': 'lead margin: 35px 0 46px | lead@mobile margin: 23px 0 29px', 'the address in the middle': 'foot text-align: center', 'a green button with white text': 'action background: #2f6b4a', 'je veux un bouton bleu avec un texte blanc': 'action background: #24557f', 'a yellow button with red text': 'action background: wheat | action color: #a8362a',
  // all the texts, and the letters alone
  'texte du bouton plus grand': 'action font-size: 22px', 'texte trop petit sur téléphone': 'page@mobile font-size: 22px | brand@mobile font-size: 23px | menu@mobile font-size: 18px | title@mobile font-size: 46px | lead@mobile font-size: 21px | heading@mobile font-size: 31px | number@mobile font-size: 49px | foot@mobile font-size: 17px',
  'the title is too long': '"Bread on Wednesday."', 'le titre est trop long': '"Bread on Wednesday."', 'less text': '"Bread on Wednesday." | "We mill our own wheat and bake it."', 'remove the text': '', 'ni roue ni prix': 'wheel display: none | price display: none',
  // a colour named as a thing, a page without colours, a drawing
  'change the yellow to blue': 'hero background: #24557f | hero color: paper', 'mets le jaune en bleu': 'hero background: #24557f | hero color: paper', 'replace the yellow with green': 'hero background: #2f6b4a | hero color: paper', 'I don’t like the yellow': 'hero background: #2f6b4a | hero color: paper', 'je n’aime pas le jaune': 'hero background: #2f6b4a | hero color: paper', 'the yellow button': 'action background: wheat | action color: ink', 'keep the yellow': '',
  'black and white': 'tokens wheat: #d2d2d2 | tokens flour: #ededed', 'noir et blanc': 'tokens wheat: #d2d2d2 | tokens flour: #ededed', 'title in black and white': '', 'the wheel in red': 'home.fletx:20 stroke: #a8362a | home.fletx:23 fill: #a8362a', 'la roue en rouge': 'home.fletx:20 stroke: #a8362a | home.fletx:23 fill: #a8362a', 'wheel in red on the phone': '',
  // one of the three requests, said otherwise
  'a dark mode': 'evening', 'plus sombre': 'evening', 'better on mobile': 'thumb', 'mieux avec le pouce': 'thumb', 'simpler': 'simpler', 'more contrast': 'detail color: ink', 'plus lisible': 'detail color: ink',
  // no answer
  'a carousel of testimonials': '', 'make it pop': '', 'hello': '', 'bigger': '', '': '', '<script>': '', '((((': '',
}
let wrong = 0; for (const [s, must] of Object.entries(SENTENCES)) { const is = written(s); if (is !== must) { wrong++; console.log(`FAIL "${s}"\n  must: ${must}\n  is:   ${is}`) } }
if (written('bigger', 'action') !== BUTTON) { wrong++; console.log('FAIL "bigger" with the button chosen') } if (!understand('bigger', F).which) { wrong++; console.log('FAIL "bigger" alone must ask which part') }
console.log(`${Object.keys(SENTENCES).length + 2} sentences, ${wrong} wrong`)

// Every colour on every ground, on both devices or one of them: with the cure, no text that could be read is lost.
let grounds = 0, lost = 0
for (const thing of ['band', 'button', 'foot', 'beige band', 'list', 'lines', 'page']) for (const colour of ['green', 'blue', 'red', 'pink', 'orange', 'purple', 'brown', 'yellow', 'black', 'white', 'beige']) for (const where of ['', ' on the phone', ' on the computer']) {
  const { pieces } = understand(`the ${thing} in ${colour}${where}`, F); if (!pieces.length) continue; grounds++; const G = pieces.reduce((f, p) => performAll(f, p.ops, p), F)
  for (const e of textsOf(G)) for (const phone of [false, true]) if (contrast(G, e, phone) < 4.5 && contrast(F, e, phone) >= 4.5) { lost++; console.log(`FAIL the ${thing} in ${colour}${where}: ${e.key} ${contrast(G, e, phone).toFixed(1)}`) }
}
console.log(`${grounds} grounds changed, ${lost} texts lost`); process.exitCode = wrong + lost ? 1 : 0
