#!/usr/bin/env node
// Scalpel v4 as a static site: the same sources as the window (scalpel-window/v4: .fletx components, scalpel.moss),
// built for a browser. Nothing is written by hand and nothing is retouched: `frog build --target web` writes the
// page (from the root component), the style sheet (from scalpel.moss) and the JavaScript, and source.web.fletx
// stands for source.fletx, so the site follows no process and reads the reports the person chooses or drops, with
// Scalpel's reader (tools/scalpel-report) compiled into the same JavaScript.
//
//   node tools/scalpel-site.cjs <output folder> [--frog <frog>]
//
// The output is a folder any file server can serve (index.html is the page). `frog` is FROG_CLI, --frog, or `frog`
// on the PATH; it must be built with LilyFrame's MOSS compiler (LILYFRAME_ROOT), or the build says FLET1280.
//
// Why the project is copied first: Froglet finds a module by its name under the project's sources folder, and the
// reader's modules live in tools/scalpel-report. The copy is a build step, not a source.
'use strict';
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');

function fail(message) {
  process.stderr.write(`scalpel-site: ${message}\n`);
  process.exit(1);
}

/** The reader's modules, as [name, file]: scalpel-report's, never its tests. They go in the project's sources folder. */
function readerSources(tools) {
  const out = new Map();
  const reader = path.join(tools, 'scalpel-report');
  for (const name of fs.readdirSync(reader).sort()) {
    if (/\.flet$/.test(name) && !/_test\.flet$/.test(name)) out.set(name, path.join(reader, name));
  }
  return out;
}

/** Every file under `folder`, as [relative name, size]. */
function weigh(folder, prefix = '') {
  const out = [];
  for (const entry of fs.readdirSync(folder, { withFileTypes: true })) {
    const relative = prefix ? `${prefix}/${entry.name}` : entry.name;
    if (entry.isDirectory()) out.push(...weigh(path.join(folder, entry.name), relative));
    else out.push([relative, fs.statSync(path.join(folder, entry.name)).size]);
  }
  return out;
}

/** A Froglet string literal of a text (Froglet's escapes: backslash, quote, dollar, line breaks, tab). */
function literal(text) {
  return `"${text.replace(/\\/g, '\\\\').replace(/"/g, '\\"').replace(/\$/g, '\\$').replace(/\r/g, '\\r').replace(/\n/g, '\\n').replace(/\t/g, '\\t')}"`;
}

/**
 * The two examples the site can show (tools/scalpel-report/example: a black box report; example-tracy: a Tracy capture's
 * JSON export), as a module the build writes: their names and texts, read by the same reader in the page.
 */
function exampleModule(tools) {
  const out = ['/// The examples\' files (tools/scalpel-report/example and example-tracy), written by tools/scalpel-site.cjs: generated, not a source.'];
  for (const [prefix, folderName] of [['example', 'example'], ['tracy', 'example-tracy']]) {
    const folder = path.join(tools, 'scalpel-report', folderName);
    const names = fs.readdirSync(folder).filter((name) => fs.statSync(path.join(folder, name)).isFile()).sort();
    const texts = names.map((name) => fs.readFileSync(path.join(folder, name), 'utf8'));
    const cap = prefix[0].toUpperCase() + prefix.slice(1);
    out.push(`export fun ${prefix}Names(): List<String> { return [${names.map(literal).join(', ')}]; }`);
    out.push(`export fun ${prefix}Texts(): List<String> { return [${texts.map(literal).join(', ')}]; }`);
  }
  out.push('');
  return out.join('\n');
}

function build(output, frog) {
  const tools = __dirname;
  const gathered = fs.mkdtempSync(path.join(os.tmpdir(), 'scalpel-site-'));
  try {
    // v4 is a project (project.pad: sources = "src", styles/, public/); its tests stay out of the site.
    const v4 = path.join(tools, 'scalpel-window', 'v4');
    for (const entry of ['project.pad', 'src', 'styles', 'public']) {
      fs.cpSync(path.join(v4, entry), path.join(gathered, entry), { recursive: true });
    }
    const sourcesFolder = path.join(gathered, 'src');
    for (const [name, file] of readerSources(tools)) {
      // A module of the window named as one of the reader's would hide it.
      if (fs.existsSync(path.join(sourcesFolder, name))) fail(`${name} is both the window's and the reader's`);
      fs.copyFileSync(file, path.join(sourcesFolder, name));
    }
    fs.writeFileSync(path.join(sourcesFolder, 'site_example.flet'), exampleModule(tools));
    fs.rmSync(output, { recursive: true, force: true });
    fs.mkdirSync(output, { recursive: true });
    const run = spawnSync(frog, ['build', '--target', 'web', gathered, '-o', output], { encoding: 'utf8' });
    if (run.error) fail(`${frog} did not start: ${run.error.message}`);
    if (run.status !== 0) fail(`the build failed:\n${run.stdout}${run.stderr}`);
  } finally {
    fs.rmSync(gathered, { recursive: true, force: true });
  }
  // A project's build mirrors its folders: the page, its style sheet and script under src/, the manifest and the icons
  // under public/, the page runtime at the root. A site is one folder: src/ and public/ are brought to the root, the
  // runtime's address (../froglet-page.js) follows, and the page is the one a file server answers for the folder.
  for (const folder of ['src', 'public']) {
    const from = path.join(output, folder);
    if (!fs.existsSync(from)) continue;
    fs.cpSync(from, output, { recursive: true });
    fs.rmSync(from, { recursive: true, force: true });
  }
  fs.rmSync(path.join(output, 'project.pad'), { force: true });
  const page = path.join(output, 'scalpel.html');
  if (!fs.existsSync(page)) fail('the build wrote no scalpel.html (is scalpel.fletx still the application?)');
  fs.writeFileSync(page, fs.readFileSync(page, 'utf8').replace('../froglet-page.js', 'froglet-page.js'));
  fs.renameSync(page, path.join(output, 'index.html'));
  // The brand's mark, which the bar shows as the window does: the project's public/icons, else the tool's own.
  const mark = path.join(output, 'icons', 'scalpel-64.png');
  if (!fs.existsSync(mark)) {
    fs.mkdirSync(path.join(output, 'icons'), { recursive: true });
    fs.copyFileSync(path.join(tools, 'scalpel-window', 'icons', 'scalpel-64.png'), mark);
  }
  return weigh(output);
}

if (require.main === module) {
  const argv = process.argv.slice(2);
  let frog = process.env.FROG_CLI || 'frog';
  const at = argv.indexOf('--frog');
  if (at >= 0) frog = argv.splice(at, 2)[1] || fail('--frog takes the path of frog');
  if (argv.length !== 1 || argv[0].startsWith('-')) fail('usage: node tools/scalpel-site.cjs <output folder> [--frog <frog>]');
  const files = build(path.resolve(argv[0]), frog);
  let total = 0;
  for (const [name, size] of files) {
    total += size;
    process.stdout.write(`${String(size).padStart(9)}  ${name}\n`);
  }
  process.stdout.write(`${String(total).padStart(9)}  in ${files.length} files\n`);
}

module.exports = { build, readerSources };
