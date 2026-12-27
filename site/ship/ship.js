// Compile and ship. The first view: a real app in its window, which comes apart into the two things one hands over. The picture is FrogLight's (app/build.sh).
// Below, the home page's own two sections, not copies: the code in its layers with the three steps, then the same interface opened twice.
import { nav } from '../nav/nav.js'
import { compile } from '../home/sections/compile/compile.js'
import { race } from '../home/sections/race/race.js'
const lang = document.documentElement.lang === 'fr' ? 'fr' : 'en', main = document.querySelector('main'), calm = matchMedia('(prefers-reduced-motion: reduce)').matches
const t = {
  en: {
    page: 'Compile and ship', about: 'Two things make an application: yours, in one file, and FrogLight, which opens it.',
    title: 'What do you hand over?', lead: 'Two things make an application: yours, in one file, and FrogLight, which opens it.', whole: 'See the app', apart: 'See the two parts', weigh: 'Compare the weight',
    name: 'Notebook', shot: 'The app Notebook: a pink lotus on a white sheet, five inks under it, a Save button',
    file: 'Your part: the page, its picture, its typeface and your program.', light: 'The other part: it opens the window and draws your app in it.',
    note: 'A real app, written in Froglet. The picture is what FrogLight drew when it opened app.lfb.',
  },
  fr: {
    page: 'Compiler et livrer', about: 'Deux choses font une application\u00a0: la vôtre, dans un fichier, et FrogLight, qui l’ouvre.',
    title: 'Qu’est-ce que vous livrez\u00a0?', lead: 'Deux choses font une application\u00a0: la vôtre, dans un fichier, et FrogLight, qui l’ouvre.', whole: 'Voir l’app', apart: 'Voir les deux parts', weigh: 'Comparer le poids',
    name: 'Carnet', shot: 'L’app Carnet\u00a0: un lotus rose sur une feuille blanche, cinq encres dessous, un bouton Enregistrer',
    file: 'Votre part\u00a0: la page, son image, sa police et votre programme.', light: 'L’autre part\u00a0: il ouvre la fenêtre et y dessine votre app.',
    note: 'Une vraie app, écrite en Froglet. L’image est ce que FrogLight a dessiné en ouvrant app.lfb.',
  },
}[lang]
document.title = t.page; document.querySelector('meta[name=description]').content = t.about; nav({ lang, here: 'ship' }); main.className = 'ship'
main.innerHTML = `<section class="ship-top"><div><h1>${t.title}</h1><p class="lead">${t.lead}</p><p class="ship-ways"><button type="button" class="button main">${t.whole}</button><a class="link" href="../compare/?lang=${lang}#ship">${t.weigh}</a></p></div>
<figure><div class="ship-panel"><div class="ship-app"><div class="ship-window"><p><i></i><i></i><i></i>${t.name}</p></div><img class="ship-page" src="app/notebook.${lang}.png" width="1440" height="960" alt="${t.shot}"></div>
<ul class="ship-parts"><li><b>app.lfb</b><span>${t.file}</span></li><li><b>FrogLight</b><span>${t.light}</span></li></ul></div><figcaption>${t.note}</figcaption></figure></section>
<section id="layers"></section><section id="before"></section>`
compile(main.querySelector('#layers'), { lang }); race(main.querySelector('#before'), { lang })

const panel = main.querySelector('.ship-panel'), button = main.querySelector('.ship-ways button')
const close = on => { panel.classList.toggle('ship-whole', on); button.textContent = on ? t.apart : t.whole }
let clock = 0
button.addEventListener('click', () => { clearTimeout(clock); close(!panel.classList.contains('ship-whole')) })
// it arrives as the app one sees, then comes apart, once
if (!calm) { panel.classList.add('ship-still'); close(true); panel.getBoundingClientRect(); panel.classList.remove('ship-still'); clock = setTimeout(() => close(false), 1100) }
