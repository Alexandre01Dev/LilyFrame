// Every figure, in real tables, for whoever wants to check. The rows of the two choices are lit; the smallest measured value of a column is underlined, whoever it belongs to.
import { CHAT, GAME, HELLO, VSCODE, known, megabytes } from './data.js'
/** A small service that macOS starts beside each app, read only once, so left out of the figures. MB of 1,048,576 bytes. */
const BESIDE = { ours: 11, electron: 3 }
const H = '\u00a0', size = (v, lang) => megabytes(v, lang), whole = (v, lang) => megabytes(v, lang, true), ms = v => v + H + 'ms', plain = v => String(v)
const WORDS = {
  en: {
    title: 'All the figures', lead: 'The measurements, app by app, and how they were made.', soon: 'Being measured', none: 'Not measured', least: 'the smallest', app: 'App',
    chat: 'The same small chat, on macOS', columns: { memory: 'Memory', graphics: 'of which graphics', disk: 'Disk', opening: 'Opening', answer: 'Response time', processes: 'Processes', by: 'Drawn by' },
    names: { froglet: ['LilyFrame', 'without JavaScript'], quickjs: ['LilyFrame', 'with QuickJS'], unbound: ['LilyFrame Unbound', 'with V8'], electron: ['Electron\u00a044', ''], tauri: ['Tauri\u00a02.12', ''], cef: ['CEF\u00a0127', '2024'] },
    by: { ours: 'its own engine', electron: 'its own Chromium', tauri: 'the WebKit of macOS', cef: 'its own Chromium' },
    processes: '<b>More processes is not a flaw.</b> In Electron they also keep pages apart from each other, which LilyFrame does not do yet.', key: 'Underlined: the smallest value measured so far in the column.',
    how: ['M1\u00a0Pro Mac, 16\u00a0GB, macOS\u00a027, 27\u00a0December\u00a02026. Window open, ten seconds at rest, five runs, the middle one is kept. Electron comes from an installed app, CEF\u00a0127 is the one OBS ships.', 'For Tauri, the three WebKit processes that macOS starts are counted; without them, the memory is 29.3\u00a0MB.',
      `Not counted: a small service that macOS starts beside each app, read only once, ${whole(BESIDE.ours, 'en')} for LilyFrame, 5.5\u00a0MB for Tauri and ${whole(BESIDE.electron, 'en')} for Electron.`, 'LilyFrame Unbound runs the JavaScript page here, without Node. It is not an Electron app.', 'Memory is in MB of 1,048,576\u00a0bytes, disk in MB of a million bytes.'],
    hello: ['“Hello World!” on Windows\u00a011', 'A page with two words. 6\u00a0December\u00a02026, ten seconds at rest, windows hidden, one run.', 'Electron\u00a045'],
    code: ['VS\u00a0Code', 'Memory and processes: Mac, night of 29 to 30\u00a0November\u00a02026, Unbound with an ordinary Node. Click: Windows, 9 and 10\u00a0December\u00a02026, with two different tools.', 'A click'],
    game: ['The same game screen', 'A life bar and a bag, in LilyFrame both times. Mac, 23\u00a0December\u00a02026.', 'Compiled in Froglet', 'With JavaScript'], to: ' to ',
  },
  fr: {
    title: 'Tous les chiffres', lead: 'Les mesures, app par app, et comment elles ont été faites.', soon: 'Mesure en cours', none: 'Pas mesuré', least: 'le plus petit', app: 'App',
    chat: 'Le même petit chat, sur macOS', columns: { memory: 'Mémoire', graphics: 'dont graphismes', disk: 'Disque', opening: 'Ouverture', answer: 'Temps de réponse', processes: 'Processus', by: 'Qui dessine' },
    names: { froglet: ['LilyFrame', 'sans JavaScript'], quickjs: ['LilyFrame', 'avec QuickJS'], unbound: ['LilyFrame Unbound', 'avec V8'], electron: ['Electron\u00a044', ''], tauri: ['Tauri\u00a02.12', ''], cef: ['CEF\u00a0127', '2024'] },
    by: { ours: 'son propre moteur', electron: 'son Chromium', tauri: 'le WebKit de macOS', cef: 'son Chromium' },
    processes: '<b>Avoir plus de processus n’est pas un défaut.</b> Chez Electron, ils servent aussi à isoler les pages, ce que LilyFrame ne fait pas encore.', key: 'Souligné\u00a0: la plus petite valeur mesurée jusqu’ici dans la colonne.',
    how: ['Mac M1\u00a0Pro, 16\u00a0Go, macOS\u00a027, 27\u00a0décembre\u00a02026. Fenêtre ouverte, dix secondes au repos, cinq essais, on garde celui du milieu. Electron est repris d’une app installée, CEF\u00a0127 est celui d’OBS.', 'Pour Tauri, les trois processus de WebKit que macOS lance sont comptés\u00a0; sans eux, la mémoire est de 29,3\u00a0Mo.',
      `Pas compté\u00a0: un petit service que macOS lance à côté de chaque app, lu une seule fois, ${whole(BESIDE.ours, 'fr')} pour LilyFrame, 5,5\u00a0Mo pour Tauri et ${whole(BESIDE.electron, 'fr')} pour Electron.`, 'LilyFrame Unbound fait ici tourner la page JavaScript, sans Node. Ce n’est pas une app Electron.', 'La mémoire est en Mo de 1\u00a0048\u00a0576\u00a0octets, le disque en Mo d’un million d’octets.'],
    hello: ['«\u00a0Hello World!\u00a0» sous Windows\u00a011', 'Une page de deux mots. 6\u00a0décembre\u00a02026, dix secondes au repos, fenêtres masquées, un essai.', 'Electron\u00a045'],
    code: ['VS\u00a0Code', 'Mémoire et processus\u00a0: Mac, nuit du 29 au 30\u00a0novembre\u00a02026, Unbound avec un Node ordinaire. Clic\u00a0: Windows, 9 et 10\u00a0décembre\u00a02026, avec deux outils différents.', 'Un clic'],
    game: ['Le même écran de jeu', 'Une barre de vie et un sac, dans LilyFrame les deux fois. Mac, 23\u00a0décembre\u00a02026.', 'Compilé en Froglet', 'Avec JavaScript'], to: ' à ',
  },
}
const APPS = ['froglet', 'quickjs', 'unbound', 'electron', 'tauri', 'cef'], SHOWN = { memory: size, graphics: size, disk: size, opening: ms, answer: ms, processes: plain }

