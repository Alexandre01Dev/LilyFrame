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
// Why the sources are gathered in one folder first: Froglet finds a module by its name under the entry's folder, and
// the reader's modules live in tools/scalpel-report. The copy is a build step, not a source.
'use strict';
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');

function fail(message) {
  process.stderr.write(`scalpel-site: ${message}\n`);
  process.exit(1);
}

/** The sources of the site, as [name, file]: v4's own, then the reader's modules (never its tests). */
function sources(tools) {
  const out = new Map();
  const reader = path.join(tools, 'scalpel-report');
  for (const name of fs.readdirSync(reader).sort()) {
    if (/\.flet$/.test(name) && !/_test\.flet$/.test(name)) out.set(name, path.join(reader, name));
  }
  const v4 = path.join(tools, 'scalpel-window', 'v4');
  for (const name of fs.readdirSync(v4).sort()) {
    if (!/\.(fletx|flet|moss)$/.test(name)) continue;
    const stem = name.replace(/(\.(web|native|mobile|tablet|desktop))?\.(fletx|flet|moss)$/, '');
    // A module of the window named as one of the reader's would hide it.
    if (out.has(`${stem}.flet`)) fail(`${name} has the name of the reader's module ${stem}.flet`);
    out.set(name, path.join(v4, name));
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
 * The example the site shows before any file is opened (tools/scalpel-report/example, the files the window's example
 * is read from), as a module the build writes: its names and texts, read by the same reader in the page.
 */
function exampleModule(tools) {
  const folder = path.join(tools, 'scalpel-report', 'example');
  const names = fs.readdirSync(folder).filter((name) => fs.statSync(path.join(folder, name)).isFile()).sort();
  const texts = names.map((name) => fs.readFileSync(path.join(folder, name), 'utf8'));
  return [
    '/// The example report\'s files (tools/scalpel-report/example), written by tools/scalpel-site.cjs: generated, not a source.',
    `export fun exampleNames(): List<String> { return [${names.map(literal).join(', ')}]; }`,
    `export fun exampleTexts(): List<String> { return [${texts.map(literal).join(', ')}]; }`,
    '',
  ].join('\n');
}

function build(output, frog) {
  const tools = __dirname;
  const gathered = fs.mkdtempSync(path.join(os.tmpdir(), 'scalpel-site-'));
  try {
    for (const [name, file] of sources(tools)) fs.copyFileSync(file, path.join(gathered, name));
    fs.writeFileSync(path.join(gathered, 'site_example.flet'), exampleModule(tools));
    fs.rmSync(output, { recursive: true, force: true });
    fs.mkdirSync(output, { recursive: true });
    const run = spawnSync(frog, ['build', '--target', 'web', gathered, '-o', output], { encoding: 'utf8' });
    if (run.error) fail(`${frog} did not start: ${run.error.message}`);
    if (run.status !== 0) fail(`the build failed:\n${run.stdout}${run.stderr}`);
  } finally {
    fs.rmSync(gathered, { recursive: true, force: true });
  }
  // The page a file server answers for the folder itself.
  const page = path.join(output, 'scalpel.html');
  if (!fs.existsSync(page)) fail('the build wrote no scalpel.html (is scalpel.fletx still the application?)');
  fs.renameSync(page, path.join(output, 'index.html'));
  // The brand's mark, which the bar shows as the window does (../icons/ from the page: the site's icons/).
  fs.mkdirSync(path.join(output, 'icons'), { recursive: true });
  fs.copyFileSync(path.join(tools, 'scalpel-window', 'icons', 'scalpel-64.png'), path.join(output, 'icons', 'scalpel-64.png'));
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

module.exports = { build, sources };
