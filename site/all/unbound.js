// The whole page of Unbound as it stands: the computer, then the sections of the team (computer/page/), each in its latest state.
import { bar } from '../computer/page/bar.js'
import { under } from '../computer/page/page.js'
import { machine } from '../computer/machine.js'
import { strings } from '../computer/strings.js'
import { tag } from './draft.js'

const $ = what => document.querySelector(what), lang = document.documentElement.lang === 'fr' ? 'fr' : 'en', t = strings[lang]
if (/iPhone|iPod/.test(navigator.userAgent)) $('meta[name=viewport]').content += ',maximum-scale=1'
tag()
bar($('.site-bar'), $('.site-foot'), { lang, home: '../../home/' })
let first = null
if (new URLSearchParams(location.search).has('under')) $('.pond').remove()
else {
  $('h1').textContent = t.title; $('.sentence').textContent = t.sentence; $('.state').textContent = t.state; $('.note').textContent = t.note; $('.machine img').alt = t.picture
  first = machine($('.pond'), { lang, words: t })
}
window.all = under($('.rest'), { lang, first, firstPlace: $('.pond') })
window.whole = { ready: true }
