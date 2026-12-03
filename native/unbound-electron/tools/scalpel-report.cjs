'use strict';
// Scalpel's reports: files given to Scalpel in place of a running tree. A trace, JSON or text logs, a black box
// report (its folder or its files), a memory output, a Scalpel export or a saved pane are read and interpreted by
// the report reader, a Froglet library (tools/scalpel-report/, its web build in built/scalpel_report.mjs). This file
// is the host's part and the only one that touches the disk: it reads the files within the reader's bounds, hands
// their text over, and keeps the lines the report points to.
//
// load(paths) reads files and folders (a folder's own files, not its folders) and answers { report, sources, paths }:
// the reader's report (tools/scalpel-report/report.flet says its shape), the text of every line it points to by
// "file:line", and the paths as given. compare(a, b) sets two of them side by side. textOf(report) writes a report
// for a terminal. Nothing here throws for what a file holds: a file that cannot be read is a note of the report.
const fs = require('node:fs');
const path = require('node:path');
const { pathToFileURL } = require('node:url');

const BUILT = path.join(__dirname, 'scalpel-report', 'built', 'scalpel_report.mjs');
/** The reader's source, for the built module's check (test/scalpel-report.test.cjs). */
const SOURCE = path.join(__dirname, 'scalpel-report', 'scalpel_report.flet');

let reader = null;
/** The reader: the Froglet library's web build, an ES module. */
async function library() {
  if (!reader) reader = await import(pathToFileURL(BUILT).href);
  return reader;
}

/** Lines kept of what a report points to, and the characters kept of each. */
const MAX_SOURCES = 4000;
const MAX_SOURCE_TEXT = 400;

/**
 * The files of `paths`, read: { names, texts, skipped }. A folder gives its regular files, by name; anything that is
 * not a regular file (a device, a socket, a folder in a folder) is left, as is what passes the reader's bounds
 * (`limits`: file and total in characters, files a count), each with why in `skipped`. Bytes are compared with the
 * bounds before a file is read: a file's characters are never more than its bytes.
 */
function gather(paths, limits) {
  const names = [];
  const texts = [];
  const skipped = [];
  let total = 0;
  const take = (file, shown) => {
    let stat;
    try {
      stat = fs.statSync(file);
    } catch (error) {
      skipped.push({ name: shown, why: `it cannot be read (${error.code || error.message})` });
      return;
    }
    if (!stat.isFile()) {
      if (!stat.isDirectory()) skipped.push({ name: shown, why: 'it is not a regular file' });
      return;
    }
    if (names.length >= limits.files) {
      skipped.push({ name: shown, why: `more than ${limits.files} files: it is not read` });
      return;
    }
    if (stat.size > limits.file) {
      skipped.push({ name: shown, why: `it holds ${(stat.size / 1048576).toFixed(1)} MB, more than the ${(limits.file / 1048576).toFixed(0)} MB read from one file: it is not read` });
      return;
    }
    if (total + stat.size > limits.total) {
      skipped.push({ name: shown, why: `with it the report holds more than ${(limits.total / 1048576).toFixed(0)} MB: it is not read` });
      return;
    }
    let text;
    try {
      text = fs.readFileSync(file).toString('utf8');
    } catch (error) {
      skipped.push({ name: shown, why: `it cannot be read (${error.code || error.message})` });
      return;
    }
    total += stat.size;
    names.push(shown);
    texts.push(text);
  };
  for (const given of paths) {
    const file = path.resolve(String(given));
    let stat;
    try {
      stat = fs.statSync(file);
    } catch (error) {
      skipped.push({ name: String(given), why: `it cannot be read (${error.code || error.message})` });
      continue;
    }
    if (stat.isDirectory()) {
      let entries = [];
      try {
        entries = fs.readdirSync(file).sort();
      } catch (error) {
        skipped.push({ name: String(given), why: `the folder cannot be read (${error.code || error.message})` });
      }
      // (A folder of thousands of files is not a report: what is past the bound is said once.)
      for (const entry of entries.slice(0, limits.files * 4)) take(path.join(file, entry), entry);
      if (entries.length > limits.files * 4) skipped.push({ name: String(given), why: `the folder holds ${entries.length} entries: those after the first ${limits.files * 4} are not looked at` });
    } else take(file, path.basename(file));
  }
  return { names, texts, skipped };
}

/** Every ref of a report: its statements', its rows', its series'. */
function* refsOf(report) {
  for (const section of report.sections || []) {
    for (const st of section.statements || []) yield* st.refs || [];
    for (const table of section.tables || []) for (const row of table.rows || []) yield* row.refs || [];
    for (const series of section.series || []) yield* series.refs || [];
  }
  for (const note of report.notes || []) yield note;
}

