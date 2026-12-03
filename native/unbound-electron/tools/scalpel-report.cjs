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
const { spawn } = require('node:child_process');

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
  const captures = [];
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
    // (A Tracy capture in its own form is not text: it goes to the converter, whatever its size. convertTracy.)
    if (isTracyCapture(file)) {
      captures.push({ file, name: shown });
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
  return { names, texts, skipped, captures };
}

// ---- Tracy captures in their own form (.tracy) ----

/** The first bytes of a capture Tracy saved: its own header, or LZ4's or Zstd's as older versions wrote them. */
const TRACY_HEADERS = [Buffer.from([0x74, 0x72, 0xfd, 0x50]), Buffer.from([0x74, 0x6c, 0x5a, 0x04]), Buffer.from([0x74, 0x5a, 0x73, 0x74])];

/** Whether a file starts as a Tracy capture does (its content, not its name). */
function isTracyCapture(file) {
  let fd = null;
  try {
    fd = fs.openSync(file, 'r');
    const head = Buffer.alloc(4);
    return fs.readSync(fd, head, 0, 4, 0) === 4 && TRACY_HEADERS.some((h) => h.equals(head));
  } catch {
    return false;
  } finally {
    if (fd !== null) fs.closeSync(fd);
  }
}

/** How long the converter may take, and how many events it is asked for at most (the reader keeps 200,000). */
const TRACY = { timeout: 120000, events: 150000 };

/**
 * The converter: a program built on Tracy's own code that reads a capture and writes it as trace events
 * (`tracy-export <capture> [--from µs] [--to µs] [--max-events n]`, JSON on stdout; docs/scalpel-reports.md says the
 * shape). SCALPEL_TRACY_EXPORT names it; else the one beside this file, when it is there. null: none.
 */
function tracyConverter(env = process.env) {
  if (env.SCALPEL_TRACY_EXPORT) return env.SCALPEL_TRACY_EXPORT;
  const beside = path.join(__dirname, 'scalpel-report', 'bin', process.platform === 'win32' ? 'tracy-export.exe' : 'tracy-export');
  return fs.existsSync(beside) ? beside : null;
}

/**
 * A capture converted: { text } or { why }. The converter runs apart from this process (a capture of hundreds of
 * megabytes never enters it, and nothing here waits on it but this promise); what it writes is bounded (`limit`
 * characters: past it, it is stopped), and so is its time. `window`: { from, to } in microseconds, to read a part
 * of the capture in more detail.
 */
function convertTracy(file, { limit, window = null, converter = tracyConverter(), timeout = TRACY.timeout } = {}) {
  if (!converter) return Promise.resolve({ why: 'it is a Tracy capture, and the converter that reads one is not there (tracy-export, named by SCALPEL_TRACY_EXPORT): export the capture as JSON and give that file' });
  // (No allocation one by one: the reader takes the places that hold memory at the end.)
  const args = [file, '--max-events', String(TRACY.events), '--max-memory', '0'];
  if (window && window.to > window.from) args.push('--from', String(Math.floor(window.from)), '--to', String(Math.ceil(window.to)));
  return new Promise((resolve) => {
    let child;
    try {
      child = spawn(converter, args, { stdio: ['ignore', 'pipe', 'pipe'], windowsHide: true });
    } catch (error) {
      resolve({ why: `the Tracy converter could not be started (${error.code || error.message})` });
      return;
    }
    const chunks = [];
    let size = 0;
    let said = '';
    let ended = null;
    const stop = (why) => {
      if (ended) return;
      ended = why;
      child.kill('SIGKILL');
    };
    const timer = setTimeout(() => stop(`the Tracy converter took more than ${Math.round(timeout / 1000)} s: it was stopped`), timeout);
    child.stdout.on('data', (chunk) => {
      size += chunk.length;
      if (size > limit) stop(`the Tracy converter wrote more than ${(limit / 1048576).toFixed(0)} MB: it was stopped`);
      else chunks.push(chunk);
    });
    child.stderr.on('data', (chunk) => {
      if (said.length < 400) said += chunk.toString('utf8');
    });
    child.on('error', (error) => {
      clearTimeout(timer);
      resolve({ why: `the Tracy converter could not be started (${error.code || error.message})` });
    });
    child.on('close', (code) => {
      clearTimeout(timer);
      if (ended) resolve({ why: ended });
      else if (code !== 0) resolve({ why: `the Tracy converter could not read it (exit ${code}${said.trim() ? `: ${said.trim().split('\n')[0].slice(0, 200)}` : ''})` });
      else resolve({ text: Buffer.concat(chunks).toString('utf8') });
    });
  });
}

