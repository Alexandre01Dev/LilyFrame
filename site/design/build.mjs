// Compiles the kit with frog: node site/design/build.mjs            every piece, in built/kit/
//                             node site/design/build.mjs choice …    these pieces alone, in built/choice…/
//                             node site/design/build.mjs --page compare   the page of site/compare/froglet/, in built/compare-page/
// The sources are laid flat in one folder first: frog 0.1.0 (21 December 2026) loses, without a word, the style sheet of a
// .fletx that is imported from another folder (GAPS.md). FROG=<path> for another frog.
import { readFileSync, cpSync, existsSync, mkdirSync, rmSync, writeFileSync, readdirSync, statSync } from 'node:fs'
import { spawnSync } from 'node:child_process'
import { homedir } from 'node:os'
import { join } from 'node:path'
const here = new URL('.', import.meta.url).pathname, all = ['choice', 'button', 'edge', 'window', 'panel', 'sign', 'number', 'compare']
const frog = process.env.FROG ?? join(homedir(), '.local/share/unbound-web/runtime/froglet/bin/frog')
const paged = process.argv[2] === '--page' ? process.argv[3] : null, asked = paged ? [] : process.argv.slice(2), pages = paged && join(here, '..', paged, 'froglet'), names = (paged ? [] : asked.length ? asked : all).filter(n => existsSync(join(here, n, n + '.fletx')) || console.log(`${n}: no ${n}.fletx yet`))
const name = paged ? paged.split('/').pop() + '-page' : asked.length ? asked.join('-') : 'kit', stage = join(here, 'built/.stage', name), out = join(here, 'built', name)
rmSync(stage, { recursive: true, force: true }); rmSync(out, { recursive: true, force: true }); mkdirSync(stage, { recursive: true })
for (const f of ['kit.fletx', 'kit.moss', 'fonts.css']) cpSync(join(here, f), join(stage, f)); cpSync(join(here, 'froglet.html'), join(stage, 'index.html'))
// the pieces asked for, and those they import: frog reads every .fletx of the folder
const needed = new Set(['choice']), take = n => { if (![...all, 'bar', 'nav'].includes(n) || !existsSync(join(here, n, n + '.fletx'))) return; needed.add(n); for (const m of readFileSync(join(here, n, n + '.fletx'), 'utf8').matchAll(/^import (\w+)\./gm)) if (!needed.has(m[1])) take(m[1]) }
for (const n of names) take(n)
// a page: main.fletx, and what it reaches. A view that is still being written, and that main.fletx does not name, stays out
if (paged) { const seen = new Set, reach = n => { const at = join(pages, n + '.fletx'); if (seen.has(n)) return; if (!existsSync(at)) return take(n); seen.add(n)
  for (const e of ['.fletx', '.moss']) if (existsSync(join(pages, n + e))) cpSync(join(pages, n + e), join(stage, n + e)); for (const m of readFileSync(at, 'utf8').matchAll(/^import (\w+)\./gm)) reach(m[1]) }; reach('main') }
for (const n of needed) for (const f of readdirSync(join(here, n))) if (/\.(fletx|moss)$/.test(f)) cpSync(join(here, n, f), join(stage, f))
if (!paged) {
const Name = n => n[0].toUpperCase() + n.slice(1) + 'Sheet'
writeFileSync(join(stage, 'main.fletx'), `include std.dom;
import kit.{listen, Front, Sheet};
${existsSync(join(here, 'choice/choice.fletx')) ? 'import choice.{Language' + (names.includes('choice') ? ', ChoiceSheet' : '') + '};\n' : ''}${names.filter(n => n !== 'choice').map(n => `import ${n}.{${Name(n)}};\n`).join('')}
export fun App(): Node {
    listen();
    return <div>
        <Front>${existsSync(join(here, 'choice/choice.fletx')) ? '<Language/>' : '<i></i>'}</Front>
        <Sheet>
            ${names.map(n => `<${Name(n)}/>`).join('\n            ')}
        </Sheet>
    </div>;
}
`)
}
const r = spawnSync('nice', ['-n', '10', frog, 'build', '--target', 'web', '.', '-o', out], { cwd: stage, encoding: 'utf8' })
process.stdout.write((r.status ? r.stderr || r.stdout : r.stdout).replaceAll(stage + '/', '')); if (r.status) process.exit(r.status)
console.log(readdirSync(out).map(f => `  ${f}  ${(statSync(join(out, f)).size / 1024).toFixed(1)} KB`).join('\n') + `\nhttp://localhost:8801/design/built/${name}/?lang=fr`)
