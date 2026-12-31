// Writes builds.json from the very files that are published: node site/demo/builds.mjs <folder of the release>
// That folder holds the zips, try-macos.sh and try-windows.ps1. The page shows each script whole, cut in groups of lines that are explained: a group ends with the line that
// holds its `to`. When a script changes so much that a group is not found, nothing is written: the page never explains a script that is not the published one.
// A system without its zip there stays « soon ». play.ready is chosen by hand, in builds.json, and kept.
import { createHash } from 'node:crypto'
import { execSync } from 'node:child_process'
import { existsSync, readFileSync, statSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

const from = process.argv[2], file = new URL('builds.json', import.meta.url), BASE = process.env.BASE ?? 'https://github.com/Alexandre01Dev/LilyFrame/releases/download/demo-1'
if (!from) { console.error('node site/demo/builds.mjs <folder of the release>'); process.exit(2) }
const MACOS = [
  ['# Nothing is installed elsewhere', 'What it does, in its own words.', 'Ce qu’il fait, dit par lui-même.'],
  ['stop() {', 'The address of the zip, the SHA-256 it must have, and two small helpers. <b>set -eu</b> stops the script at the first fault.', 'L’adresse du zip, le SHA-256 qu’il doit avoir, et deux petites aides. <b>set -eu</b> arrête le script à la première erreur.'],
  ['sw_vers', 'It stops if this is not a Mac, if the processor is not Apple’s, or if macOS is too old.', 'Il s’arrête si ce n’est pas un Mac, si le processeur n’est pas d’Apple, ou si macOS est trop ancien.'],
  ['work=$(mktemp', 'It works in a temporary folder, and deletes it when it ends.', 'Il travaille dans un dossier temporaire, et l’efface en partant.'],
  ['fi', 'It takes the zip you give it. Without one, it downloads it.', 'Il prend le zip que vous lui donnez. Sinon, il le télécharge.'],
  ['shasum -a 256', 'It compares the file with the SHA-256 above, and stops if they differ. Nothing is unpacked yet.', 'Il compare le fichier avec le SHA-256 du début, et s’arrête s’ils diffèrent. Rien n’est encore ouvert.'],
  ['[ -d "$work', 'It unpacks the zip in the temporary folder.', 'Il ouvre le zip dans le dossier temporaire.'],
  ['xattr', 'A browser marks what it downloads as coming from the internet. This takes that mark off this app, and off nothing else.', 'Un navigateur marque ce qu’il télécharge comme venant d’Internet. Ceci enlève cette marque de cette app, et de rien d’autre.'],
  ['mv "$work/out', 'It puts the app in the Applications folder of your home. A copy that was already there is replaced.', 'Il met l’app dans le dossier Applications de votre compte. Si elle y était déjà, elle est remplacée.'],
  ['open "$HOME', 'It opens the app.', 'Il ouvre l’app.'],
]
const WINDOWS = [
  ['# To remove it', 'What it does, in its own words.', 'Ce qu’il fait, dit par lui-même.'],
  ['$folder = ', 'The address of the zip, the SHA-256 it must have, and the folder where the app goes. The script stops at the first fault.', 'L’adresse du zip, le SHA-256 qu’il doit avoir, et le dossier où va l’app. Le script s’arrête à la première erreur.'],
  ['New-Item', 'It works in a temporary folder.', 'Il travaille dans un dossier temporaire.'],
  ['Invoke-WebRequest', 'It takes the zip you give it. Without one, it downloads it.', 'Il prend le zip que vous lui donnez. Sinon, il le télécharge.'],
  ['Get-FileHash', 'It compares the file with the SHA-256 above, and stops if they differ. Nothing is unpacked yet.', 'Il compare le fichier avec le SHA-256 du début, et s’arrête s’ils diffèrent. Rien n’est encore ouvert.'],
  ['if (-not $program)', 'It unpacks the zip in the temporary folder.', 'Il ouvre le zip dans le dossier temporaire.'],
  ['Move-Item', 'It puts the app in its own folder, in your account. A copy that was already there is replaced.', 'Il met l’app dans son dossier, dans votre compte. Si elle y était déjà, elle est remplacée.'],
  ['Start-Process', 'It opens the app.', 'Il ouvre l’app.'],
  ['} finally', 'It deletes the temporary folder, whatever happened.', 'Il efface le dossier temporaire, quoi qu’il se soit passé.'],
]
/** The script in its groups; put together again they must be the file, to the letter. */
function cut(text, groups, name) {
  const lines = text.replace(/\r\n/g, '\n').replace(/\n$/, '').split('\n'), out = []; let at = 0
  for (const [to, en, fr] of groups) {
    let end = lines.findIndex((l, i) => i >= at && (to === 'fi' ? l === 'fi' : l.includes(to))); if (end < 0) throw new Error(`${name}: no line with « ${to} »: its words must be written again`)
    // (what closes the group goes with it)
    while (/^\s*\}\s*$/.test(lines[end + 1] ?? '')) end++
    out.push([lines.slice(at, end + 1).join('\n'), en, fr]); at = end + 1
  }
  if (at !== lines.length) throw new Error(`${name}: ${lines.length - at} lines at the end are not explained`)
  if (out.map(o => o[0]).join('\n') !== lines.join('\n')) throw new Error(`${name}: what is shown is not the file`)
  return out.map(([code, ...said]) => [code.replace(/^\n+/, ''), ...said])
}
const SYSTEMS = {
  macos: { zip: 'welcome-to-lilyframe-macos-arm64.zip', script: 'try-macos.sh', groups: MACOS, command: s => `curl -fLO ${s} && sh try-macos.sh`,
    given: 'cd ~/Downloads && sh try-macos.sh welcome-to-lilyframe-macos-arm64.zip', open: 'open -a "Welcome to LilyFrame"', remove: 'rm -r ~/Applications/"Welcome to LilyFrame.app"' },
  windows: { zip: 'welcome-to-lilyframe-windows-x64.zip', script: 'try-windows.ps1', groups: WINDOWS, command: s => `curl.exe -fLO ${s}; if ($?) { powershell -ExecutionPolicy Bypass -File .\\try-windows.ps1 }`,
    given: 'cd ~\\Downloads; powershell -ExecutionPolicy Bypass -File .\\try-windows.ps1 welcome-to-lilyframe-windows-x64.zip', open: '& "$env:LOCALAPPDATA\\Welcome to LilyFrame\\FrogLightApp.exe"', remove: 'Remove-Item -Recurse "$env:LOCALAPPDATA\\Welcome to LilyFrame"' },
}
const all = JSON.parse(readFileSync(file, 'utf8')), sha = f => createHash('sha256').update(readFileSync(f)).digest('hex')
for (const [k, { zip, script, groups, command, given, open, remove }] of Object.entries(SYSTEMS)) {
  const z = join(from, zip), s = join(from, script)
  if (!existsSync(z) || !existsSync(s)) { all.systems[k] = { ready: false }; console.log(`${k}: soon (no ${existsSync(z) ? script : zip} there)`); continue }
  const text = readFileSync(s, 'utf8'), sum = sha(z)
  if (!text.includes(sum)) throw new Error(`${script} does not hold the SHA-256 of ${zip}`)
  if (!text.includes(`${BASE}/${zip}`)) throw new Error(`${script} does not download ${BASE}/${zip}`)
  const least = k === 'macos' ? text.match(/needs macOS (\d+) or later/)?.[1] : null
  if (k === 'macos' && !least) throw new Error(`${script}: which macOS does it need?`)
  if (k === 'macos') { const own = execSync(`unzip -p '${z}' '*.app/Contents/Info.plist' | plutil -extract LSMinimumSystemVersion raw -`, { encoding: 'utf8' }).trim(); if (parseInt(own) !== +least) console.warn(`WARNING: the app says macOS ${own}, its script says ${least}`) }
  all.systems[k] = { ready: true, ...(least && { least }), zip: `${BASE}/${zip}`, bytes: statSync(z).size, sha256: sum, command: command(`${BASE}/${script}`), scriptAddress: `${BASE}/${script}`, scriptSha256: sha(s), script: cut(text, groups, script), given, open, remove }
  console.log(`${k}: ${zip}, ${statSync(z).size} bytes, ${sum}${least ? `, macOS ${least}` : ''}; the script shown is the file, in ${groups.length} groups`)
}
writeFileSync(file, JSON.stringify(all, null, 1) + '\n')
