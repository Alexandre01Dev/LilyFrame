// LilyFrame Web, under the first view: what the visitor receives, the code beside what it draws, what changes on the web.
import { choice } from '../design/choice/choice.js'

// The app shown beside its code: its folder, its two files in source/, and the styles worth showing. Another app: this line, nothing else.
const APP = 'app/', CODE = 'counter.fletx', STYLE = 'counter.moss', STYLES = ['number', 'action']

/** The same small counter: every file served, gzip level 9, headers left out. Vue and React on 26 December 2026, the others on the 27th. */
const SIZES = { hand: 1205, preact: 6446, lily: 12700, vue: 23009, svelte: 23765, react: 69419 }, SCALE = 70000
const T = {
  en: {
    size: 'What your visitor receives', sizeLead: 'The same small counter, written six ways. The shorter the bar, the less your visitor has to load.', bytes: 'bytes',
    names: { hand: 'Hand-written JavaScript', preact: 'Preact<small>11.3.0</small>', lily: 'LilyFrame<small>in .fletx</small>', vue: 'Vue<small>3.5.48</small>', svelte: 'Svelte<small>5.63.0</small>', react: 'React and React DOM<small>19.3.1</small>' },
    rank: 'LilyFrame is lighter than Vue, Svelte and React on this counter. Preact and hand-written JavaScript are smaller.',
    only: 'A LilyFrame page carries a small machine, written in JavaScript, that reads the compiled code. These numbers are for this counter, not for a large application, and they say nothing about speed.',
    how: 'Measured on 27 December 2026, Vue and React the day before. Every file served, compressed with gzip level 9, headers not counted. All six counters pass the same gestures.',
    code: 'One project', codeLead: 'What you see here comes from this code. The same code makes the app and the page.', app: 'The app, running', file: 'File', whole: 'The whole file', part: 'Just the extract', lost: 'The file did not answer. Reload the page to read it.',
    tied: 'Thin lines tie the code to what it draws in the app.',
    build: 'This command turns it into a site: one page, one style sheet and two JavaScript files, which any file host can serve.',
    change: 'What changes on the web', asApp: 'As an app', asPage: 'On the web',
    rows: [['Who draws', 'LilyFrame', 'The visitor’s browser'], ['The rendering engine', 'It ships with the app', 'Nothing to ship: your visitor already has a browser'], ['The files and programs on the machine', 'Yes, if the app asks and the user agrees', 'No'], ['The window', 'Its own', 'A tab']],
    so: 'So on the web, the result depends on each person’s browser, as with any site.', compare: 'Compare the app with Electron and Tauri',
  },
  fr: {
    size: 'Ce que votre visiteur reçoit', sizeLead: 'Le même petit compteur, écrit de six façons. Plus la barre est courte, moins votre visiteur a de choses à charger.', bytes: 'octets',
    names: { hand: 'JavaScript écrit à la main', preact: 'Preact<small>11.3.0</small>', lily: 'LilyFrame<small>en .fletx</small>', vue: 'Vue<small>3.5.48</small>', svelte: 'Svelte<small>5.63.0</small>', react: 'React et React DOM<small>19.3.1</small>' },
    rank: 'LilyFrame est plus léger que Vue, Svelte et React sur ce compteur. Preact et le JavaScript écrit à la main sont plus petits.',
    only: 'La page LilyFrame contient une petite machine en JavaScript, qui lit le code compilé. Ces chiffres valent pour ce compteur, pas pour une grande application, et ne disent rien de la vitesse.',
    how: 'Mesuré le 27 décembre 2026, Vue et React la veille. Tous les fichiers livrés, compressés en gzip niveau 9, sans compter les en-têtes. Les six compteurs passent les mêmes gestes.',
    code: 'Un seul projet', codeLead: 'Ce que vous voyez ici vient de ce code. Le même code sert à l’app et à la page.', app: 'L’app, en marche', file: 'Fichier', whole: 'Tout le fichier', part: 'Juste l’extrait', lost: 'Le fichier n’a pas répondu. Rechargez la page pour le lire.',
    tied: 'Des traits fins relient le code à ce qu’il dessine dans l’app.',
    build: 'Cette commande en fait un site : une page, une feuille de style et deux fichiers JavaScript, que tout hébergeur de fichiers sait servir.',
    change: 'Ce qui change sur le web', asApp: 'En app', asPage: 'Sur le web',
    rows: [['Qui dessine', 'LilyFrame', 'Le navigateur du visiteur'], ['Le moteur de rendu', 'Il part avec l’app', 'Rien à livrer : le visiteur a déjà son navigateur'], ['Les fichiers et les programmes de la machine', 'Oui, si l’app le demande et que l’utilisateur accepte', 'Non'], ['La fenêtre', 'La sienne', 'Un onglet']],
    so: 'Sur le web, le rendu dépend donc du navigateur de chacun, comme pour tout site.', compare: 'Comparer l’app à Electron et Tauri',
  },
}

