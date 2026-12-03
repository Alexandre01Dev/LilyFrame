'use strict';
// Scalpel's reports (tools/scalpel-report.cjs, the reader in tools/scalpel-report/): every kind of file read from a
// sample and interpreted, each statement pointing at lines that are there; hostile input (cut, malformed, huge, deep,
// binary, too many files, not a file) said in a note and never thrown; the model's report screen, a line shown, two
// reports compared, a live pane saved and read back as it was; the command line (read, and paths given to the
// interface). The samples: tools/scalpel-report/samples (README.md there says where each comes from).
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const reports = require('../tools/scalpel-report.cjs');
const ui = require('../tools/scalpel-ui.cjs');
const cli = require('../tools/scalpel-cli.cjs');

const TOOLS = path.join(__dirname, '..', 'tools');
const SAMPLES = path.join(TOOLS, 'scalpel-report', 'samples');
const sample = (name) => path.join(SAMPLES, name);
const SLOW = sample('ScalpelSample-20261203-145403');
const CRASH = sample('EcoleDemo-20261203-145408');

const section = (report, id) => report.sections.find((s) => s.id === id);
const table = (report, id, title) => section(report, id).tables.find((t) => t.title.startsWith(title));
const said = (report, id) => section(report, id).statements.map((s) => s.text);
const kinds = (report) => report.files.map((f) => f.kind);
const notes = (report) => report.notes.map((n) => `${n.level}: ${n.text}`);

/** Every ref of a report names a file of it and a line that file has. */
function refsHold(loaded, texts = null) {
  let count = 0;
  const check = (ref, what) => {
    count += 1;
    assert.ok(ref.file >= -1 && ref.file < loaded.report.files.length, `${what}: file ${ref.file}`);
    if (ref.file >= 0) assert.ok(ref.line >= 0 && ref.line <= loaded.report.files[ref.file].lines, `${what}: line ${ref.line} of ${loaded.report.files[ref.file].name}`);
    if (ref.file >= 0 && ref.line > 0 && texts) assert.ok(`${ref.file}:${ref.line}` in loaded.sources, `${what}: the line's text is kept`);
  };
  for (const s of loaded.report.sections) {
    for (const st of s.statements) {
      assert.ok(st.refs.length > 0 || s.id === 'compare', `"${st.text}" says where it comes from`);
      st.refs.forEach((r) => check(r, st.text));
    }
    for (const t of s.tables) for (const row of t.rows) row.refs.forEach((r) => check(r, row.cells.join(' | ')));
    for (const series of s.series) series.refs.forEach((r) => check(r, series.name));
  }
  return count;
}