/** The files of `paths` read, the captures among them converted: { names, texts, skipped, captures }. */
async function gatherAll(paths, limits, { window = null } = {}) {
  const g = gather(paths, limits);
  for (const capture of g.captures) {
    const converted = await convertTracy(capture.file, { limit: limits.file, window });
    if (converted.text === undefined) g.skipped.push({ name: capture.name, why: converted.why });
    else {
      g.names.push(capture.name);
      g.texts.push(converted.text);
      // (The converter says in its first line what it left out to stay within its bounds: a zoom then asks it again
      // for the window alone, where everything fits.)
      if (/"(zones|plots|messages|frames|locks)\.dropped":"[1-9]/.test(converted.text.slice(0, 4000))) g.partial = true;
    }
  }
  return g;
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

/** Whether a report is a Tracy capture's (its export says so): Scalpel shows it in its Tracy menu. */
const isTracy = (report) => / \(Tracy capture\)$/.test(report.subtitle || '');

/** The columns a time line is asked in: what a wide pane shows, a block a column at the least. */
const TIMELINE_COLUMNS = 600;

/**
 * The files the reader holds open for `window`: their paths (as a key), the part of them read (`from`, `to`; null:
 * all), and whether the converter left zones out of it. One set at a time.
 */
let opened = null;

/**
 * The report of some files and folders: { report, sources, paths }. A Tracy capture's also has `window`: its time
 * line, whole (timeline.flet says its shape), which `window` reads again between two times.
 */
async function load(paths) {
  const lib = await library();
  const limits = JSON.parse(lib.limits());
  const { names, texts, skipped, partial } = await gatherAll(paths, limits);
  const report = withSkipped(JSON.parse(lib.read(names, texts)), skipped);
  const loaded = { report, sources: sourcesOf(report, texts), paths: paths.map(String) };
  if (!isTracy(report)) return loaded;
  lib.open(names, texts);
  opened = { key: JSON.stringify(loaded.paths), part: null, partial: Boolean(partial) };
  return { ...loaded, window: JSON.parse(lib.timeline(0, 0, TIMELINE_COLUMNS)) };
}

/**
 * A capture's time line between two times (microseconds on the report's time line; to <= from: all of it). The
 * files are read again only when the reader holds others open.
 */
async function window(paths, from, to) {
  const lib = await library();
  const key = JSON.stringify(paths.map(String));
  const a = Number.isFinite(from) ? Math.max(0, Math.floor(from)) : 0;
  const b = Number.isFinite(to) ? Math.max(0, Math.ceil(to)) : 0;
  // What is held open serves when it is these files, whole and with nothing left out, or the part that holds the
  // window asked for. Else they are read again: all of them, or (a capture the converter had to thin) the window
  // alone with a margin, where the converter keeps every zone it can.
  const serves = opened && opened.key === key && (opened.part ? b > a && a >= opened.part.from && b <= opened.part.to : !opened.partial || b <= a);
  if (!serves) {
    const limits = JSON.parse(lib.limits());
    const thinned = opened && opened.key === key ? opened.partial || Boolean(opened.part) : true;
    const margin = Math.ceil((b - a) / 2);
    const part = thinned && b > a ? { from: Math.max(0, a - margin), to: b + margin } : null;
    const g = await gatherAll(paths, limits, { window: part });
    lib.open(g.names, g.texts);
    opened = { key, part, partial: Boolean(g.partial) };
  }
  const w = JSON.parse(lib.timeline(a, b, TIMELINE_COLUMNS));
  // (A part's ends are not the capture's: the whole's are kept by whoever asked, tools/scalpel-ui.cjs.)
  return opened.part ? { ...w, part: true } : w;
}

/** Two reports compared, the second against the first: { report, sources: {}, paths }. */
async function compare(pathsA, pathsB) {
  const lib = await library();
  const limits = JSON.parse(lib.limits());
  const a = await gatherAll(pathsA, limits);
  const b = await gatherAll(pathsB, limits);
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

/** The Tracy menu's example: a small capture as its export writes it, read as anyone's and marked as the other is. */
const EXAMPLE_TRACY = path.join(__dirname, 'scalpel-report', 'example-tracy');
async function exampleTracy() {
  const loaded = await load([EXAMPLE_TRACY]);
  loaded.report.example = true;
  return loaded;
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
  for (const f of report.files) out.push(`  ${f.name}: ${f.kind}, ${f.lines} ${f.lines === 1 ? 'line' : 'lines'}`);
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

module.exports = { BUILT, SOURCE, EXAMPLE, EXAMPLE_TRACY, example, exampleTracy, window, isTracy, isTracyCapture, TRACY, convertTracy, tracyConverter, gatherAll, TIMELINE_COLUMNS, library, gather, load, compare, sourcesOf, refText, textOf, MAX_SOURCES, MAX_SOURCE_TEXT };