export function more(main, { lang = 'en', calm = false } = {}) {
  const t = T[lang] ?? T.en, { format } = new Intl.NumberFormat(lang === 'fr' ? 'fr-FR' : 'en-GB')
  main.insertAdjacentHTML('beforeend', `<section class="web-size" id="size"><h2 id="web-size-name">${t.size}</h2><p class="lead">${t.sizeLead}</p>
<ul class="compare" role="list" aria-labelledby="web-size-name" style="--max:${SCALE}"><li class="scale" aria-hidden="true"><span>0</span><b>${format(SCALE)} ${t.bytes}</b></li>
${Object.entries(SIZES).map(([k, v]) => `<li${k === 'lily' ? ' class="ours"' : ''} style="--v:${v}"><span class="name">${t.names[k]}</span><i class="bar"></i><b>${format(v)} ${t.bytes}</b></li>`).join('')}</ul>
<div class="web-plain"><p>${t.rank}</p><p>${t.only}</p></div><p class="measured">${t.how}</p></section>
<section class="web-code" id="code"><div class="web-words"><h2>${t.code}</h2><p class="lead">${t.codeLead}</p></div>
<div class="web-tools"><div class="choice" role="radiogroup" aria-label="${t.file}">${[CODE, STYLE].map((f, i) => `<button type="button" role="radio" data-v="${f}" aria-checked="${!i}" tabindex="${i ? -1 : 0}">${f}</button>`).join('')}</div><button type="button" class="link">${t.whole}</button></div>
<div class="panel"><iframe src="${APP}?lang=${lang}" title="${t.app}" loading="lazy"></iframe><pre class="web-text"></pre><svg class="web-ties" aria-hidden="true"></svg><p class="aloud"></p></div>
<p class="web-command"><code>frog build --target web ${CODE} -o site</code></p><p class="web-out">${t.build}</p></section>
<section class="web-change" id="change"><h2 id="web-change-name">${t.change}</h2>
<table role="table" aria-labelledby="web-change-name"><thead role="rowgroup"><tr role="row"><td role="cell"></td><th role="columnheader" scope="col"><span class="web-as-app"><i></i><i></i><i></i>${t.asApp}</span></th><th role="columnheader" scope="col"><span class="web-as-page"><b>${t.asPage}</b></span></th></tr></thead>
<tbody role="rowgroup">${t.rows.map(([what, app, page]) => `<tr role="row"><th role="rowheader" scope="row">${what}</th><td role="cell">${app}</td><td role="cell">${page}</td></tr>`).join('')}</tbody></table>
<div class="web-end"><p>${t.so}</p><a class="button" href="../compare/?lang=${lang}">${t.compare}</a></div></section>`)
  code(main.querySelector('.web-code'), t, calm)
  // these views come after the page: a link straight to one of them has to be followed again
  if (['#size', '#code', '#change'].includes(location.hash)) main.querySelector(location.hash).scrollIntoView({ behavior: 'instant' })
}

/** The extract of each file, or nothing when it is not found: the first component, and the styles named above. */
function extracts(source, style) {
  const styles = STYLES.map(n => style.match(new RegExp(`^style ${n} \\{(?:.*\\}$|\\n[^]*?^\\})`, 'm'))?.[0])
  return { [CODE]: source.match(/^(?:export )?fun \w+\([^\n]*\): Node \{\n[^]*?^\}/m)?.[0], [STYLE]: styles.every(Boolean) && styles.join('\n') }
}

