// The HUD's logic, hud.flet, built to hud.js: node web/hud/build.mjs. FROG names the frog to use (else the one on the PATH).
// frog writes a module for a browser's page, which finds `document` around it. Here the page is LilyFrame's: hud.js exports a
// function that is given the page (dom.js) and gives back what the logic exports.
import { execFileSync } from 'node:child_process'; import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path'
const here = import.meta.dirname, out = fs.mkdtempSync(path.join(os.tmpdir(), 'hud-'))
try {
  execFileSync(process.env.FROG ?? 'frog', ['build', '--target', 'web', path.join(here, 'hud.flet'), '-o', out], { stdio: ['ignore', 'ignore', 'inherit'] })
  let gives = []; const body = fs.readFileSync(path.join(out, 'hud.js'), 'utf8').replace(/export\s*\{([^}]*)\};?/g, (_, names) => { gives = names.split(',').map((n) => n.trim().split(/\s+as\s+/)).filter((n) => /^\w+$/.test(n[1] ?? '')); return '' }).replace(/\bexport (let|const|function) /g, '$1 ')
  fs.writeFileSync(path.join(here, 'hud.js'), `// Built from hud.flet by build.mjs: do not edit.\nexport default ({ document, window, Node, Element, HTMLTemplateElement, Event, Text, DocumentFragment, globalThis }) => {\n${body.trim()}\nreturn { ${gives.map(([a, b]) => `${b}: ${a}`).join(', ')} }\n}\n`)
} finally { fs.rmSync(out, { recursive: true, force: true }) }