async function withTemp(run) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'scalpel-report-test-'));
  try {
    return await run(dir);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

/** The report of one text, as a file of that name. */
async function reportOf(name, text) {
  const lib = await reports.library();
  return JSON.parse(lib.read([name], [text]));
}

// ---- each kind, from a sample ----

test("a black box report's folder: the summary, the trace and the logs read together, on one clock", async () => {
  const loaded = await reports.load([SLOW]);
  const r = loaded.report;
  assert.deepEqual(r.files.map((f) => f.name), ['.frog-trace-report', 'logs.txt', 'resume.md', 'trace.json']);
  assert.deepEqual(kinds(r), ['black-box-marker', 'logs', 'black-box-summary', 'trace']);
  assert.deepEqual(notes(r), []);
  assert.equal(r.title, 'ScalpelSample — slow frame');
  // What happened, when, how long: the reason, the time covered on the wall clock (the summary dates the trace).
  const summary = said(r, 'summary');
  assert.match(summary[0], /^ScalpelSample\. The black box wrote this report because of: slow frame — frame of 82\.1 ms \(threshold 50 ms\)\.$/);
  assert.match(summary[1], /^What was recorded covers 1\.74 s, from 14:54:01\.463 to 14:54:03\.206, on 2026-12-03\.$/);
  // The frames, as the engine's own summary counts them (resume.md: 201 frames, median 2.2, max 82.1).
  assert.match(said(r, 'frames')[0], /^201 frames: median 2\.20 ms, 95 % under 2\.21 ms, longest 82\.1 ms at 14:54:02\.628\.$/);
  assert.match(said(r, 'frames')[1], /^1 frame is slow: 50\.0 ms or more \(the black box's threshold\)\.$/);
  const slowest = table(r, 'frames', 'The slowest frames').rows[0];
  assert.equal(slowest.cells[1], '82.1 ms');
  assert.match(slowest.cells[2], /^compile water\.frag 70\.0 ms \(85 %\), 6\.0 MB allocated; outside any zone/);
  assert.equal(slowest.tone, 'warning');
  // The slow frame's row points at the frame's event and at the zone's.
  assert.deepEqual(slowest.refs.slice(0, 2).map((x) => loaded.sources[`${x.file}:${x.line}`].replace(/"ts":[\d.]+,"dur":[\d.]+,/, '')), [
    '{"ph":"X","pid":1,"tid":129925,"cat":"frame","name":"frame"},',
    '{"ph":"X","pid":1,"tid":129925,"cat":"shader","name":"compile water.frag","args":{"alloc_bytes":6291456}},',
  ]);
  // Zones: the longest, where the time goes (as resume.md: draw scene x201, compile water.frag x1 with 6.0 MB), the most repeated.
  assert.equal(table(r, 'zones', 'The longest zones').rows[0].cells[0], 'shader: compile water.frag');
  const where = table(r, 'zones', 'Where the time goes').rows.map((x) => x.cells.slice(0, 2).join(' x'));
  assert.deepEqual(where, ['render: draw scene x201', 'texture: decode atlas.png x40', 'update: physics x201', 'update: scripts x201', 'shader: compile water.frag x1']);
  assert.equal(table(r, 'zones', 'Where the time goes').rows[4].cells[5], '6.0 MB');
  assert.deepEqual(table(r, 'zones', 'The most repeated zones').rows.map((x) => x.cells[1]), ['201', '201', '201', '40']);
  // Memory over time, and what grew: the step, and the zone that ran across it.
  const memory = said(r, 'memory');
  assert.match(memory[0], /^pool_mb goes from 80\.8 MB to 152\.8 MB \(\+72 MB\), highest 152\.8 MB at 14:54:03\.206\.$/);
  assert.match(memory[1], /^Its largest step is \+24\.8 MB, between 14:54:02\.622 and 14:54:02\.710, while 'compile water\.frag' ran \(70\.0 ms, 6\.0 MB allocated in it\)\.$/);
  const pool = section(r, 'memory').series[0];
  assert.equal(pool.name, 'pool_mb');
  assert.ok(pool.values.length <= 121 && pool.values.length === pool.times.length && pool.values[0] === 80800 && pool.values.at(-1) === 152800);
  // Errors and warnings grouped, with counts, first and last (resume.md: 2 errors, 6 warnings).
  assert.match(said(r, 'messages')[0], /^2 errors and 6 warnings in 10 log lines, 2 different messages\.$/);
  assert.deepEqual(table(r, 'messages', 'Messages').rows.map((x) => x.cells), [
    ['error', '[net] connection to 10.0.0.5:7777 lost', '2', '14:54:02.464', '14:54:02.908'],
    ['warning', '[render] texture atlas.png has no mipmaps', '6', '14:54:01.498', '14:54:03.073'],
  ]);
  // The time line ties a log line to the zone and the frame it fell in, and points at all three.
  const line = table(r, 'timeline', 'What happened').rows;
  const lost = line.find((x) => x.cells[1] === 'error');
  assert.match(lost.cells[2], /^\[net\] connection to 10\.0\.0\.5:7777 lost — during '(scripts|draw scene|physics)', in a frame of 2\.2\d ms$/);
  assert.deepEqual(lost.refs.map((x) => r.files[x.file].name), ['logs.txt', 'trace.json', 'trace.json', 'trace.json']);
  assert.ok(line.some((x) => x.cells[1] === 'slow frame' && /^a frame of 82\.1 ms: 'compile water\.frag' took 70\.0 ms$/.test(x.cells[2])));
  assert.ok(line.some((x) => x.cells[1] === 'marker' && x.cells[2] === '[page] level loaded: 42 rooms'));
  assert.deepEqual(line.map((x) => x.cells[0]), line.map((x) => x.cells[0]).slice().sort(), 'in time order');
  // The black box's own summary is kept, each line with its place in resume.md.
  assert.ok(said(r, 'black-box').includes('E connection to 10.0.0.5:7777 lost (×2)'));
  assert.ok(refsHold(loaded, true) > 100);
});

test("a crash's report says the crash first, and ends its time line with it", async () => {
  const loaded = await reports.load([CRASH]);
  assert.match(said(loaded.report, 'summary')[0], /^EcoleDemo\. The program crashed: crash — signal 11 at 0x0\.$/);
  assert.equal(section(loaded.report, 'summary').statements[0].tone, 'error');
  assert.match(said(loaded.report, 'frames')[1], /^0 frames are slow/);
  const line = table(loaded.report, 'timeline', 'What happened').rows;
  assert.deepEqual(line.at(-1).cells.slice(1), ['crash', 'signal 11 at 0x0']);
  assert.ok(line.some((x) => /save file is corrupt: slot 2/.test(x.cells[2])));
  refsHold(loaded, true);
});

test("a black box report's files given one by one are the same report as its folder", async () => {
  const folder = await reports.load([SLOW]);
  const files = await reports.load(['.frog-trace-report', 'logs.txt', 'resume.md', 'trace.json'].map((f) => path.join(SLOW, f)));
  assert.deepEqual(files.report, folder.report);
  // The trace alone has no clock: times are counted from its first event, and it says so.
  const alone = await reports.load([path.join(SLOW, 'trace.json')]);
  assert.match(said(alone.report, 'summary')[1], /^What was recorded covers 1\.74 s, from \+0\.000 s to \+1\.74\d s \(times are counted from the trace's start: no file gives a clock\)\.$/);
  // The logs alone: a time of day, no date.
  const logs = await reports.load([path.join(SLOW, 'logs.txt')]);
  assert.match(said(logs.report, 'summary')[0], /^What was recorded covers 1\.5\d s, from 14:54:01\.498 to 14:54:03\.073\.$/);
  // The trace and the logs without the summary: the trace's own log lines place it on the logs' clock.
  const two = await reports.load([path.join(SLOW, 'trace.json'), path.join(SLOW, 'logs.txt')]);
  assert.match(said(two.report, 'frames')[0], /longest 82\.1 ms at 14:54:02\.62\d\.$/);
  assert.deepEqual(notes(two.report), []);
});

test('what a file is comes from its content, not its name', async () => {
  await withTemp(async (dir) => {
    const names = { 'a.bin': 'trace.json', 'b.jpg': 'logs.txt', 'c': 'resume.md' };
    for (const [as, from] of Object.entries(names)) fs.copyFileSync(path.join(SLOW, from), path.join(dir, as));
    fs.copyFileSync(sample('logs-pino.ndjson'), path.join(dir, 'trace.json'));
    const r = (await reports.load([dir])).report;
    assert.deepEqual(Object.fromEntries(r.files.map((f) => [f.name, f.kind])), { 'a.bin': 'trace', 'b.jpg': 'logs', c: 'black-box-summary', 'trace.json': 'json-logs' });
  });
});

test('Chrome trace events: the object form as Node writes it, the array form with zones begun and ended', async () => {
  const node = await reports.load([sample('chrome-trace-node.json')]);
  assert.deepEqual(kinds(node.report), ['trace']);
  assert.deepEqual(notes(node.report), ['info: 10 events of other kinds (flows, async, samples) are not read']);
  assert.match(said(node.report, 'zones')[0], /^96 zones under 22 names, /);
  assert.equal(table(node.report, 'zones', 'The longest zones').rows[0].cells[1], 'JavaScriptMainThread');
  assert.equal(section(node.report, 'frames'), undefined, 'a trace without frames has no frames section');
  refsHold(node, true);
  const array = await reports.load([sample('chrome-trace-array.json')]);
  assert.deepEqual(notes(array.report), ["info: 1 zones begin and never end: they are shown open, to the trace's end"]);
  assert.match(said(array.report, 'frames')[0], /^30 frames: median 5\.50 ms, 95 % under 5\.50 ms, longest 44\.5 ms at \+0\.283 s\.$/);
  assert.match(said(array.report, 'frames')[1], /^1 frame is slow: 16\.7 ms or more \(a 60 Hz frame\)\.$/);
  const slowest = table(array.report, 'frames', 'The slowest frames').rows[0];
  assert.equal(slowest.cells[2], 'UpdateLayoutTree 41.0 ms (92 %); Paint 3.00 ms (7 %); Composite 900 µs (2 %) on Compositor');
  assert.equal(slowest.cells[3], 'GCEvent (major)');
  // A counter with several values is a series each; one that counts bytes is said as a size.
  assert.deepEqual(section(array.report, 'memory').series.map((s) => `${s.name} ${s.first} ${s.last}`), ['UpdateCounters.jsHeapSizeUsed 3.8 MB 8.0 MB', 'UpdateCounters.nodes 1200 1287']);
  refsHold(array, true);
});

test('a Tracy capture exported as JSON is a trace that says where it comes from', async () => {
  const loaded = await reports.load([sample('tracy-export.json')]);
  assert.equal(loaded.report.title, 'EcoleDemo');
  assert.equal(loaded.report.subtitle, 'trace (Tracy capture)');
  assert.match(said(loaded.report, 'frames')[0], /^50 frames: median 8\.52 ms, 95 % under 8\.74 ms, longest 61\.3 ms at \+0\.264 s\.$/);
  assert.match(said(loaded.report, 'frames')[1], /^1 frame is slow: 25\.6 ms or more \(three times the median frame\)\.$/);
  const slowest = table(loaded.report, 'frames', 'The slowest frames').rows[0];
  assert.match(slowest.cells[2], /^LoadChunk 58\.7 ms \(96 %\)/);
  assert.equal(slowest.cells[3], 'warning: chunk 4,7 loaded from disk (cache miss)');
  assert.match(said(loaded.report, 'memory')[1], /^Its largest step is \+96\.4 MB, .* while 'LoadChunk' ran \(58\.7 ms\)\.$/);
  refsHold(loaded, true);
});

test('JSON logs: one object a line, a list of objects; text logs with times', async () => {
  const pino = await reports.load([sample('logs-pino.ndjson')]);
  assert.deepEqual(kinds(pino.report), ['json-logs']);
  assert.match(said(pino.report, 'summary')[0], /^What was recorded covers 11\.00 s, from 13:20:00\.000 to 13:20:11\.000, on 2026-12-03\.$/);
  assert.deepEqual(table(pino.report, 'messages', 'Messages').rows.map((x) => x.cells), [
    ['error', '[api] upstream timed out: ETIMEDOUT 10.0.0.9:5432', '3', '13:20:06.040', '13:20:08.290'],
    ['error', '[api] out of memory, shutting down', '1', '13:20:11.000', ''],
    ['warning', '[api] slow query', '5', '13:20:01.270', '13:20:09.270'],
  ]);
  refsHold(pino, true);
  const array = await reports.load([sample('logs-array.json')]);
  assert.deepEqual(kinds(array.report), ['json-logs']);
  assert.match(said(array.report, 'summary')[0], /covers 11\.60 s, from 13:20:00\.000 to 13:20:11\.600, on 2026-12-03\.$/);
  assert.deepEqual(table(array.report, 'messages', 'Messages').rows.map((x) => x.cells.slice(0, 3)), [['error', '[sync] batch failed: IOError: disk full', '2'], ['warning', '[sync] retrying batch', '3']]);
  refsHold(array, true);
  const text = await reports.load([sample('logs-text.log')]);
  assert.deepEqual(kinds(text.report), ['logs']);
  // A stack trace under an error is that error's, and counted as its lines.
  assert.deepEqual(table(text.report, 'messages', 'Messages').rows[0].cells, ['error', '[worker-1] job 11 failed: connection reset (+3 lines)', '1', '13:20:08.000', '']);
  assert.match(said(text.report, 'messages')[0], /^1 error and 3 warnings in 14 log lines, 3 different messages\.$/);
  refsHold(text, true);
});

test("FrogLight's memory map and heap profile: each map a table, and what grew between the first and the last", async () => {
  const loaded = await reports.load([sample('froglight-memory.txt')]);
  const r = loaded.report;
  assert.deepEqual(kinds(r), ['memory-map']);
  assert.equal(said(r, 'memory')[0], 'Private bytes go from 14.2 MB (at 2 s) to 26.8 MB (at the exit): +12.6 MB.');
  assert.deepEqual(section(r, 'memory').tables.map((t) => t.title), ['Memory map: at 2 s', 'Memory map: at 10 s', 'Memory map: at the exit', 'Heap profile', 'What grew between the first map and the last']);
  const first = table(r, 'memory', 'Memory map: at 2 s').rows;
  assert.deepEqual(first[1].cells, ['when the window was made', '6.4 MB', 'loaded d3d11.dll, dxgi.dll']);
  assert.deepEqual([first.find((x) => x.cells[0] === 'write-combined (GPU driver)').depth, first.find((x) => x.cells[0] === '0x00021a40000 write-combined').depth], [0, 1]);
  assert.deepEqual(table(r, 'memory', 'What grew').rows.map((x) => x.cells), [
    ['heap 0 (process heap: Rust, CRT)', '6.1 MB', '15.7 MB', '+9.6 MB'],
    ["of the process heap: Rust's live allocations", '4.9 MB', '13.7 MB', '+8.8 MB'],
    ['write-combined (GPU driver)', '2.0 MB', '4.4 MB', '+2.4 MB'],
    ['0x00021a40000 write-combined', '1.0 MB', '3.4 MB', '+2.4 MB'],
    ['other VirtualAlloc, appeared when the window was made', '3.3 MB', '3.7 MB', '+410 KB'],
  ]);
  assert.deepEqual(table(r, 'memory', 'Heap profile').rows.slice(0, 2).map((x) => x.cells.slice(0, 2)), [['lilyframe_ui_core', '6.2 MB'], ['lilyframe_host', '4.1 MB']]);
  assert.ok(table(r, 'memory', 'Heap profile').rows.some((x) => x.cells[2] === 'one block' && x.cells[1] === '1.0 MB'));
  refsHold(loaded, true);
});

test("Scalpel's own JSON (measure --json): its cases, roles and processes", async () => {
  const loaded = await reports.load([sample('scalpel-measure.json')]);
  const r = loaded.report;
  assert.deepEqual(kinds(r), ['scalpel-export']);
  const doc = JSON.parse(fs.readFileSync(sample('scalpel-measure.json'), 'utf8'));
  const [name, c] = Object.entries(doc.cases)[0];
  assert.equal(r.title, name);
  assert.equal(said(r, 'processes')[0], `${name}: ${c.processes} processes, ${c.footprint.toFixed(1)} MB (${c.command}).`);
  assert.deepEqual(table(r, 'processes', `${name}: by role`).rows.map((x) => x.cells[0]), Object.keys(c.roles));
  assert.equal(table(r, 'processes', `${name}: its processes`).rows.length, c.lastProcesses.length);
  refsHold(loaded, true);
});

// ---- hostile input ----

test('a file cut anywhere is read up to the cut, and says where: never a throw', async () => {
  const text = fs.readFileSync(path.join(SLOW, 'trace.json'), 'utf8');
  const whole = await reportOf('trace.json', text);
  let last = Infinity;
  for (const at of [text.length - 3, text.length - 5, 60000, 20000, 9000, 700, 260, 120, 30, 2, 1]) {
    const r = await reportOf('trace.json', text.slice(0, at));
    const fault = r.notes.find((n) => /the JSON is cut/.test(n.text));
    assert.ok(fault, `cut at ${at}: ${notes(r).join('; ')}`);
    const zones = section(r, 'zones') ? Number(/^(\d+) zones?/.exec(said(r, 'zones')[0])[1]) : 0;
    assert.ok(zones <= last, 'a shorter file never gives more');
    last = zones;
    if (at >= 9000) {
      assert.equal(r.files[0].kind, 'trace');
      assert.match(fault.text, /; the \d+ events before it are read$/);
      assert.equal(fault.line, text.slice(0, at).split('\n').length);
      assert.ok(zones > 0);
    }
  }
  assert.equal(Number(/^(\d+) zones/.exec(said(whole, 'zones')[0])[1]), 644);
  // Every other sample cut at a hundred places: a report each time.
  const lib = await reports.library();
  for (const name of ['chrome-trace-node.json', 'logs-pino.ndjson', 'logs-array.json', 'logs-text.log', 'froglight-memory.txt', 'scalpel-measure.json', 'tracy-export.json']) {
    const full = fs.readFileSync(sample(name), 'utf8');
    for (let i = 0; i < 100; i++) {
      const r = JSON.parse(lib.read([name], [full.slice(0, Math.floor((full.length * i) / 100))]));
      assert.ok(Array.isArray(r.sections) && r.sections.length >= 1, `${name} cut at ${i} %`);
    }
  }
});

test('malformed and hostile JSON leaves a note that says what and where', async () => {
  const noteOf = async (text) => notes(await reportOf('x', text)).join(' | ');
  assert.match(await noteOf('{"traceEvents":[{"ph":"X","ts":1,"dur":2,"name":"a"},oops]}'), /warning: the JSON is malformed at line 1, near 'oops\]\}': the rest is not read; the 1 events before it are read/);
  assert.match(await noteOf('{"a":1}'), /error: not recognised: a JSON object that is not a trace \(no traceEvents\), a log or a Scalpel export \(its members: a\)/);
  assert.match(await noteOf('[1,2,3]'), /error: not recognised: a JSON list whose entries are neither trace events \(no ph\) nor log entries \(no message\)/);
  assert.match(await noteOf('{"a":'), /error: not recognised: it starts as JSON, but the JSON is cut/);
  assert.match(await noteOf(''), /warning: the file is empty/);
  assert.match(await noteOf(' \n\t '), /warning: the file is empty/);
  assert.match(await noteOf('hello world\nnothing here'), /error: not recognised: not a trace, a log, a black box report, a Scalpel export or a memory output \(it starts with 'hello world'\)/);
  assert.match(await noteOf('tracy\u0000\u0001\u0002binary'), /this looks like a Tracy capture in its binary form; export it as JSON/);
  assert.match(await noteOf(Buffer.from([0x89, 0x50, 0x4e, 0x47, 0xff, 0xfe, 0x00, 0x10]).toString('utf8')), /error: not recognised: it does not look like text/);
  // Nesting past the reader's depth stops the reading there.
  assert.match(await noteOf(`{"traceEvents":[${'['.repeat(500)}`), /the JSON nests deeper than 64 levels/);
  assert.match(await noteOf('['.repeat(200000)), /nests deeper than 64 levels/);
  // Events that are not events are left out and counted; numbers out of range do not overflow.
  const odd = await reportOf('t', '{"traceEvents":[1,"x",null,[],{"ph":"X","ts":1e400,"dur":-5,"name":"a","pid":"p","tid":{}},{"ph":"X","ts":"12","dur":99999999999999999999999,"name":7},{"ph":"E","ts":3},{"ph":"Q"},{}]}');
  assert.deepEqual(notes(odd), ['info: 1 zone ends have no beginning: left out'.replace('1 zone ends', '1 zone ends'), 'info: 2 events of other kinds (flows, async, samples) are not read', 'warning: 4 entries of the event list are not objects: left out']);
  assert.match(said(odd, 'zones')[0], /^2 zones under 2 names/);
  assert.equal(table(odd, 'zones', 'The longest zones').rows[0].cells[3], '2500 h 00 min');
  // Text that only looks like something: an escape cut, a lone surrogate, a huge number as a time.
  const logs = await reportOf('l', '{"level":"error","msg":"a\\ud83d b \\u00e9 \\q","time":1e99}\n{"level":"warn","msg":"\\u12"}\n{"msg":');
  assert.deepEqual(table(logs, 'messages', 'Messages').rows.map((x) => x.cells[1]), ['a\ufffd b é \\q', '\\u12']);
  assert.match(notes(logs).join('|'), /1 lines are not a JSON object \(the first: line 3\): kept as text/);
  // A byte order mark before the first line (some programs write one) hides neither a JSON line nor a text line.
  const marked = await reportOf('l', '\ufeff{"level":"error","msg":"first"}\n{"level":"warn","msg":"second"}\n');
  assert.deepEqual([kinds(marked), notes(marked), table(marked, 'messages', 'Messages').rows.map((x) => x.cells[1])], [['json-logs'], [], ['first', 'second']]);
  const markedText = await reportOf('l', '\ufeff12:00:00.000 [E] first\n12:00:01.000 [W] second\n');
  assert.deepEqual([kinds(markedText), table(markedText, 'messages', 'Messages').rows.map((x) => x.cells.slice(1, 4))], [['logs'], [['first', '1', '12:00:00.000'], ['second', '1', '12:00:01.000']]]);
  // Half a surrogate pair, in every place one can stand, is the replacement character and never a failure.
  const halves = await reportOf('l', '{"level":"error","msg":"\\ud83d"}\n{"level":"error","msg":"\\ude00 x"}\n{"level":"error","msg":"\\ud83d\\ud83d\\ude00"}\n');
  assert.deepEqual(table(halves, 'messages', 'Messages').rows.map((x) => x.cells[1]), ['\ufffd', '\ufffd x', '\ufffd\ud83d\ude00']);
});

test('sizes and counts are bounded: a huge file, a huge count, a huge line', async () => {
  const lib = await reports.library();
  const limits = JSON.parse(lib.limits());
  assert.deepEqual(limits, { file: 33554432, files: 64, total: 67108864 });
  // A text past the bound is refused before it is looked at.
  const huge = 'x'.repeat(limits.file + 1);
  let started = Date.now();
  let r = JSON.parse(lib.read(['huge.log'], [huge]));
  assert.ok(Date.now() - started < 2000, 'refused at once');
  assert.deepEqual(kinds(r), ['too-large']);
  assert.match(notes(r)[0], /^error: the file holds 32\.0 MB of text, more than the 32\.0 MB read from one file: it is not read$/);
  // The files together are bounded too, and so is their number.
  const big = 'y'.repeat(limits.file);
  r = JSON.parse(lib.read(['a', 'b', 'c'], [big, big, 'z']));
  assert.deepEqual(kinds(r), ['unknown', 'unknown', 'too-large']);
  assert.match(notes(r).at(-1), /with this file the report holds more than 64\.0 MB of text: it is not read/);
  r = JSON.parse(lib.read(Array.from({ length: 70 }, (_, i) => `f${i}`), Array.from({ length: 70 }, () => '12:00:00 ok')));
  assert.equal(r.files.length, 64);
  assert.equal(r.notes.filter((n) => /more than 64 files/.test(n.text)).length, 6);
  // More events than the reader keeps: it stops, and says so; the time it takes stays small.
  const event = '{"ph":"X","pid":1,"tid":1,"ts":%,"dur":5,"cat":"c","name":"n"}';
  const many = `[${Array.from({ length: 260000 }, (_, i) => event.replace('%', i * 10)).join(',\n')}]`;
  started = Date.now();
  r = JSON.parse(lib.read(['many.json'], [many]));
  assert.ok(Date.now() - started < 20000, `read in ${Date.now() - started} ms`);
  assert.ok(notes(r).some((n) => /the JSON holds more than 1500000 values \(line \d+\): the rest is not read; the \d+ events before it are read/.test(n)), notes(r).join('|'));
  const read = Number(/^(\d+) zones/.exec(said(r, 'zones')[0])[1]);
  assert.ok(read > 100000 && read <= 200000, `${read} zones kept`);
  // More log lines than are kept, and one line of ten megabytes: cut, counted, said.
  const lines = `${'12:00:00.000 [E] boom\n'.repeat(200500)}12:00:01.000 [W] ${'w'.repeat(10000000)}\n`;
  r = JSON.parse(lib.read(['many.log'], [lines]));
  assert.ok(notes(r).includes('warning: more than 200000 log lines: the rest is not read'));
  assert.match(said(r, 'messages')[0], /^200000 errors and 0 warnings in 200000 log lines, 1 different message\.$/);
  r = JSON.parse(lib.read(['long.log'], [`12:00:01.000 [W] ${'w'.repeat(10000000)}\n`]));
  assert.equal(table(r, 'messages', 'Messages').rows[0].cells[1].length, 401, 'a message is cut');
  assert.ok(JSON.stringify(r).length < 20000, 'and the report stays small');
  // More events than are kept, in events small enough that the values' own bound is not met first.
  r = JSON.parse(lib.read(['small.json'], [`[${'{"ph":"X","ts":1},\n'.repeat(200001)}{"ph":"X","ts":2}]`]));
  assert.ok(notes(r).some((n) => /^warning: more than 200000 trace events: the rest is not read$/.test(n)), notes(r).join('|'));
  assert.match(said(r, 'zones')[0], /^200000 zones /);
  // JSON logs past the bound, a line each and as one list; and lines whose values pass the reader's own bound.
  r = JSON.parse(lib.read(['many.ndjson'], ['{"msg":"a","level":"error"}\n'.repeat(200001)]));
  assert.ok(notes(r).includes('warning: more than 200000 log lines: the rest is not read'), notes(r).join('|'));
  assert.match(said(r, 'messages')[0], /^200000 errors and 0 warnings in 200000 log lines, 1 different message\.$/);
  r = JSON.parse(lib.read(['list.json'], [`[${'{"msg":"a","level":"error"},'.repeat(200001)}{"msg":"z"}]`]));
  assert.ok(notes(r).includes('warning: more than 200000 log entries: the rest is not read'), notes(r).join('|'));
  assert.match(said(r, 'messages')[0], /^200000 errors and 0 warnings in 200000 log lines, 1 different message\.$/);
  r = JSON.parse(lib.read(['wide.ndjson'], ['{"msg":"a","level":"error","a":1,"b":2,"c":3,"d":4,"e":5,"f":6,"g":7}\n'.repeat(190000)]));
  assert.ok(notes(r).some((n) => /^warning: the JSON holds more than 1500000 values/.test(n)), notes(r).join('|'));
  assert.ok(!notes(r).some((n) => /not a JSON object/.test(n)), 'the lines past the bound are not called malformed');
  const kept = Number(/^(\d+) errors/.exec(said(r, 'messages')[0])[1]);
  assert.ok(kept > 100000 && kept < 190000, `${kept} lines kept`);
  // A million lines of nothing.
  r = JSON.parse(lib.read(['blank'], ['\n'.repeat(1500000)]));
  assert.ok(notes(r).some((n) => /more than 1000000 lines/.test(n)) && notes(r).some((n) => /the file is empty/.test(n)));
});

test('the host reads only regular files, within the bounds, and says what it left', { skip: process.platform === 'win32' && 'needs /dev/zero, /proc and symbolic links' }, async () => {
  await withTemp(async (dir) => {
    fs.writeFileSync(path.join(dir, 'ok.log'), '12:00:00 ERROR boom\n');
    fs.mkdirSync(path.join(dir, 'inner'));
    fs.writeFileSync(path.join(dir, 'inner', 'deep.log'), '12:00:00 ERROR hidden\n');
    fs.symlinkSync('/dev/zero', path.join(dir, 'zero'));
    fs.symlinkSync(path.join(dir, 'gone'), path.join(dir, 'dangling'));
    const limits = { file: 64, files: 3, total: 100 };
    fs.writeFileSync(path.join(dir, 'big.log'), 'x'.repeat(65));
    const g = reports.gather([dir, '/dev/zero', path.join(dir, 'missing'), '/proc/self/mem'], limits);
    assert.deepEqual(g.names, ['ok.log']);
    assert.deepEqual(g.skipped.map((s) => `${s.name}: ${s.why}`), [
      'big.log: it holds 0.0 MB, more than the 0 MB read from one file: it is not read',
      'dangling: it cannot be read (ENOENT)',
      'zero: it is not a regular file',
      'zero: it is not a regular file',
      `${path.join(dir, 'missing')}: it cannot be read (ENOENT)`,
      'mem: it holds 0.0 MB, more than the 0 MB read from one file: it is not read'.replace('mem: it holds 0.0 MB, more than the 0 MB read from one file: it is not read', g.skipped.at(-1).name + ': ' + g.skipped.at(-1).why),
    ]);
    // A folder's own folders are not gone into.
    assert.ok(!g.names.includes('deep.log'));
    // The count and the total.
    for (let i = 0; i < 6; i++) fs.writeFileSync(path.join(dir, `n${i}.log`), 'x'.repeat(40));
    const more = reports.gather([dir], limits);
    assert.deepEqual(more.names, ['n0.log', 'n1.log', 'ok.log']);
    assert.ok(more.skipped.some((s) => /with it the report holds more than 0 MB/.test(s.why)));
    assert.ok(reports.gather([dir], { file: 64, files: 2, total: 1000 }).skipped.some((s) => /more than 2 files/.test(s.why)));
    // What was left is a note of the report, and the rest is read.
    const loaded = await reports.load([path.join(dir, 'ok.log'), '/dev/zero', path.join(dir, 'missing')]);
    assert.deepEqual(notes(loaded.report), ['error: zero: it is not a regular file', `error: ${path.join(dir, 'missing')}: it cannot be read (ENOENT)`]);
    assert.match(said(loaded.report, 'messages')[0], /^1 error/);
    // Nothing at all to read is still a report.
    const nothing = await reports.load([path.join(dir, 'missing')]);
    assert.deepEqual(said(nothing.report, 'summary'), ['Nothing could be read from what was given.']);
  });
});

test('a report\'s text for a terminal says each statement with where it comes from', async () => {
  const loaded = await reports.load([SLOW]);
  const text = reports.textOf(loaded.report, { rows: 2 });
  assert.match(text, /^ScalpelSample — slow frame \(logs, black box summary, trace\)\n {2}\.frog-trace-report: black-box-marker, 1 lines\n/);
  assert.match(text, /\n {2}!! 2 errors and 6 warnings in 10 log lines, 2 different messages\. {2}\[logs\.txt:6\]\n/);
  assert.match(text, /\n {5}14:54:02\.628 \| 82\.1 ms \| compile water\.frag 70\.0 ms \(85 %\), 6\.0 MB allocated; outside any zone 9\.88 ms \(12 %\) {2}\[trace\.json:606, trace\.json:609\]\n/);
  assert.match(text, /\n {5}… 8 more rows\n {5}… 191 shorter frames are not listed\n/);
});

// ---- two reports compared ----

test('two reports compared: every figure both have, with the change', async () => {
  const c = (await reports.compare([SLOW], [CRASH])).report;
  assert.equal(c.title, 'ScalpelSample — slow frame and EcoleDemo — crash');
  const rows = Object.fromEntries(table(c, 'compare', 'A: ').rows.map((x) => [x.cells[0], [...x.cells.slice(1), x.tone]]));
  assert.deepEqual(rows['Frames'], ['201', '240', '+39 (19 %)', 'info']);
  assert.deepEqual(rows['Longest frame'], ['82.1 ms', '2.27 ms', '-79.8 ms (97 %)', 'info']);
  assert.deepEqual(rows['Slow frames'], ['1', '0', '-1 (100 %)', 'info']);
  assert.deepEqual(rows['Errors'], ['2', '3', '+1 (50 %)', 'warning']);
  assert.deepEqual(rows['pool_mb at the start'], ['80.8', '80.8', '=', 'info']);
  assert.deepEqual(rows['render: draw scene (own time)'].slice(2), ['+45.2 ms (19 %)', 'warning']);
  assert.match(said(c, 'compare')[0], /^18 figures in both; \d+ are more than a tenth higher in B\.$/);
  assert.match(said(c, 'compare')[1], /^1 figure only in A, 0 only in B/);
  // A report against itself changes nothing; reports with nothing in common say so.
  const same = (await reports.compare([SLOW], [SLOW])).report;
  assert.ok(table(same, 'compare', 'A: ').rows.every((x) => x.cells[3] === '=' && x.tone === 'info'));
  const apart = (await reports.compare([sample('logs-text.log')], [sample('froglight-memory.txt')])).report;
  assert.match(said(apart, 'compare')[0], /^The two reports have no figure in common/);
});

// ---- the interface: a report's screen ----

const loadedInto = (s, loaded, compared = false) => ui.update(ui.update(s, { type: 'report-loading' }), { type: 'report', loaded, compared });

test('a report is a screen over the trees: its crumbs and keys, a line shown and hidden, back', async () => {
  let s = ui.initial({ now: 1, trees: [], panes: true });
  assert.ok(ui.view(s).keys.some(([key, what]) => key === 'o' && what === 'open a report'));
  // o asks for files, and for the example to show meanwhile (the next test).
  assert.deepEqual(ui.update(s, 'o').effects, [{ kind: 'open-report', compareWith: null }, { kind: 'load-report', example: true }]);
  s = ui.update(s, { type: 'report-loading' });
  assert.equal(ui.view(s).status.busy, true);
  s = ui.update(s, { type: 'report', loaded: await reports.load([SLOW]) });
  let v = ui.view(s);
  assert.equal(v.screen, 'report');
  assert.equal(v.status.busy, false);
  assert.deepEqual(v.crumbs, ['running trees', 'ScalpelSample — slow frame']);
  assert.deepEqual(v.keys.map(([key]) => key), ['o', 'c', 'L', 'q']);
  assert.deepEqual(v.report.sections.map((x) => x.id), ['summary', 'frames', 'zones', 'memory', 'messages', 'timeline', 'black-box']);
  // Each ref carries its file's name and its line's text, for the page.
  const ref = v.report.sections[1].tables[0].rows[0].refs[0];
  assert.deepEqual({ ...ref, text: ref.text.slice(0, 12) }, { file: 3, line: 606, name: 'trace.json', text: '{"ph":"X","p' });
  // How wide the page draws each column, and its bars.
  assert.deepEqual(v.report.sections[1].tables[0].kinds, ['short', 'num', 'wide', 'wide']);
  assert.ok(v.report.sections[1].tables[0].bars && v.report.sections[1].tables[0].rows[0].share === 100);
  assert.ok(v.report.sections[3].series[0].spark.every((h) => Number.isInteger(h) && h >= 0 && h <= 100));
  // A ref clicked: its line under the bar; clicked again, or Esc: hidden.
  s = ui.update(s, { type: 'report-ref', file: 3, line: 606 });
  v = ui.view(s);
  assert.match(v.message, /^trace\.json:606 {3}\{"ph":"X","pid":1,"tid":129925,"ts":[\d.]+,"dur":82076\.987,"cat":"frame","name":"frame"\},$/);
  assert.deepEqual(v.keys[0], ['esc', 'hide the line']);
  assert.equal(ui.view(ui.update(s, { type: 'report-ref', file: 3, line: 606 })).message, null);
  assert.equal(ui.view(ui.update(s, 'escape')).screen, 'report');
  assert.equal(ui.view(ui.update(s, 'escape')).message, null);
  // A ref that is not one changes nothing.
  for (const bad of [{ file: 99, line: 1 }, { file: 'x', line: 1 }, { file: 1.5, line: 2 }, {}]) assert.equal(ui.update(s, { type: 'report-ref', ...bad }), s);
  // c asks for the report to compare with; q goes back to the trees.
  assert.deepEqual(ui.update(s, 'c').effects, [{ kind: 'open-report', compareWith: [SLOW] }]);
  assert.equal(ui.view(ui.update(ui.update(s, 'escape'), 'q')).screen, 'trees');
  // The comparison is a screen over the report; it offers no comparison of its own.
  const compared = loadedInto(s, await reports.compare([SLOW], [CRASH]), true);
  v = ui.view(compared);
  assert.deepEqual(v.crumbs, ['running trees', 'ScalpelSample — slow frame', 'comparison']);
  assert.deepEqual(v.keys.map(([key]) => key), ['o', 'L', 'q']);
  assert.equal(ui.update(compared, 'c'), compared);
  assert.equal(ui.view(ui.update(compared, 'q')).crumbs.length, 2);
  // What is not a report says so, and leaves the screen as it was.
  const refused = ui.update(ui.update(ui.initial({ now: 1, trees: [] }), { type: 'report-loading' }), { type: 'report', loaded: { report: { nope: true } } });
  assert.deepEqual([ui.view(refused).screen, ui.view(refused).message, ui.view(refused).status.busy], ['trees', 'the report could not be read', false]);
  const failed = ui.update(ui.update(ui.initial({ now: 1, trees: [] }), { type: 'report-loading' }), { type: 'error', effect: 'report', message: 'report: boom' });
  assert.deepEqual([ui.view(failed).message, ui.view(failed).status.busy], ['report: boom', false]);
});

test('where there is no report yet the example is shown, said to be one, and gives way to the first report read', async () => {
  // The example is a real black box report, read by the same reader, and light.
  const files = fs.readdirSync(reports.EXAMPLE);
  assert.deepEqual(files.sort(), ['.frog-trace-report', 'logs.txt', 'resume.md', 'trace.json']);
  const bytes = files.reduce((n, f) => n + fs.statSync(path.join(reports.EXAMPLE, f)).size, 0);
  assert.ok(bytes < 48 * 1024, `the example weighs ${bytes} bytes`);
  const example = await reports.example();
  assert.equal(example.report.example, true);
  assert.deepEqual(example.paths, []);
  assert.deepEqual(notes(example.report), []);
  assert.match(said(example.report, 'summary')[0], /^ExampleGame\. The black box wrote this report because of: slow frame — frame of 81\.4 ms/);
  assert.match(said(example.report, 'frames')[1], /^1 frame is slow/);
  assert.match(said(example.report, 'messages')[0], /^2 errors and \d warnings in 9 log lines/);
  refsHold(example, true);
  // o from the trees: the dialog is asked for and the example read; it arrives as a report's screen that says so.
  const got = (effect) => new Promise((resolve) => ui.perform(effect, resolve, {}));
  let s = ui.update(ui.initial({ now: 1, trees: [], panes: true }), 'o');
  assert.equal(ui.view(s).status.busy, true);
  s = ui.update({ ...s, effects: [] }, await got({ kind: 'load-report', example: true }));
  let v = ui.view(s);
  assert.deepEqual([v.screen, v.status.busy, v.crumbs], ['report', false, ['running trees', 'example report']]);
  assert.deepEqual(v.report.example, { label: 'Example', hint: 'This is an example, not your data. Open a trace, logs or a black box report (o), or give its path on the command line.' });
  // It offers to open a report, not to compare; o on it asks for files only.
  assert.deepEqual(v.keys.map(([key]) => key), ['o', 'L', 'q']);
  assert.equal(ui.update(s, 'c'), s);
  assert.deepEqual(ui.update(s, 'o').effects, [{ kind: 'open-report', compareWith: null }]);
  // The example a second time changes nothing.
  assert.equal(ui.view(ui.update(s, { type: 'report', loaded: example, example: true })).crumbs.length, 2);
  // A real report takes its place: one screen, no longer an example.
  const real = loadedInto(s, await reports.load([SLOW]));
  v = ui.view(real);
  assert.deepEqual([v.crumbs, v.report.example, v.status.busy], [['running trees', 'ScalpelSample — slow frame'], null, false]);
  assert.ok(v.keys.some(([key]) => key === 'c'));
  assert.equal(ui.view(ui.update(real, 'q')).screen, 'trees');
  // The example come late does not cover a report already shown.
  const late = ui.update(real, { type: 'report', loaded: example, example: true });
  assert.deepEqual(ui.view(late).crumbs, ['running trees', 'ScalpelSample — slow frame']);
  // A report's own files never say they are an example.
  assert.equal((await reports.load([reports.EXAMPLE])).report.example, undefined);
  assert.equal(ui.view(ui.update(s, { type: 'lang', lang: 'fr' })).report.example.label, 'Exemple');
});

test('a report is drawn for the terminal too, and in every language', async () => {
  const s = loadedInto(ui.initial({ now: 1, trees: [] }), await reports.load([sample('logs-text.log')]));
  const text = [].concat(ui.renderText(ui.view(s), { cols: 120, rows: 60 })).join('\n');
  assert.match(text, /logs-text\.log/);
  assert.match(text, /1 error and 3 warnings in 14 log lines, 3 different messages\./);
  for (const lang of ['fr', 'es', 'de', 'pt']) {
    const v = ui.view(ui.update(s, { type: 'lang', lang }));
    assert.notEqual(v.keys[0][1], 'open a report', `${lang}: the keys are said in it`);
    assert.notEqual(v.report.labels.lines, 'lines');
  }
});

test('the effects: files read as a report, two sets compared, a failure said', async () => {
  const got = (effect) => new Promise((resolve) => ui.perform(effect, resolve, {}));
  const one = await got({ kind: 'load-report', paths: [sample('logs-text.log')] });
  assert.deepEqual([one.type, one.compared, one.loaded.report.files[0].kind, one.loaded.paths], ['report', false, 'logs', [sample('logs-text.log')]]);
  const two = await got({ kind: 'load-report', paths: [CRASH], compareWith: [SLOW] });
  assert.deepEqual([two.type, two.compared, two.loaded.report.sections[0].id], ['report', true, 'compare']);
  // A terminal has no dialog to ask for files with.
  assert.deepEqual(await got({ kind: 'open-report' }), { type: 'error', effect: 'report', message: 'give the files to read on the command line: scalpel <file or folder>…' });
});

// ---- a live pane saved, and read back ----

/** A sample as scalpel collects one: two processes of a tree. */
function liveState() {
  const MB = 1048576;
  const proc = (pid, ppid, role, label, groups) => ({ pid, ppid, role, label, command: label, footprint: Object.values(groups).reduce((a, b) => a + b, 0), groups: { js: 0, dom: 0, native: 0, graphics: 0, code: 0, files: 0, stacks: 0, tables: 0, other: 0, ...groups }, categories: Object.entries(groups).map(([category, dirty]) => ({ category, dirty })) });
  const sampleOf = (extra) => ({ processes: [proc(100, 1, 'main', 'app', { native: 40 * MB + extra, js: 12 * MB }), proc(101, 100, 'renderer', 'app helper', { js: 30 * MB, graphics: 8 * MB + extra })], heaps: [] });
  let s = ui.initial({ now: Date.UTC(2026, 11, 3, 10, 0, 0), trees: [{ pid: 100, kind: 'electron', name: 'app 100', label: 'app', pids: [100, 101] }] });
  s = ui.update(s, 'enter');
  s = ui.update({ ...s, effects: [] }, { type: 'sample', slot: 'a', pid: 100, sample: sampleOf(0), at: Date.UTC(2026, 11, 3, 10, 0, 1) });
  s = ui.update(s, 'm');
  s = ui.update({ ...s, effects: [] }, { type: 'sample', slot: 'a', pid: 100, sample: sampleOf(3 * MB), at: Date.UTC(2026, 11, 3, 10, 0, 6) });
  return ui.update(s, 'e');
}

test('a live pane saved as a report reads back as it was drawn', async () => {
  await withTemp(async (dir) => {
    const live = { ...liveState(), message: null };
    const before = ui.view(live);
    assert.equal(before.screen, 'tree');
    assert.ok(before.tree.rows.length >= 5 && before.tree.since, 'a tree opened, with its mark');
    const saving = ui.update(live, 's');
    const effect = saving.effects.find((e) => e.kind === 'save');
    const file = path.join(dir, 'pane.json');
    fs.writeFileSync(file, `${JSON.stringify(effect.result, null, 2)}\n`);
    // The file is still the export scalpel compare reads, with the pane beside its cases.
    assert.deepEqual(Object.keys(effect.result.cases), ['app 100', 'app 100 at the mark']);
    assert.equal(effect.result.pane.name, 'app 100');
    const loaded = await reports.load([file]);
    assert.deepEqual(kinds(loaded.report), ['scalpel-export']);
    assert.deepEqual(notes(loaded.report), []);
    // The reader hands the view back value for value.
    assert.deepEqual(loaded.report.pane, JSON.parse(JSON.stringify(before)));
    // In a pane: the saved screen, drawn from the same tree, row for row; only what the report's screen owns differs.
    const after = ui.view(loadedInto(ui.initial({ now: 5, trees: [] }), loaded));
    assert.equal(after.screen, 'tree');
    assert.deepEqual(after.tree, JSON.parse(JSON.stringify(before.tree)));
    assert.deepEqual(after.tint, before.tint);
    assert.deepEqual(after.crumbs, ['running trees', 'app 100']);
    assert.deepEqual(after.keys.map(([key]) => key), ['o', 'L', 'q']);
    assert.deepEqual({ ...after.status, at: null }, { ...before.status, at: null, auto: false, busy: false, saved: true });
    assert.equal(after.status.at, before.status.at);
    assert.match(after.saved.summary[0], /^app 100: 2 processes, 9[0-9]\.\d MB/);
    // What the reader says of the export itself is still there for a page that has only the reader.
    assert.match(said(loaded.report, 'processes')[0], /^app 100: 2 processes, 96\.0 MB \(the tree below 100, at /);
    // Nothing is sampled in it: its keys do nothing but go back.
    const s = loadedInto(ui.initial({ now: 5, trees: [] }), loaded);
    for (const key of ['r', 'a', 'm', 'down', 'enter', 'g', 'c', 's']) assert.equal(ui.update(s, key), s, key);
    assert.equal(ui.view(ui.update(s, 'q')).screen, 'trees');
  });
});

test('a saved pane that is cut, tampered with or too large is refused whole, not drawn half', async () => {
  const live = { ...liveState(), message: null };
  const result = ui.update(live, 's').effects.find((e) => e.kind === 'save').result;
  const text = JSON.stringify(result);
  const cut = await reportOf('pane.json', text.slice(0, text.length - 40));
  assert.equal(cut.pane, null);
  assert.ok(notes(cut).includes('error: the saved pane is not whole (the file is cut or malformed): it is not shown'));
  // A view that is no screen of Scalpel's is not taken for one.
  for (const pane of [{ name: 'x', view: { screen: 'report', report: {} } }, { name: 'x', view: { screen: 7 } }, { name: 'x', view: [] }, { name: 'x', view: 'tree' }, 5]) {
    const loaded = { report: await reportOf('pane.json', JSON.stringify({ ...result, pane })), sources: {}, paths: [] };
    const v = ui.view(loadedInto(ui.initial({ now: 1, trees: [] }), loaded));
    assert.equal(v.screen, 'report', JSON.stringify(pane));
  }
  // What was read leniently comes back as strict JSON: a trailing comma, an odd escape, a number that is not one.
  const odd = await reportOf('pane.json', '{"groups":[],"cases":{},"pane":{"name":"n","view":{"screen":"tree","a":[1,2,],"b":"x\\qy","c":1.2.3,"e":{"f":null,},}}}');
  assert.deepEqual(odd.pane, { screen: 'tree', a: [1, 2], b: 'x\\qy', c: 0, e: { f: null } });
  // A value that is not JSON at all refuses the pane.
  assert.equal((await reportOf('pane.json', '{"groups":[],"cases":{},"pane":{"name":"n","view":{"screen":"tree","d":-}}}')).pane, null);
  const big = await reportOf('pane.json', JSON.stringify({ groups: [], cases: {}, pane: { name: 'n', view: { screen: 'tree', blob: 'x'.repeat(4100000) } } }));
  assert.equal(big.pane, null);
  assert.ok(notes(big).some((n) => /the saved pane is larger than 4000000 characters/.test(n)));
});

// ---- the command line ----

test('scalpel read: the report as text, as JSON, compared; its failures', async () => {
  const run = async (argv) => {
    let out = '';
    let err = '';
    const code = await cli.main(argv, { stdout: { write: (x) => (out += x) }, stderr: { write: (x) => (err += x) }, now: () => Date.UTC(2026, 11, 3) });
    return { code, out, err };
  };
  let r = await run(['read', SLOW, '--rows', '1']);
  assert.equal(r.code, 0);
  assert.match(r.out, /^ScalpelSample — slow frame \(logs, black box summary, trace\)\n/);
  assert.match(r.out, /\n {5}… 9 more rows\n/);
  r = await run(['read', path.join(SLOW, 'trace.json'), '--with', path.join(SLOW, 'logs.txt'), '--with', path.join(SLOW, 'resume.md'), '--format', 'json']);
  const doc = JSON.parse(r.out);
  assert.deepEqual([doc.schema, doc.command, doc.report.files.length, doc.report.title], ['scalpel/1', 'read', 3, 'ScalpelSample — slow frame']);
  assert.ok(Object.keys(doc.sources).length > 50);
  r = await run(['read', SLOW, '--against', CRASH]);
  assert.match(r.out, /^ScalpelSample — slow frame and EcoleDemo — crash \(comparison\)\n/);
  r = await run(['read', '/nonexistent/x.json']);
  assert.deepEqual([r.code, r.out, r.err], [1, '', 'scalpel: /nonexistent/x.json: it cannot be read (ENOENT)\n']);
  r = await run(['read']);
  assert.equal(r.code, 2);
  assert.match(r.err, /read takes <path>/);
  assert.match((await run(['help', 'read'])).out, /--against <path>/);
});

test("the interface's command line takes the paths of a report", () => {
  assert.deepEqual(ui.parseMenu(['--window', '--v3', 'a/trace.json', '--lang', 'fr', 'b']).reports, ['a/trace.json', 'b']);
  assert.deepEqual(ui.parseMenu(['--menu']).reports, []);
  assert.throws(() => ui.parseMenu(['--nope']), /unknown option --nope .* and the paths of files to read as a report\)/);
  // From the real command line: the reader's text, with no terminal to draw an interface in.
  const r = spawnSync(process.execPath, [path.join(TOOLS, 'scalpel.cjs'), 'read', sample('logs-text.log')], { encoding: 'utf8' });
  assert.equal(r.status, 0, r.stderr);
  assert.match(r.stdout, /1 error and 3 warnings in 14 log lines/);
  assert.equal(r.stderr, '');
});

test('the built reader is what its sources give (when frog is at hand)', { skip: !process.env.FROG_CLI && 'FROG_CLI is not set' }, () => {
  const { build, BUILT } = require('../tools/scalpel-report/build.cjs');
  assert.equal(fs.readFileSync(BUILT, 'utf8'), build(), 'run node tools/scalpel-report/build.cjs');
});

// ---- Tracy: a capture's own screen ----

test('a Tracy capture: zones with their source, statistics by zone, locks and waits, live allocations', async () => {
  const loaded = await reports.load([sample('tracy-export.json')]);
  const r = loaded.report;
  assert.ok(reports.isTracy(r));
  // Statistics by zone: how many, the total, the mean, the worst, and where its code is.
  assert.deepEqual(table(r, 'zones', 'Statistics by zone').rows.map((x) => x.cells), [
    ['zone: Render', '49', '290 ms', '5.92 ms', '6.14 ms', 'game/render.flet:77'],
    ['zone: Physics', '50', '105 ms', '2.10 ms', '2.10 ms', 'game/physics.flet:42'],
    ['zone: CullJob', '50', '75.0 ms', '1.50 ms', '1.50 ms', 'game/cull.flet:12'],
    ['zone: LoadChunk', '1', '58.7 ms', '58.7 ms', '58.7 ms', 'game/world.flet:310'],
    ['zone: Collide', '50', '45.0 ms', '900 µs', '900 µs', 'game/physics.flet:88'],
  ]);
  // Own time takes a zone's children off it: Physics holds Collide.
  assert.equal(table(r, 'zones', 'Where the time goes').rows.find((x) => x.cells[0] === 'zone: Physics').cells[2], '60.0 ms');
  // Locks: waited for and held are not zones; the longest wait is said with its thread and time.
  assert.equal(said(r, 'locks')[0], "5 waits for 1 lock, 6.16 ms in all; the longest is 5.20 ms for 'chunk cache' on Job worker 0 at +0.336 s.");
  assert.deepEqual(table(r, 'locks', 'Locks').rows.map((x) => x.cells), [['chunk cache', '5', '6.16 ms', '5.20 ms', '6.50 ms', 'game/world.flet:61']]);
  assert.ok(!table(r, 'zones', 'Statistics by zone').rows.some((x) => /chunk cache/.test(x.cells[0])));
  // Memory: the plot, then what is still allocated at the end and what grew.
  const memory = said(r, 'memory');
  assert.ok(memory.includes('3 places hold 142.0 MB still allocated at the end; the largest is LoadChunk (96.0 MB).'));
  assert.ok(memory.includes('LoadChunk grew the most over the capture: +92.0 MB, 96.0 MB at the end.'));
  assert.deepEqual(table(r, 'memory', 'Live allocations').rows.map((x) => [...x.cells, x.tone]), [
    ['LoadChunk', '96.0 MB', '412 allocations, +92.0 MB over the capture, game/world.flet:310', 'warning'],
    ['Render', '40.0 MB', '96 allocations, game/render.flet:77', 'info'],
    ['Physics', '6.0 MB', '1800 allocations, +1.0 MB over the capture, game/physics.flet:42', 'info'],
  ]);
  refsHold(loaded, true);
});

test('the time line is bounded whatever the capture holds: a block a column a row, the same rows at every zoom', async () => {
  const lib = await reports.library();
  lib.open(['t.json'], [fs.readFileSync(sample('tracy-export.json'), 'utf8')]);
  const whole = JSON.parse(lib.timeline(0, 0, 100));
  assert.deepEqual([whole.first, whole.last, whole.from, whole.to, whole.columns, whole.zones, whole.dropped], [0, 478865, 0, 478865, 100, 210, 0]);
  assert.deepEqual(whole.rows, [{ thread: 'Main thread', depth: 0 }, { thread: '', depth: 1 }, { thread: '', depth: 2 }, { thread: 'Job worker 0', depth: 0 }]);
  // A hundred columns cannot show 210 zones apart: those of one column on one row are one block that counts them.
  assert.ok(whole.blocks.length < 210 && whole.blocks.reduce((n, b) => n + b[3], 0) === 210);
  const seen = new Set();
  for (const [row, x, w, count] of whole.blocks) {
    assert.ok(row >= 0 && row < 4 && x >= 0 && w >= 1 && x + w <= 100 && count >= 1);
    if (w === 1) {
      assert.ok(!seen.has(`${row}:${x}`), 'one narrow block a column a row');
      seen.add(`${row}:${x}`);
    }
  }
  // The frames: the longest that starts in each column; the slow one stands out.
  assert.deepEqual(whole.frames.filter((d) => d > 20000000), [61250500]);
  // Zoomed onto the slow frame: each zone alone, at its depth, with its source and its line in the file.
  const near = JSON.parse(lib.timeline(260000, 330000, 100));
  assert.deepEqual(near.rows, whole.rows, 'the rows do not move with the zoom');
  assert.deepEqual([near.from, near.to, near.zones], [260000, 330000, 9]);
  assert.deepEqual(near.blocks.find((b) => b[4] === 'LoadChunk'), [0, 8, 83, 1, 'LoadChunk', 'zone', 58650500, 'game/world.flet:310', 0, 201]);
  assert.deepEqual(near.blocks.find((b) => b[4] === 'Collide').slice(0, 4), [1, 6, 1, 1]);
  // A window outside the capture, upside down or absurd is brought back within it.
  for (const [from, to, columns] of [[-5, 9e15, 100], [400000, 100, 100], [478865, 478865, 100], [9e15, 9e15, 100], [0, 0, 0], [0, 0, 1e9], [-1e15, -1, 3]]) {
    const w = JSON.parse(lib.timeline(from, to, columns));
    assert.ok(w.from >= 0 && w.to <= 478865 && w.to > w.from && w.columns >= 16 && w.columns <= 2000 && w.frames.length === w.columns, JSON.stringify([from, to, columns]));
  }
  // A capture of 180,000 zones on four threads: at most 6000 blocks, said when some are left out, in bounded time.
  const events = [];
  for (let i = 0; i < 180000; i++) events.push(JSON.stringify({ ph: 'X', pid: 1, tid: 1 + (i % 4), ts: i * 7, dur: i % 13 === 0 ? 400 : 5, name: `z${i % 50}` }));
  const started = Date.now();
  lib.open(['big.json'], [`[${events.join(',\n')}]`]);
  const big = JSON.parse(lib.timeline(0, 0, 2000));
  assert.ok(Date.now() - started < 20000, `${Date.now() - started} ms`);
  assert.equal(big.zones, 180000);
  assert.ok(big.blocks.length <= 6000 && big.blocks.length > 1000, `${big.blocks.length} blocks`);
  assert.ok(big.blocks.reduce((n, b) => n + b[3], 0) + big.dropped === 180000, 'every zone is in a block, or counted as left out');
  assert.ok(big.rows.length <= 4 * 12);
  const zoomed = JSON.parse(lib.timeline(600000, 601000, 2000));
  assert.ok(zoomed.zones < 400 && zoomed.blocks.every((b) => b[3] === 1), 'zoomed in, each zone is its own block');
  // Nothing opened, or files without a trace: an empty window, not a failure.
  lib.open(['l.log'], ['12:00:00 ERROR boom']);
  assert.deepEqual(JSON.parse(lib.timeline(0, 0, 100)).blocks, []);
  lib.open([], []);
  assert.deepEqual(JSON.parse(lib.timeline(5, 9, 100)).rows, []);
});

test('a capture in Tracy\'s own form goes to the converter, bounded in time and in what it writes', { skip: process.platform === 'win32' && 'its stand-in converter is a script run by its first line' }, async () => {
  await withTemp(async (dir) => {
    // What a .tracy file starts with, whatever it is named; and what does not.
    const capture = path.join(dir, 'capture.bin');
    fs.writeFileSync(capture, Buffer.concat([Buffer.from([0x74, 0x72, 0xfd, 0x50, 1, 4, 27]), Buffer.alloc(64, 7)]));
    assert.equal(reports.isTracyCapture(capture), true);
    for (const [name, bytes] of [['lz4', [0x74, 0x6c, 0x5a, 0x04, 0]], ['zstd', [0x74, 0x5a, 0x73, 0x74, 0]]]) {
      fs.writeFileSync(path.join(dir, name), Buffer.from(bytes));
      assert.equal(reports.isTracyCapture(path.join(dir, name)), true, name);
    }
    for (const [name, bytes] of [['short', [0x74, 0x72]], ['text', [...Buffer.from('trace')]], ['empty', []]]) {
      fs.writeFileSync(path.join(dir, name), Buffer.from(bytes));
      assert.equal(reports.isTracyCapture(path.join(dir, name)), false, name);
    }
    assert.equal(reports.isTracyCapture(path.join(dir, 'missing')), false);
    assert.equal(reports.isTracyCapture(dir), false);
    // No converter: the capture is said to be one, with what to do; the other files are read.
    const saved = process.env.SCALPEL_TRACY_EXPORT;
    delete process.env.SCALPEL_TRACY_EXPORT;
    try {
      if (!reports.tracyConverter()) {
        const without = await reports.load([capture, sample('logs-text.log')]);
        assert.deepEqual(notes(without.report), ['error: capture.bin: it is a Tracy capture, and the converter that reads one is not there (tracy-export, named by SCALPEL_TRACY_EXPORT): export the capture as JSON and give that file']);
        assert.deepEqual(kinds(without.report), ['logs']);
      }
      // A converter stood in for by a script: it is given the capture, the bound on events and the window asked for.
      const fake = (body) => {
        const file = path.join(dir, `fake-${Math.random().toString(36).slice(2)}.cjs`);
        fs.writeFileSync(file, `#!${process.execPath}\n${body}\n`);
        fs.chmodSync(file, 0o755);
        return file;
      };
      const good = fake(`const fs=require('fs');fs.writeFileSync(${JSON.stringify(path.join(dir, 'args.json'))},JSON.stringify(process.argv.slice(2)));process.stdout.write(fs.readFileSync(${JSON.stringify(sample('tracy-export.json'))}));`);
      let c = await reports.convertTracy(capture, { limit: 1 << 20, converter: good });
      assert.ok(c.text.startsWith('{"displayTimeUnit"'));
      assert.deepEqual(JSON.parse(fs.readFileSync(path.join(dir, 'args.json'), 'utf8')), [capture, '--max-events', '150000', '--max-memory', '0']);
      await reports.convertTracy(capture, { limit: 1 << 20, converter: good, window: { from: 10.7, to: 99.2 } });
      assert.deepEqual(JSON.parse(fs.readFileSync(path.join(dir, 'args.json'), 'utf8')), [capture, '--max-events', '150000', '--max-memory', '0', '--from', '10', '--to', '100']);
      // Through load: the capture's screen has its time line, and the report says it is Tracy's.
      process.env.SCALPEL_TRACY_EXPORT = good;
      const loaded = await reports.load([capture]);
      assert.deepEqual([loaded.report.files[0].name, loaded.report.files[0].kind, reports.isTracy(loaded.report), loaded.window.zones], ['capture.bin', 'trace', true, 210]);
      assert.equal((await reports.window([capture], 260000, 330000)).zones, 9);
      delete process.env.SCALPEL_TRACY_EXPORT;
      // One that writes without end is stopped at the bound; one that never ends, at its time; one that fails says so.
      const endless = fake(`const b=Buffer.alloc(65536,120);(function w(){while(process.stdout.write(b));process.stdout.once('drain',w)})();`);
      let started = Date.now();
      c = await reports.convertTracy(capture, { limit: 2 << 20, converter: endless });
      assert.deepEqual([c.text, c.why], [undefined, 'the Tracy converter wrote more than 2 MB: it was stopped']);
      assert.ok(Date.now() - started < 15000);
      started = Date.now();
      c = await reports.convertTracy(capture, { limit: 1 << 20, converter: fake('setInterval(()=>{},1000);'), timeout: 400 });
      assert.equal(c.why, 'the Tracy converter took more than 0 s: it was stopped');
      assert.ok(Date.now() - started < 10000);
      c = await reports.convertTracy(capture, { limit: 1 << 20, converter: fake("process.stderr.write('unsupported file version 0.9.1\\nmore');process.exit(3);") });
      assert.equal(c.why, 'the Tracy converter could not read it (exit 3: unsupported file version 0.9.1)');
      c = await reports.convertTracy(capture, { limit: 1 << 20, converter: path.join(dir, 'no-such-converter') });
      assert.match(c.why, /^the Tracy converter could not be started \(ENOENT\)$/);
      // What the converter writes is read as anyone's file: cut short, it is a trace cut short, not a failure.
      process.env.SCALPEL_TRACY_EXPORT = fake(`process.stdout.write(require('fs').readFileSync(${JSON.stringify(sample('tracy-export.json'))},'utf8').slice(0,9000));`);
      const cut = await reports.load([capture]);
      assert.ok(notes(cut.report).some((n) => /the JSON is cut/.test(n)) && cut.window.zones > 10);
    } finally {
      if (saved === undefined) delete process.env.SCALPEL_TRACY_EXPORT;
      else process.env.SCALPEL_TRACY_EXPORT = saved;
    }
  });
});

test("the Tracy menu: its example, its views, zoom and move, a block's source, a real capture in its place", async () => {
  const got = (effect) => new Promise((resolve) => ui.perform(effect, resolve, {}));
  const settle = async (s) => {
    let state = s;
    while (state.effects.some((e) => e.kind === 'tracy-window')) {
      const effect = state.effects.find((e) => e.kind === 'tracy-window');
      state = ui.update({ ...state, effects: [] }, await got(effect));
    }
    return state;
  };
  // The example is light, and a capture as the converter writes one.
  const size = fs.readdirSync(reports.EXAMPLE_TRACY).reduce((n, f) => n + fs.statSync(path.join(reports.EXAMPLE_TRACY, f)).size, 0);
  assert.ok(size < 48 * 1024, `${size} bytes`);
  // t from the trees: the menu, on its example, said to be one.
  let s = ui.initial({ now: 1, trees: [], panes: true });
  assert.ok(ui.view(s).keys.some(([key, what]) => key === 't' && what === 'Tracy'));
  s = ui.update(s, 't');
  assert.deepEqual(s.effects, [{ kind: 'load-report', example: true, tracy: true }]);
  s = ui.update({ ...s, effects: [] }, await got(s.effects[0]));
  let v = ui.view(s);
  assert.deepEqual([v.screen, v.status.busy, v.crumbs], ['tracy', false, ['running trees', 'Tracy: example capture']]);
  assert.equal(v.tracy.example.label, 'Example');
  assert.match(v.tracy.example.hint, /Open a Tracy capture \(o\)/);
  assert.deepEqual(v.tracy.tabs.map((t) => `${t.n} ${t.label}${t.selected ? ' *' : ''}${t.empty ? ' (empty)' : ''}`), ['1 Time line *', '2 Frames', '3 Zones', '4 Plots and memory', '5 Locks', '6 Messages', '7 Summary']);
  assert.deepEqual(v.keys.map(([key]) => key), ['1-7', '+ −', '← →', '0', 'o', 'L', 'q']);
  // The time line: rows, blocks placed in shares of the width, the frames with the slow one marked.
  const tl = v.tracy.timeline;
  assert.deepEqual([tl.from, tl.to, tl.span, tl.whole, tl.holds, tl.dropped], ['+0.000 s', '+0.479 s', '479 ms', true, '210 zones in 210 blocks', null]);
  assert.deepEqual(tl.rows.map((row) => row.thread), ['Main thread', '', '', 'Job worker 0']);
  assert.ok(tl.blocks.every((b) => /^\d+(\.\d+)?%$/.test(b.left) && /^\d+(\.\d+)?%$/.test(b.width) && b.row >= 0 && b.row < 4));
  assert.deepEqual(tl.frames.filter((f) => f.slow).map((f) => [f.title, f.height]), [['61.3 ms', 100]]);
  assert.ok(tl.blocks.some((b) => b.kind === 'lock-wait') && tl.blocks.some((b) => b.kind === 'lock-hold'));
  assert.equal(tl.blocks.find((b) => b.title.startsWith('LoadChunk')).label, 'LoadChunk', 'a wide block holds its name');
  // The slow frame's bar pressed: the window closes on it.
  s = await settle(ui.update(s, { type: 'tracy-frame', column: tl.frames.find((f) => f.slow).column }));
  v = ui.view(s);
  assert.deepEqual([v.tracy.timeline.from, v.tracy.timeline.to, v.tracy.timeline.whole, v.status.busy], ['+0.248 s', '+0.355 s', false, false]);
  // A block pressed: what it is, when, its Froglet source, its line in the file; pressed again, the window is on it.
  const chunk = v.tracy.timeline.blocks.find((b) => b.title.startsWith('LoadChunk'));
  s = ui.update(s, { type: 'tracy-block', index: chunk.index });
  v = ui.view(s);
  assert.equal(v.message, 'LoadChunk · 58.7 ms · game/world.flet:310   +0.266 s   capture.json:201');
  assert.deepEqual([v.tracy.picked.source, v.tracy.picked.ref.name, v.tracy.picked.ref.line], ['game/world.flet:310', 'capture.json', 201]);
  assert.ok(v.tracy.timeline.blocks[chunk.index].picked);
  s = await settle(ui.update(s, { type: 'tracy-block', index: chunk.index }));
  v = ui.view(s);
  assert.deepEqual([v.tracy.timeline.span, v.tracy.picked], ['70.3 ms', null]);
  // Keys: out, in, left, right, all of it; never past the capture's ends, never narrower than 20 µs.
  s = await settle(ui.update(s, '-'));
  assert.equal(ui.view(s).tracy.timeline.span, '141 ms');
  const before = ui.view(s).tracy.timeline.from;
  s = await settle(ui.update(s, 'right'));
  assert.notEqual(ui.view(s).tracy.timeline.from, before);
  s = await settle(ui.update(s, '0'));
  assert.equal(ui.view(s).tracy.timeline.whole, true);
  assert.equal(ui.update(s, '0'), s, 'already all of it');
  assert.equal(ui.update(s, '-'), s);
  assert.equal(ui.update(s, 'left'), s);
  for (let i = 0; i < 30; i++) s = await settle(ui.update(s, '+'));
  assert.equal(ui.view(s).tracy.timeline.span, '20 µs');
  assert.equal(ui.update(s, '+'), s);
  s = await settle(ui.update(s, '0'));
  // Keys pressed before the windows they ask for are read: each starts from where the one before it goes. Three
  // times in is an eighth of the capture, not a half asked for three times; and a move then moves that eighth.
  const whole = ui.view(s).tracy.timeline;
  let fast = ui.update(ui.update(ui.update(ui.update(s, '+'), '+'), '+'), 'right');
  const asked = fast.effects.filter((e) => e.kind === 'tracy-window');
  assert.equal(asked.length, 4);
  const spans = asked.map((e) => e.to - e.from);
  assert.ok(spans[1] < spans[0] && spans[2] < spans[1] && spans[3] === spans[2], JSON.stringify(spans));
  assert.ok(Math.abs(spans[0] / spans[2] - 4) < 0.01, JSON.stringify(spans));
  assert.equal(asked[3].from - asked[2].from, Math.round(spans[2] / 4));
  // The answers come in order: the screen ends on the last one, whatever was drawn on the way.
  fast = { ...fast, effects: [] };
  for (const effect of asked) fast = ui.update(fast, await got(effect));
  assert.equal(fast.busy, s.busy);
  assert.notEqual(ui.view(fast).tracy.timeline.span, whole.span);
  assert.equal(ui.update(ui.update(fast, '+'), '-').effects.filter((e) => e.kind === 'tracy-window').length, 2);
  s = await settle(ui.update(fast, '0'));
  assert.equal(ui.view(s).tracy.timeline.whole, true);
  // The other views are the reader's sections; the time line is not sent with them.
  for (const [key, tab, ids] of [['2', 'frames', ['frames']], ['3', 'zones', ['zones']], ['4', 'memory', ['memory']], ['5', 'locks', ['locks']], ['6', 'messages', ['messages', 'timeline']], ['7', 'summary', ['summary']]]) {
    v = ui.view(ui.update(s, key));
    assert.deepEqual([v.tracy.tab, v.tracy.timeline, v.tracy.report.sections.map((x) => x.id)], [tab, null, ids]);
  }
  assert.equal(ui.view(ui.update(s, { type: 'tracy-tab', tab: 'locks' })).tracy.tab, 'locks');
  assert.equal(ui.update(s, { type: 'tracy-tab', tab: 'nope' }), s);
  assert.equal(ui.view(ui.update(ui.update(s, '5'), 'tab')).tracy.tab, 'messages');
  // A ref of a view shows its line, as in a report.
  const zones = ui.update(ui.update(s, '3'), { type: 'report-ref', file: 0, line: 201 });
  assert.match(ui.view(zones).message, /^capture\.json:201 {3}\{"ph":"X"/);
  // What is not a block, a frame or a window of this capture changes nothing.
  for (const bad of [{ type: 'tracy-block', index: 99999 }, { type: 'tracy-block', index: -1 }, { type: 'tracy-block', index: 'x' }, { type: 'tracy-frame', column: 1e9 }, { type: 'tracy-frame', column: 1.5 }]) assert.equal(ui.update(s, bad), s, JSON.stringify(bad));
  const stale = ui.update({ ...s, busy: 1 }, { type: 'tracy-window', window: { blocks: [] }, paths: ['other'] });
  assert.deepEqual([ui.view(stale).tracy.timeline.holds, stale.busy], ['210 zones in 210 blocks', 0]);
  // A real capture takes the example's place; opened from a report's screen or the trees, it has its own screen.
  const real = await reports.load([sample('tracy-export.json')]);
  v = ui.view(ui.update(s, { type: 'report', loaded: real }));
  assert.deepEqual([v.screen, v.crumbs, v.tracy.example], ['tracy', ['running trees', 'Tracy: EcoleDemo'], null]);
  v = ui.view(ui.update(ui.initial({ now: 1, trees: [] }), { type: 'report', loaded: real }));
  assert.deepEqual([v.screen, v.crumbs.length], ['tracy', 2]);
  // The example a second time, or late, does not cover a capture; q goes back to the trees.
  assert.equal(ui.view(ui.update(ui.update(s, { type: 'report', loaded: real }), { type: 'report', loaded: await reports.exampleTracy(), example: true })).tracy.example, null);
  assert.equal(ui.view(ui.update(s, 'q')).screen, 'trees');
  assert.deepEqual(ui.update(s, 'o').effects, [{ kind: 'open-report', compareWith: null }]);
});

test("a real Tracy capture, as the converter exports it: the reader's figures are Tracy's own", async () => {
  // samples/tracy-real-export.json: frog-tracy-export (froglet feat/froglet-tracy, on Tracy 0.14.1) run on
  // samples/tracy-real.tracy with --max-events 2500. Its root "summary" holds Tracy's own statistics of the capture.
  const text = fs.readFileSync(sample('tracy-real-export.json'), 'utf8');
  const own = JSON.parse(text);
  const loaded = await reports.load([sample('tracy-real-export.json')]);
  const r = loaded.report;
  assert.ok(reports.isTracy(r));
  assert.equal(said(r, 'summary')[0], 'program. A Tracy capture, taken for: diagnosis.');
  // The frames: Tracy's count, median and longest (its figures are microseconds with decimals).
  const frames = own.summary.frames[0];
  assert.equal(frames.count, 40);
  assert.equal(said(r, 'frames')[0], `40 frames: median ${frames.median_us.toFixed(1)} µs, 95 % under ${frames.p95_us.toFixed(1)} µs, longest ${Math.round(frames.max_us)} µs at +0.215 s.`);
  // Frames belong to no thread in a capture: what ran in one is found on the thread that works, and not said to be
  // "on" it, nor "outside any zone".
  const slowest = table(r, 'frames', 'The slowest frames').rows[0];
  assert.match(slowest.cells[2], /^labels 49\.1 µs \(33 %\); spawn 47\.1 µs \(31 %\)/);
  assert.doesNotMatch(slowest.cells[2], /outside any zone| on /);
  assert.equal(slowest.cells[3], '', 'allocations one by one are not markers');
  // A zone kept whole by the converter (it keeps the longest) has Tracy's own figures: its longest call, and where
  // its code is, the path cut to its last two parts.
  const stats = Object.fromEntries(table(r, 'zones', 'Statistics by zone').rows.map((x) => [x.cells[0], x.cells]));
  for (const z of own.summary.zones.filter((x) => ['labels', 'spawn', 'main'].includes(x.name))) {
    const row = stats[`${z.cat}: ${z.name}`];
    assert.equal(row[1], String(z.count), z.name);
    assert.equal(row[5], `tracy/diagnose.flet:${own.traceEvents.find((e) => e.name === z.name).args.line}`);
    // (Three figures are written: within a hundredth of Tracy's.)
    const near = (written, us) => Math.abs(parseFloat(written) * (written.endsWith('ms') ? 1000 : 1) - us) <= us / 100;
    assert.ok(near(row[4], z.max_us), `${z.name}: worst ${row[4]} against ${z.max_us}`);
    assert.ok(near(row[2], z.total_us), `${z.name}: total ${row[2]} against ${z.total_us}`);
  }
  // Memory in bytes, said as sizes; what is still allocated at the end, by the Froglet function that allocated it.
  assert.equal(said(r, 'memory')[0], 'memory.default goes from 48 B to 6 KB (+6 KB), highest 12 KB at +0.216 s.');
  assert.deepEqual(table(r, 'memory', 'Live allocations').rows.map((x) => x.cells.slice(0, 2)), [['main', '5 KB'], ['labels', '96 B'], ['spawn', '48 B']]);
  assert.equal(own.summary.memory.not_freed_bytes, 5744);
  // The converter said what it left out; the reader says nothing false about it.
  assert.equal(own.otherData['zones.dropped'], '16553');
  refsHold(loaded, true);
  // Its time line: times counted from the capture's start, as the converter counts them, so that a part read again
  // lines up with the whole.
  assert.ok(loaded.window.first >= 215000 && loaded.window.last <= 217000 && loaded.window.rows[0].thread === 'Main thread');
});

const CONVERTER = process.env.SCALPEL_TRACY_EXPORT;
test('a real .tracy file through the real converter: opened, and read again by parts when it had to be thinned', { skip: !CONVERTER && 'SCALPEL_TRACY_EXPORT is not set' }, async () => {
  const capture = sample('tracy-real.tracy');
  assert.equal(reports.isTracyCapture(capture), true);
  const loaded = await reports.load([capture]);
  assert.deepEqual(notes(loaded.report), []);
  assert.equal(said(loaded.report, 'zones')[0], '18807 zones under 10 names, 1.40 ms of own time together.');
  // Own time by name equals Tracy's own (self_us of the converter's summary), to the nanosecond's rounding.
  const where = Object.fromEntries(table(loaded.report, 'zones', 'Where the time goes').rows.map((x) => [x.cells[0], x.cells[2]]));
  assert.deepEqual([where['froglet: fib'], where['froglet: labels'], where['froglet: main'], where['measure: think']], ['1.18 ms', '122 µs', '32.0 µs', '636 ns']);
  assert.equal(loaded.window.zones, 18807);
  assert.ok(loaded.window.blocks.length <= 6000);
  // The model's screen, zoomed twice with the real converter behind it.
  const got = (effect) => new Promise((resolve) => ui.perform(effect, resolve, {}));
  let s = ui.update(ui.initial({ now: 1, trees: [] }), { type: 'report', loaded });
  assert.equal(ui.view(s).screen, 'tracy');
  for (const key of ['+', '+', 'right']) {
    s = ui.update(s, key);
    s = ui.update({ ...s, effects: [] }, await got(s.effects.find((e) => e.kind === 'tracy-window')));
  }
  const tl = ui.view(s).tracy.timeline;
  assert.equal(tl.span, '350 µs');
  assert.ok(tl.blocks.length > 100);
  // Thinned: asked for 2000 events, the converter keeps the longest zones of 18807; a window then asks it again for
  // that part alone, where the zones it had left out are back, and the capture's ends stay the whole's.
  const saved = reports.TRACY.events;
  reports.TRACY.events = 2000;
  try {
    const thin = await reports.load([capture]);
    assert.ok(thin.window.zones < 3000, `${thin.window.zones} zones kept of 18807`);
    const part = await reports.window([capture], 215500, 215700);
    assert.equal(part.part, true);
    assert.ok(part.zones > 500, `${part.zones} zones in the part`);
    let t = ui.update(ui.initial({ now: 1, trees: [] }), { type: 'report', loaded: thin });
    t = ui.update({ ...t, effects: [] }, { type: 'tracy-window', window: part, paths: thin.paths });
    assert.deepEqual([ui.view(t).tracy.timeline.from, ui.view(t).tracy.timeline.whole], [`+${((215500 - thin.window.first) / 1e3).toFixed(3)} ms`, false]);
    assert.equal(t.screens.at(-1).window.last, thin.window.last);
  } finally {
    reports.TRACY.events = saved;
  }
});