/** The text of each line a report points to, by "file:line" (at most MAX_SOURCES, each cut to MAX_SOURCE_TEXT). */
function sourcesOf(report, texts) {
  const sources = {};
  const lines = new Map();
  let kept = 0;
  for (const ref of refsOf(report)) {
    if (!(ref.line > 0) || !(ref.file >= 0) || ref.file >= texts.length) continue;
    const key = `${ref.file}:${ref.line}`;
    if (key in sources) continue;
    if (kept >= MAX_SOURCES) break;
    if (!lines.has(ref.file)) lines.set(ref.file, texts[ref.file].split('\n'));
    const line = lines.get(ref.file)[ref.line - 1];
    if (line === undefined) continue;
    const text = line.replace(/\r$/, '');
    sources[key] = text.length > MAX_SOURCE_TEXT ? `${text.slice(0, MAX_SOURCE_TEXT)}…` : text;
    kept += 1;
  }
  return sources;
}

/** What could not be read, as notes of the report (no file: -1). */
function withSkipped(report, skipped) {
  for (const s of skipped) report.notes.push({ level: 'error', text: `${s.name}: ${s.why}`, file: -1, line: 0 });
  return report;
}

/** The report of some files and folders: { report, sources, paths }. */
async function load(paths) {
  const lib = await library();
  const limits = JSON.parse(lib.limits());
  const { names, texts, skipped } = gather(paths, limits);
  const report = withSkipped(JSON.parse(lib.read(names, texts)), skipped);
  return { report, sources: sourcesOf(report, texts), paths: paths.map(String) };
}

/** Two reports compared, the second against the first: { report, sources: {}, paths }. */
async function compare(pathsA, pathsB) {
  const lib = await library();
  const limits = JSON.parse(lib.limits());
  const a = gather(pathsA, limits);
  const b = gather(pathsB, limits);
  const report = withSkipped(JSON.parse(lib.compare(a.names, a.texts, b.names, b.texts)), [...a.skipped, ...b.skipped]);
  return { report, sources: {}, paths: [...pathsA, ...pathsB].map(String) };
}

/** The example's files: a small black box report, real, written by FrogEngine's own writer (a slow frame, errors). */
const EXAMPLE = path.join(__dirname, 'scalpel-report', 'example');

/**
 * The example shown where there is no report yet: the files of EXAMPLE read by the same reader as anyone's files,
 * and marked (`report.example`), so that a view says it is an example and never the person's own data.
 */
async function example() {
  const loaded = await load([EXAMPLE]);
  loaded.report.example = true;
  return { ...loaded, paths: [] };
}

/** A ref as a person reads it: "trace.json:158", "logs.txt" for a file as a whole. */
function refText(report, ref) {
  const file = report.files[ref.file];
  if (!file) return '';
  return ref.line > 0 ? `${file.name}:${ref.line}` : file.name;
}

/** A report for a terminal: its sections, each statement and row with where it comes from. */
function textOf(report, { rows = 12 } = {}) {
  const out = [];
  const from = (refs) => {
    const list = [...new Set((refs || []).map((r) => refText(report, r)).filter(Boolean))];
    return list.length ? `  [${list.slice(0, 4).join(', ')}${list.length > 4 ? ', …' : ''}]` : '';
  };
  out.push(`${report.title}${report.subtitle ? ` (${report.subtitle})` : ''}`);
  for (const f of report.files) out.push(`  ${f.name}: ${f.kind}, ${f.lines} lines`);
  for (const n of report.notes) out.push(`  ${n.level}: ${report.files[n.file] ? `${report.files[n.file].name}: ` : ''}${n.text}`);
  for (const section of report.sections) {
    out.push('', section.title);
    for (const st of section.statements) out.push(`  ${st.tone === 'error' ? '!! ' : st.tone === 'warning' ? '!  ' : '   '}${st.text}${from(st.refs)}`);
    for (const series of section.series) out.push(`     ${series.name}: ${series.first} → ${series.last} (${series.change}), highest ${series.highest}${from(series.refs)}`);
    for (const table of section.tables) {
      out.push(`  ${table.title}`, `     ${table.columns.filter(Boolean).join(' | ')}`);
      for (const row of table.rows.slice(0, rows)) out.push(`     ${'  '.repeat(row.depth)}${row.cells.join(' | ').replace(/( \| )+$/, '')}${from(row.refs)}`);
      if (table.rows.length > rows) out.push(`     … ${table.rows.length - rows} more rows`);
      if (table.more) out.push(`     … ${table.more}`);
    }
  }
  return out.join('\n');
}

module.exports = { BUILT, SOURCE, EXAMPLE, example, library, gather, load, compare, sourcesOf, refText, textOf, MAX_SOURCES, MAX_SOURCE_TEXT };
