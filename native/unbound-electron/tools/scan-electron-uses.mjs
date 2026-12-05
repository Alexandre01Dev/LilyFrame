// Lists every use of Electron's API in VS Code's sources: each `Export.member` with how often and where (the inventory of
// docs/electron-compat-inventory.md was made with it).
//
//   node tools/scan-electron-uses.mjs ~/RiderProjects/VsCompiled/src $(cd ~/RiderProjects/VsCompiled/src && grep -rl "from 'electron'" --include='*.ts' .)
//
// It reads `import … from 'electron'` (named, default, namespace), `const { … } = require('electron')` and
// `await import('electron')`; a line is matched by regular expressions, not parsed: a reading aid, not a proof.
import fs from 'node:fs';
import path from 'node:path';
const root = process.argv[2];
const files = process.argv.slice(3);
const out = {};
for (const rel of files) {
  const f = path.join(root, rel);
  const src = fs.readFileSync(f, 'utf8');
  const lines = src.split('\n');
  const names = new Map(); // local -> export
  let defaultName = null;
  const re = /import\s+(type\s+)?([^;]*?)\s+from\s+'electron'/g;
  let m;
  while ((m = re.exec(src))) {
    if (m[1]) continue;
    let spec = m[2].trim();
    const ns = spec.match(/^\*\s+as\s+(\w+)/);
    if (ns) { defaultName = ns[1]; continue; }
    const def = spec.match(/^(\w+)\s*(,|$)/);
    if (def) { defaultName = def[1]; spec = spec.slice(def[0].length); }
    const br = spec.match(/\{([^}]*)\}/);
    if (br) for (const part of br[1].split(',')) {
      const p = part.trim(); if (!p || p.startsWith('type ')) continue;
      const [a, b] = p.split(/\s+as\s+/); names.set((b||a).trim(), a.trim());
    }
  }
  // also const { x } = require('electron') / await import('electron')
  const re2 = /const\s+\{([^}]*)\}\s*=\s*(?:await\s+import|require)\('electron'\)/g;
  while ((m = re2.exec(src))) for (const part of m[1].split(',')) { const p = part.trim(); if (p) { const [a,b]=p.split(/\s*:\s*/); names.set((b||a).trim(), a.trim()); } }
  if (/const\s+electron\s*=\s*require\('electron'\)/.test(src)) defaultName = 'electron';
  lines.forEach((line, i) => {
    if (/^\s*(\/\/|\*|import )/.test(line)) return;
    const record = (exp, member) => {
      const k = exp + (member ? '.' + member : '');
      (out[k] ??= []).push(`${rel}:${i+1}`);
    };
    if (defaultName) {
      const r = new RegExp(`\\b${defaultName}\\.(\\w+)(?:\\.(\\w+))?(?:\\.(\\w+))?`, 'g');
      let mm; while ((mm = r.exec(line))) {
        const exp = mm[1];
        if (/^[A-Z]/.test(exp) && /^[A-Z]/.test(exp) && !mm[2]) { record(exp, null); continue; }
        let member = mm[2]; if (mm[3] && ['defaultSession','commandLine','dock','webRequest','protocol'].includes(member)) member += '.' + mm[3];
        record(exp, member);
      }
    }
    for (const [local, exp] of names) {
      const r = new RegExp(`(?<![\\w.])${local}\\.(\\w+)(?:\\.(\\w+))?`, 'g');
      let mm; while ((mm = r.exec(line))) {
        let member = mm[1]; if (mm[2] && ['defaultSession','commandLine','dock','webRequest','protocol'].includes(member)) member += '.' + mm[2];
        record(exp, member);
      }
      const r2 = new RegExp(`new\\s+${local}\\b`, 'g');
      if (r2.test(line)) record(exp, '<new>');
    }
  });
}
const keys = Object.keys(out).sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
for (const k of keys) {
  const refs = out[k];
  console.log(`${k}\t${refs.length}\t${refs.slice(0,4).join(' ')}`);
}
