// Create an app: one task list from the first view to the last. It is a real one, written in Froglet and compiled by frog (app/).
// The page « Written in Froglet » (../froglet/, <html data-page="froglet">) is made here too: the home page's frog first and whole, then the list and its code.
import { nav } from '../nav/nav.js'
import { host } from '../home/host.js'
import { choice } from '../design/choice/choice.js'
import { code, hold, ready } from './code.js'

const lang = document.documentElement.lang === 'fr' ? 'fr' : 'en', alone = document.documentElement.dataset.page === 'froglet', main = document.querySelector('main'), calm = matchMedia('(prefers-reduced-motion: reduce)').matches
// The commands are those of lessons 1 and 13 of the documentation, with this list's folder and size. The message is frog's own, for this row.fletx.
const HTML = ['froglight --site tasks --size 480x360'], FROGLET = ['frog build --target web tasks/tasks.fletx -o out', 'froglight --site out --page tasks.html --size 480x360']
const WRONG = `error FLET1290: Function 's.row' has no parameter named '<i>dnoe</i>'. Did you mean '<b>done</b>'?
8 |     return &lt;li class={s.row(<i>dnoe</i>: task.done)}>`
const t = {
  en: {
    page: 'Create an app with LilyFrame', about: 'A task list in three files. Tick a task, and only what changes is drawn again.', name: 'Tasks',
    title: 'One app, three files.', lead: 'The screen, a row, the colours: that is the whole list. Tick a task, and the number left follows.', code: 'See the code', start: 'HTML or Froglet?',
    files: [['tasks.fletx', 'the screen'], ['row.fletx', 'a row'], ['tasks.moss', 'the colours']], note: 'A real Froglet app, running in this page.',
    follows: 'Tick a task, the rest follows.', followsLead: 'Only what changes is drawn again: the row, and the number.', file: 'File', whole: 'The whole file', part: 'Just the extract', lost: 'Reload the page to read the file.',
    does: { called: () => 'the box calls it', sent: () => 'the button calls it', changes: () => 'changes', counts: l => `counts again: ${l.left}`, row: l => l.why === 'add' ? 'a row arrives' : 'redrawn', number: () => 'redrawn', ticked: l => l.done ? 'you tick' : 'you untick', box: () => 'follows', variant: l => l.done ? 'put on the row' : 'taken off the row' },
    said: l => `${l.why === 'add' ? 'A row arrives' : 'The row is drawn again'}, and the number is drawn again: ${l.left} left. The lines that did it are lit in the code.`,
    site: 'See the Froglet site', siteSoon: 'The Froglet site, coming soon', pond: 'Written in Froglet, the language of LilyFrame', pondAbout: 'A file of code and the pond it draws, side by side. Change a value, the pond follows.',
    now: 'Your turn: change a value in the code, and the pond follows.',
    begin: 'HTML or Froglet?', pick: 'What you write', soon: 'Coming soon', html: 'Keep your tags, your CSS and your JavaScript. Nothing to compile: FrogLight opens the folder in its own window.', froglet: 'The same tags, and names that are checked. frog makes the page, FrogLight opens it.', wrong: 'A misspelt name does not compile, and frog suggests the nearest one.',
    shot: 'Picture of the list as LilyFrame draws it: Today, three tasks, one of them ticked, 2 left', both: 'A picture of what LilyFrame draws. It is the same, whichever you write.',
  },
  fr: {
    page: 'Créer une application avec LilyFrame', about: 'Une liste de tâches en trois fichiers. Cochez une tâche\u00a0: seul ce qui change est redessiné.', name: 'Tâches',
    title: 'Une app, trois fichiers.', lead: 'L’écran, une ligne, les couleurs\u00a0: voilà toute la liste. Cochez une tâche, le nombre qui reste suit.', code: 'Voir le code', start: 'Du HTML ou du Froglet\u00a0?',
    files: [['tasks.fletx', 'l’écran'], ['row.fletx', 'une ligne'], ['tasks.moss', 'les couleurs']], note: 'Une vraie app en Froglet, en marche dans cette page.',
    follows: 'Cochez une tâche, le reste suit.', followsLead: 'Seul ce qui change est redessiné\u00a0: la ligne et le nombre.', file: 'Fichier', whole: 'Tout le fichier', part: 'Juste l’extrait', lost: 'Rechargez la page pour lire le fichier.',
    does: { called: () => 'la case l’appelle', sent: () => 'le bouton l’appelle', changes: () => 'change', counts: l => `se recompte\u00a0: ${l.left}`, row: l => l.why === 'add' ? 'une ligne arrive' : 'redessinée', number: () => 'redessiné', ticked: l => l.done ? 'vous cochez' : 'vous décochez', box: () => 'suit', variant: l => l.done ? 'mis sur la ligne' : 'enlevé de la ligne' },
    said: l => `${l.why === 'add' ? 'Une ligne arrive' : 'La ligne est redessinée'}, et le nombre est redessiné\u00a0: ${l.left} à faire. Les lignes qui ont travaillé sont éclairées dans le code.`,
    site: 'Voir le site de Froglet', siteSoon: 'Le site de Froglet, bientôt', pond: 'Écrit en Froglet, le langage de LilyFrame', pondAbout: 'Un fichier de code et l’étang qu’il dessine, côte à côte. Changez une valeur, l’étang suit.',
    now: 'À vous\u00a0: changez une valeur dans le code, l’étang suit.',
    begin: 'Du HTML ou du Froglet\u00a0?', pick: 'Ce que vous écrivez', soon: 'Bientôt', html: 'Gardez vos balises, votre CSS et votre JavaScript. Rien à compiler\u00a0: FrogLight ouvre le dossier dans sa propre fenêtre.', froglet: 'Les mêmes balises, et des noms vérifiés. frog fabrique la page, FrogLight l’ouvre.', wrong: 'Un nom mal écrit ne compile pas, et frog propose le plus proche.',
    shot: 'Image de la liste dessinée par LilyFrame\u00a0: Aujourd’hui, trois tâches dont une cochée, 2 à faire', both: 'Une image de ce que LilyFrame dessine. C’est la même, que vous écriviez l’un ou l’autre.',
  },
}[lang]
document.title = alone ? t.pond : t.page; document.querySelector('meta[name=description]').content = alone ? t.pondAbout : t.about; nav({ lang, here: alone ? 'froglet' : 'create' }); main.className = 'create'

