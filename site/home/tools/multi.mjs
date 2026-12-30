// What the section "multi" shows, asked of frog itself: node site/home/tools/multi.mjs, with FROG the path of frog. It writes sections/multi/facts.js: the files of
// sections/multi/example/, what `frog check` answers for each platform, what the program prints here, and what frog says when the part of one telephone is forgotten.
// The two files of the telephones are read by the compilers of Swift and Kotlin, not by frog:
//   xcrun --sdk iphoneos swiftc -typecheck -target arm64-apple-ios17.0 example/ios/Haptics.swift      kotlinc example/android/Haptics.kt -cp android.jar
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { spawn } from 'node:child_process'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
const here = fileURLToPath(new URL('../sections/multi/', import.meta.url)), frog = process.env.FROG ?? 'frog', work = mkdtempSync(join(tmpdir(), 'multi-')), PLATFORMS = ['ios', 'android', 'macos', 'windows', 'linux', 'web']
const run = (cwd, ...args) => new Promise(ok => { let out = ''; const p = spawn(frog, args, { cwd }); p.stdout.on('data', d => { out += d }); p.stderr.on('data', d => { out += d }); p.on('close', code => ok({ code, out: out.trim() })) })
const copy = (name, change = {}) => { const to = join(work, name); cpSync(join(here, 'example'), to, { recursive: true }); for (const [f, edit] of Object.entries(change)) { const t = readFileSync(join(to, f), 'utf8'), u = edit(t); if (u === t) throw Error(`multi: nothing changed in ${f}`); writeFileSync(join(to, f), u) } return to }
const need = (r, code, what) => { if (r.code !== code) throw Error(`multi: ${what} ended with ${r.code}\n${r.out}`); return r.out }
// the block of one platform: from its first @platform line to the empty line that ends it
const forget = os => t => t.replace(new RegExp(`@platform\\(${os}\\)\\n[^]*?(\\n\\n|$)`), '')
const french = { 'main.flet': t => t.replace('" saved, with a tap"', '" enregistré, avec une vibration"').replace('" saved"', '" enregistré"') }
try {
  const all = copy('en'), fr = copy('fr', french), without = { ios: copy('no-ios', { 'haptics.flet': forget('ios') }), android: copy('no-android', { 'haptics.flet': forget('android') }) }
  const [whole, wholeFr, here1, here2, ...one] = await Promise.all([run(all, 'check'), run(fr, 'check'), run(all, 'run'), run(fr, 'run'), ...PLATFORMS.map(p => run(all, 'check', '--platform', p))])
  need(whole, 0, 'the check'); need(wholeFr, 0, 'the check in French'); const says = Object.fromEntries(PLATFORMS.map((p, i) => [p, need(one[i], 0, p)]))
  const lost = {}; for (const os in without) lost[os] = need(await run(without[os], 'check'), 1, `without ${os}`).split('\n\n')[0]
  const text = (dir, f) => readFileSync(join(dir, f), 'utf8').trim()
  writeFileSync(join(here, 'facts.js'), `// Written by ../../tools/multi.mjs from example/ and from the answers of frog: never by hand.\nexport const FACTS = ${JSON.stringify({ main: { en: text(all, 'main.flet'), fr: text(fr, 'main.flet') }, haptics: text(all, 'haptics.flet'), swift: text(all, 'ios/Haptics.swift'), kotlin: text(all, 'android/Haptics.kt'), pad: text(all, 'project.pad'), says, prints: { en: need(here1, 0, 'the run'), fr: need(here2, 0, 'the run in French') }, lost }, null, 1)}\n`)
  console.log(JSON.stringify({ says, lost }, null, 1), here1.out, '|', here2.out)
} finally { rmSync(work, { recursive: true }) }