export function table(root, { lang }) {
const t = WORDS[lang], $ = s => root.querySelector(s)
const name = ([a, b]) => `<th scope="row">${a}${b ? ` <small>${b}</small>` : ''}</th>`, head = (first, cells) => `<thead><tr><th scope="col">${first}</th>${cells.map(c => `<th scope="col">${c}</th>`).join('')}</tr></thead>`
/** One cell. How many processes there are is not a contest: the smallest is not marked there. */
const cell = (k, v, all, show) => known(v) ? k !== 'processes' && v === Math.min(...all.filter(known)) ? `<td class="table-least"><u>${show(v, lang)}</u><span class="aloud">, ${t.least}</span></td>` : `<td>${show(v, lang)}</td>` : ''
/** The cells of an app. Neighbours without a figure are one cell: the word is written once. */
const cells = (row, rows, show) => {
  const keys = Object.keys(show); let out = ''
  for (let i = 0; i < keys.length;) {
    const k = keys[i], v = row[k]
    if (known(v)) { out += cell(k, v, rows.map(r => r[k]), show[k]); i++; continue }
    let n = 1; while (i + n < keys.length && row[keys[i + n]] === v) n++
    out += `<td class="table-word"${n > 1 ? ` colspan="${n}"` : ''}><span>${v === 'soon' ? t.soon : t.none}</span></td>`; i += n
  }
  return out
}
const small = ([title, how], columns, rows, show) => `<table><caption><b>${title}</b> <small>${how}</small></caption>${head(t.app, columns)}<tbody>${rows.map(([who, row]) => `<tr>${name(who)}${cells(row, rows.map(r => r[1]), show)}</tr>`).join('')}</tbody></table>`
const c = t.columns, code = who => ({ memory: VSCODE.memory[who], processes: VSCODE.processes[who], click: VSCODE.click[who] }), range = ([a, b]) => a + t.to + ms(b)
root.innerHTML = `<h2>${t.title}</h2><p class="lead">${t.lead}</p>
<div class="table-scroll"><table class="table-chat"><caption id="table-chat"><b>${t.chat}</b></caption>${head(t.app, Object.values(c))}<tbody></tbody></table></div>
<div class="table-notes"><div><p class="table-why">${t.processes}</p><p>${t.key}</p></div><ul>${t.how.map(l => `<li>${l}</li>`).join('')}</ul></div>
<div class="table-more">${small(t.hello, [c.memory, c.disk], [[t.names.quickjs, HELLO.quickjs], [[t.hello[2]], HELLO.electron]], { memory: size, disk: size })}
${small(t.code, [c.memory, c.processes, t.code[2]], [[['LilyFrame Unbound'], code('unbound')], [['Electron'], code('electron')]], { memory: whole, processes: plain, click: ms })}
<table><caption><b>${t.game[0]}</b> <small>${t.game[1]}</small></caption>${head('Version', [c.opening])}<tbody><tr>${name([t.game[2]])}<td class="table-least"><u>${range(GAME.froglet)}</u><span class="aloud">, ${t.least}</span></td></tr><tr>${name([t.game[3]])}<td>${range(GAME.script)}</td></tr></tbody></table></div>`
// the large table is a stop for the keyboard only where it scrolls
const zone = $('.table-scroll'), body = zone.querySelector('tbody')
new ResizeObserver(() => { const more = zone.scrollWidth > zone.clientWidth + 1; for (const [k, v] of [['tabindex', '0'], ['role', 'region'], ['aria-labelledby', 'table-chat']]) more ? zone.setAttribute(k, v) : zone.removeAttribute(k) }).observe(zone)
return ({ ours, rival }) => { body.innerHTML = APPS.map(k => `<tr${k === ours || k === rival ? ` aria-current="true" class="table-${k === ours ? 'ours' : 'rival'}"` : ''}>${name(t.names[k])}${cells(CHAT[k], APPS.map(a => CHAT[a]), SHOWN)}<td class="table-by">${t.by[k] ?? t.by.ours}</td></tr>`).join('') }
}