/** What each line of the extract draws, in the app: the n-th line of a class goes to its n-th element, a style and its variants to the first element that has them. What only holds other parts is not tied. */
function drawnBy(lines, page) {
  const times = {}; let style = ''
  return lines.map(l => {
    let e = null; const [, name, own, variant] = l.textContent.match(/class=\{s\.(\w+)|^style (\w+)|^variant (\w+)/) ?? []
    if (own) style = own
    if (name) e = page.querySelectorAll(`.moss-${name}`)[(times[name] = (times[name] ?? -1) + 1)]
    else if (own || variant) e = page.querySelector(own ? `.moss-${own}` : `.moss-${style}-${variant}`)
    return e?.querySelector('[class*="moss-"]') ? null : e
  })
}

/** Where a tie ends: beside a button or a text, in the middle of a small drawing, on the outline of a large one. */
function end(e) {
  if (e.getPointAtLength) {
    const r = e.getBoundingClientRect(); if (r.width < 40 && r.height < 40) return [r.left + r.width / 2, r.top + r.height / 2]
    const all = e.getTotalLength(), at = e.getScreenCTM(), best = Array.from({ length: 60 }, (_, i) => e.getPointAtLength(all * i / 60).matrixTransform(at)).reduce((a, b) => b.y - b.x * .3 < a.y - a.x * .3 ? b : a)
    return [best.x, best.y]
  }
  const words = e.ownerDocument.createRange(); words.selectNodeContents(e)
  const r = (e.matches('button') ? e : words).getBoundingClientRect(); return [r.right + 9, r.top + r.height / 2]
}

/** The real app and its real source: an extract with its lines tied to what they draw, or the whole file. */
function code(root, t, calm) {
  const panel = root.querySelector('.panel'), app = root.querySelector('iframe'), text = root.querySelector('.web-text'), ties = root.querySelector('.web-ties'), all = root.querySelector('.web-tools .link'), said = root.querySelector('.aloud')
  const side = matchMedia('(min-width:901px)'), read = f => fetch(new URL(`${APP}source/${f}`, import.meta.url)).then(r => r.ok ? r.text() : Promise.reject(new Error(`${f}: ${r.status}`)))
  let file = CODE, full = false, seen = calm, files, short

  function show() {
    text.innerHTML = `<code>${(!full && short[file] || files[file].trimEnd()).split('\n').map(l => line(l, file)).join('')}</code>`
    const slides = full || !short[file]; text.classList.toggle('web-whole', slides); text.scrollTop = 0; all.textContent = full ? t.part : t.whole; all.hidden = !short[file]
    // only what scrolls is a stop for the keyboard
    if (slides) { text.tabIndex = 0; text.setAttribute('role', 'region'); text.setAttribute('aria-label', file) } else for (const a of ['tabindex', 'role', 'aria-label']) text.removeAttribute(a)
    tie(true)
  }

  function tie(fresh) {
    const page = app.contentDocument, from = panel.getBoundingClientRect(), frame = app.getBoundingClientRect(), left = text.getBoundingClientRect().left - from.left - 12, lines = [...text.querySelectorAll('.web-line')], paths = []
    if (page && side.matches && !text.classList.contains('web-whole')) drawnBy(lines, page).forEach((e, i) => {
      if (!e) return
      const at = lines[i].firstElementChild.getClientRects()[0], [x, y] = end(e), row = at.top + at.height / 2 - from.top, edge = frame.right - from.left
      paths.push([[at.left - from.left - 12, row], [left, row], [edge, frame.top + y - from.top], [frame.left + x - from.left, frame.top + y - from.top]].map(p => p.map(n => n.toFixed(1))))
    })
    if (fresh || ties.childElementCount !== paths.length) ties.innerHTML = '<g><path pathLength="1"/><circle r="3.5"/></g>'.repeat(paths.length)
    paths.forEach((p, i) => { const [path, dot] = ties.children[i].children; path.setAttribute('d', `M${p.join('L')}`); dot.setAttribute('cx', p[3][0]); dot.setAttribute('cy', p[3][1]) })
    said.textContent = paths.length ? t.tied : ''
    if (fresh && seen) { ties.classList.remove('web-drawn'); ties.getBoundingClientRect(); ties.classList.add('web-drawn') }
  }

  choice(root.querySelector('.choice'), v => { file = v; if (files) show() })
  all.addEventListener('click', () => { if (files) { full = !full; show() } })
  Promise.all([read(CODE), read(STYLE)]).then(([source, style]) => {
    files = { [CODE]: source, [STYLE]: style }; short = extracts(source, style); show()
    // the ends follow the app: its size, and a text that grows
    const follow = () => { tie(true); new MutationObserver(() => tie(false)).observe(app.contentDocument.body, { childList: true, characterData: true, subtree: true }) }
    if (app.contentDocument?.querySelector('main')) follow(); app.addEventListener('load', follow)
    side.addEventListener('change', () => tie(false)); new ResizeObserver(() => tie(false)).observe(panel); document.fonts.ready.then(() => tie(false))
    // the ties are drawn from the code to the app, once on arrival, then at each change of file
    if (!calm) new IntersectionObserver((l, eye) => { if (!l.some(e => e.isIntersecting)) return; eye.disconnect(); seen = true; ties.classList.add('web-drawn') }, { threshold: .7 }).observe(panel)
  }).catch(e => { console.error(e); all.hidden = true; text.classList.add('web-lost'); text.textContent = t.lost })
}

const safe = s => s.replace(/[&<>]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;' })[c])
const FLETX = /(?<note>\/\/.*)|(?<value>"[^"]*"|\b\d+(?:\.\d+)?\b)|(?<name><\/\w+|(?<!\w)<[A-Za-z]\w*|\b(?:include|as|store|const|fun|export|return|state|if|else|for|in|true|false)\b)/g
const MOSS = /(?<note>\/\/.*)|(?<value>#[0-9A-F]{6,8}\b|(?<=: )[^;{}]+)|(?<name>^\s*(?:tokens|page|style \w+)|variant \w+|:\w+(?= \{))/g
/** One line of source, coloured as on the home page: the names in pink, the values in cream, a colour with its swatch. */
function line(source, file) {
  const indent = source.match(/^ */)[0].length, words = source.slice(indent); let html = '', last = 0
  for (const m of words.matchAll(file === STYLE ? MOSS : FLETX)) {
    const { note, value, name } = m.groups
    html += safe(words.slice(last, m.index)) + (note ? `<em>${safe(note)}</em>` : name ? `<i>${safe(name)}</i>` : `<b>${safe(value).replace(/#[0-9A-F]{6,8}\b/gi, c => `<span class="web-colour"><s style="background:${c}"></s>${c}</span>`)}</b>`); last = m.index + m[0].length
  }
  return `<span class="web-line" style="--in:${indent}"><span>${html + safe(words.slice(last)) || ' '}</span></span>`
}