const windowOf = inside => `<div class="window create-window"><p class="bar"><i></i><i></i><i></i><b>${t.name}</b></p>${inside}</div>`, app = windowOf(`<iframe src="../create/app/${lang}/out/tasks.html" title="${t.name}"></iframe>`)
const options = (l, name) => `<div class="choice" role="radiogroup" aria-label="${name}">${l.map(([v, word], i) => `<button type="button" role="radio" data-v="${v}" aria-checked="${!i}" tabindex="${i ? -1 : 0}">${word}</button>`).join('')}</div>`
const commands = l => `<div class="create-terminal"><small>${t.soon}</small>${l.map(c => `<code>${c}</code>`).join('')}</div>`
const top = `<section class="create-top"><div><h1>${t.title}</h1><p class="lead">${t.lead}</p><p class="ways"><a class="button main" href="#code">${t.code}</a><a class="link" href="#start">${t.start}</a></p></div>
<figure class="create-app"><ul class="create-files" role="list">${t.files.map(([f, what]) => `<li><a href="#code" data-file="${f}"><b>${f}</b> <span>${what}</span></a></li>`).join('')}</ul>${app}<figcaption>${t.note}</figcaption></figure></section>`, listed = `<section class="create-code" id="code"><div class="create-words"><h2>${t.follows}</h2><p class="lead">${t.followsLead}</p></div>
<div class="create-tools">${options(t.files.map(([f]) => [f, f]), t.file)}<button type="button" class="link" hidden>${t.whole}</button></div>
${app}<pre class="create-text"></pre><div class="create-rings" aria-hidden="true"></div><svg class="create-tie" aria-hidden="true"><path pathLength="1"/></svg><p class="aloud" aria-live="polite"></p></section>`, begin = `<section class="create-start" id="start"><div><h2>${t.begin}</h2>${options([['html', 'HTML'], ['froglet', 'Froglet']], t.pick)}
<div class="create-ways"><div data-way="html"><p>${t.html}</p>${commands(HTML)}</div><div data-way="froglet" class="create-off"><p>${t.froglet}</p>${commands(FROGLET)}<p>${t.wrong}</p><pre class="create-wrong">${WRONG}</pre></div></div></div>
<figure>${windowOf(`<img src="../create/app/${lang}/window.png" width="960" height="720" alt="${t.shot}" loading="lazy">`)}<figcaption>${t.both}</figcaption></figure></section>`
const frog = '<section id="froglet"></section>'; main.innerHTML = alone ? frog + listed + begin : `${top}${listed}<p class="create-now">${t.now}</p>${frog}${begin}`

const list = code(main.querySelector('.create-code'), { t, calm, from: new URL(`app/${lang}/tasks/`, import.meta.url) })
for (const f of main.querySelectorAll('iframe')) ready(f, () => hold(f))
for (const a of main.querySelectorAll('[data-file]')) a.addEventListener('click', () => list.pick(a.dataset.file))
choice(main.querySelector('.create-start .choice'), v => { for (const e of main.querySelectorAll('[data-way]')) e.classList.toggle('create-off', e.dataset.way !== v) })
// On its own page the pond leads to the site of the language, once froglet.run answers: until then it is only named. (Its workshop, Ribbit, opens from files that stand beside that site: its button stays away.)
const ONLINE = false
// the frog and its code: the home page's own section, as it is there
const pond = main.querySelector('#froglet'); host(pond, './sections/froglet/froglet', 'froglet', { lang }).then(() => { if (!alone) return; const h = pond.querySelector('h2'); if (h) { h.setAttribute('role', 'heading'); h.setAttribute('aria-level', 1) } const out = pond.querySelector('.learn'), large = pond.querySelector('.large'); if (out) { out.href = `https://froglet.run/${lang}/`; out.textContent = ONLINE ? t.site : t.siteSoon } if (!ONLINE) { out?.removeAttribute('href'); out?.classList.add('soon'); pond.querySelector('.froglet-name')?.removeAttribute('href') } if (large) large.style.display = 'none' }).catch(e => { pond.hidden = true; main.querySelector('.create-now')?.remove(); console.warn('froglet: not shown,', e) })
if (['#code', '#start'].includes(location.hash)) main.querySelector(location.hash).scrollIntoView({ behavior: 'instant' })
