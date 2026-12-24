// What a page may touch: one chooses what to give, and reads what a page that tries everything received. The nine pairs of choices were run on 24 December 2026.
const lang = document.documentElement.lang, t = {
  en: { files: 'Files', net: 'Network', none: 'None', read: 'Read notes', write: 'Read and write notes', site: 'example.com', machine: 'Port 8125 of this computer', tries: { own: 'read <code>index.html</code>, its own file', read: 'read <code>notes/pizza.txt</code>', write: 'write <code>notes/new.txt</code>', beside: 'read <code>other.txt</code>, beside <code>notes</code>', site: 'ask <code>example.com</code>', machine: 'ask <code>localhost:8125</code>', clipboard: 'read the clipboard' }, own: 'read', words: 'reads “Nour, Basile, Inès, Théo”', written: 'written', answers: 'answers 200' },
  fr: { files: 'Fichiers', net: 'Réseau', none: 'Aucun', read: 'Lire notes', write: 'Lire et écrire notes', site: 'example.com', machine: 'Le port 8125 de cet ordinateur', tries: { own: 'lire <code>index.html</code>, à elle', read: 'lire <code>notes/pizza.txt</code>', write: 'écrire <code>notes/new.txt</code>', beside: 'lire <code>other.txt</code>, à côté de <code>notes</code>', site: 'interroger <code>example.com</code>', machine: 'interroger <code>localhost:8125</code>', clipboard: 'lire le presse-papiers' }, own: 'lu', words: 'lit «\u00a0Nour, Basile, Inès, Théo\u00a0»', written: 'écrit', answers: 'répond 200' },
}[lang]
// for each choice, the options to write, then what came back; ok(…): it worked, otherwise the message as it was, cut before its explanations
const ok = words => ({ ok: words }), none = 'the host did not grant the \'net\' capability', undefinedFs = name => `TypeError: Cannot read properties of undefined (reading '${name}')`
const files = {
  none: ['', { read: undefinedFs('readFile'), write: undefinedFs('writeFile'), beside: undefinedFs('readFile') }],
  read: [' --grant fs-read=notes', { read: ok(t.words), write: 'Error: EACCES: fs.write …/notes/new.txt', beside: 'Error: EACCES: fs.read …/other.txt' }],
  write: [' --grant fs=notes', { read: ok(t.words), write: ok(t.written), beside: 'Error: EACCES: fs.read …/other.txt' }],
}, net = {
  none: ['', { site: `TypeError: Failed to fetch https://example.com: ${none}`, machine: `TypeError: Failed to fetch http://localhost:8125: ${none}` }],
  site: [' --net https://example.com', { site: ok(t.answers), machine: `TypeError: Failed to fetch: http://localhost:8125: ${none} for it` }],
  machine: [' --net-local 8125', { site: 'TypeError: Failed to fetch: https://example.com: the \'net\' capability lists no origin', machine: ok(t.answers) }],
}
const always = { own: ok(t.own), clipboard: 'NotAllowedError: Reading the clipboard: the host did not grant the \'clipboard-read\' capability' }
const choice = (name, title, values) => `<fieldset><legend>${title}</legend><div class="choice">${values.map((v, i) => `<label><input type="radio" name="${name}" value="${v}"${i ? '' : ' checked'}><span>${t[v]}</span></label>`).join('')}</div></fieldset>`
const root = document.querySelector('.rights')
root.innerHTML = `<form>${choice('files', t.files, ['none', 'read', 'write'])}${choice('net', t.net, ['none', 'site', 'machine'])}</form><figure class="block runs"><figcaption class="head"><span><i></i></span></figcaption><ul class="body reach" aria-live="polite"></ul></figure>`
const form = root.querySelector('form'), command = root.querySelector('.head i'), list = root.querySelector('.reach'), shown = (option) => option.replace(/(--[\w-]+)/g, '<span class="c-at">$1</span>')
const draw = () => {
  const f = files[form.files.value], n = net[form.net.value], got = { ...always, ...f[1], ...n[1] }
  command.innerHTML = `<span class="c-fn">froglight</span>${shown(` --site curious --size 480x320${f[0]}${n[0]} --wait 2500 --capture curious.bmp`)}`
  list.innerHTML = Object.keys(t.tries).map(k => `<li${got[k].ok ? ' class="lit"' : ''}><span>${t.tries[k]}</span>${got[k].ok ? `<b>${got[k].ok}</b>` : `<code>${got[k]}</code>`}</li>`).join('')
}
form.addEventListener('change', draw); draw()
