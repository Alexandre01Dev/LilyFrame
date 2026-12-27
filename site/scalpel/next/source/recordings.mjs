// recordings.mjs <out.flet>: two invented recordings of the invented application, in the formats Scalpel reads: a black
// box's folder, and a Tracy capture. Scalpel's own reader reads them in the page. Every figure is made up.
import fs from "node:fs";

// The same "chance" on every run.
let seed = 7;
const chance = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
const near = (value, by) => value * (1 + (chance() - 0.5) * 2 * by);
const us = (ms) => Math.round(ms * 1e6) / 1e3;

// ---- The black box: three seconds around the opening of the photos. ----

const MAIN = 4126, PICTURES = 4127;
const DAY = "2026-12-19";
const BASE = 41000;                                  // ms since the application started, at 10:41:07.000
const clock = (ms) => { const all = 7000 + ms - BASE; const s = Math.floor(all / 1000); return `10:41:${String(s).padStart(2, "0")}.${String(Math.round(all % 1000)).padStart(3, "0")}`; };

function blackBox() {
    const events = [], logs = [], frames = [];
    const say = (at, level, tag, text) => {
        logs.push(`${clock(at)} [${level}] [${MAIN}] [${tag}] ${text}`);
        events.push({ ph: "i", s: "t", pid: 1, tid: MAIN, ts: us(at), cat: "log", name: text, args: { level: { I: "info", W: "warn", E: "error", D: "debug" }[level], text } });
    };
    const zone = (tid, cat, name, at, ms, args) => events.push({ ph: "X", pid: 1, tid, ts: us(at), dur: us(ms), cat, name, ...(args ? { args } : {}) });
    let at = BASE + 40;
    say(BASE + 12, "I", "window", "photos opened, 7 pictures");
    events.push({ ph: "i", s: "t", pid: 1, tid: MAIN, ts: us(BASE + 13), cat: "page", name: "photos opened", args: { detail: "7 pictures" } });
    for (let n = 0; n < 150; n++) {
        const scripts = near(1.7, 0.2), layout = near(0.8, 0.2), draw = near(2.3, 0.15);
        const slow = n === 61;
        const cover = slow ? 171.8 : 0;
        const whole = scripts + layout + draw + cover + 0.4;
        zone(MAIN, "frame", "frame", at, whole);
        let inner = at + 0.1;
        zone(MAIN, "scripts", "run scripts", inner, scripts + cover);
        if (slow) zone(MAIN, "picture", "decode heron-cover.jpg", inner + scripts * 0.6, cover, { alloc_bytes: 48 * 1048576 });
        inner += scripts + cover + 0.1;
        zone(MAIN, "layout", "place the pictures", inner, layout);
        zone(MAIN, "draw", "draw the page", inner + layout + 0.05, draw);
        frames.push({ at, ms: whole, parts: { "run scripts": scripts, "place the pictures": layout, "draw the page": draw, "decode heron-cover.jpg": cover } });
        if (slow) say(at + scripts + 1, "W", "photos", "heron-cover.jpg is 6000 x 4000 and is drawn at 640 x 427");
        at += Math.max(16.667, whole + 1.2);
    }
    const end = at;
    let p = BASE + 60, pictures = 0;
    for (let n = 1; n < 7; n++) {
        const ms = near(11.4, 0.25);
        zone(PICTURES, "picture", "decode a picture", p, ms, { alloc_bytes: 3 * 1048576 });
        pictures += ms;
        p += ms + near(34, 0.5);
    }
    say(BASE + 705, "W", "cache", "7 pictures of a closed window are still held");
    say(BASE + 1710, "W", "cache", "7 pictures of a closed window are still held");
    say(BASE + 2050, "E", "tides", "the tide service did not answer in 1500 ms");
    say(BASE + 2061, "I", "tides", "using the tides saved this morning");
    for (let t = BASE + 20, mb = 182; t < end; t += 250) { mb += t < BASE + 1200 ? near(9, 0.3) : near(0.2, 1); events.push({ ph: "C", pid: 1, tid: MAIN, ts: us(t), name: "private_mb", args: { value: Math.round(mb * 10) / 10 } }); }
    events.sort((a, b) => a.ts - b.ts);
    logs.sort();

    const sorted = frames.map((f) => f.ms).sort((a, b) => a - b);
    const median = sorted[75], p95 = sorted[Math.floor(sorted.length * 0.95)], longest = sorted.at(-1);
    const one = (v) => v.toFixed(1);
    const slowest = [...frames].sort((a, b) => b.ms - a.ms).slice(0, 5).map((f) => `- ${clock(f.at)}, ${one(f.ms)} ms: ${Object.entries(f.parts).filter(([, v]) => v > 0).sort((a, b) => b[1] - a[1]).map(([k, v]) => `${k} ${one(v)} ms (${Math.round((v / f.ms) * 100)} %)`).join(" ; ")}`);
    const sum = (key) => frames.reduce((a, f) => a + f.parts[key], 0);
    const seconds = (end - BASE) / 1000;
    const where = [["draw", "draw the page", sum("draw the page"), 150], ["picture", "decode a picture", pictures, 6], ["scripts", "run scripts", sum("run scripts"), 150], ["picture", "decode heron-cover.jpg", 171.8, 1], ["layout", "place the pictures", sum("place the pictures"), 150]].sort((a, b) => b[2] - a[2]);
    const reason = `slow frame: frame of ${one(longest)} ms (threshold 50 ms)`;
    const summary = `# Black box: Reed Logbook — slow frame

- Reason: ${reason.replace(":", " —")}
- End of the buffer: ${DAY} ${clock(end)}; window 30.0 s
- Frames: ${frames.length}, median ${one(median)} ms, p95 ${one(p95)} ms, max ${one(longest)} ms (threshold 50 ms)
- Machine: 8 threads, 16 GB

## The 5 slowest frames (what took the time, in self time)
${slowest.join("\n")}

## Where the time goes (30 s, self time by phase, every thread)
${where.map(([cat, name, ms, n]) => `- ${cat}: ${name}: ${one(ms)} ms (${((ms / seconds) / 10).toFixed(1)} %), x${n}`).join("\n")}

## Errors and warnings (1 error, 3 warnings)
- E the tide service did not answer in 1500 ms
- W 7 pictures of a closed window are still held (×2)
- W heron-cover.jpg is 6000 x 4000 and is drawn at 640 x 427
`;
    const trace = { displayTimeUnit: "ms", otherData: { reason, app: "Reed Logbook" }, traceEvents: [
        { ph: "M", pid: 1, tid: 0, name: "process_name", args: { name: "Reed Logbook" } },
        { ph: "M", pid: 1, tid: MAIN, name: "thread_name", args: { name: "main" } },
        { ph: "M", pid: 1, tid: PICTURES, name: "thread_name", args: { name: "pictures" } }, ...events] };
    return { ".frog-trace-report": "frog-trace-report 1\n", "logs.txt": logs.join("\n") + "\n", "resume.md": summary, "trace.json": lines(trace) };
}

/** A trace with one event a line, as the black box writes it: the report's references are lines. */
function lines(trace) {
    const { traceEvents, ...rest } = trace;
    return JSON.stringify(rest).slice(0, -1) + ',"traceEvents":[\n' + traceEvents.map((e) => JSON.stringify(e)).join(",\n") + "\n]}\n";
}

// ---- The Tracy capture: the application's own picture library, which is native code. ----

function tracy() {
    const events = [];
    const zone = (tid, name, at, ms, file, line, cat = "zone") => events.push({ ph: "X", pid: 1, tid, ts: us(at), dur: us(ms), cat, name, args: { file, line } });
    let at = 0;
    for (let n = 0; n < 60; n++) {
        const slow = n === 34;
        const thumbnails = near(1.9, 0.15), draw = near(4.6, 0.08), cover = slow ? 88.4 : 0;
        const whole = thumbnails + draw + cover + 0.3;
        events.push({ ph: "X", pid: 1, tid: 1, ts: us(at), dur: us(Math.max(16.6, whole)), cat: "frame", name: "Frame" });
        zone(1, "PlaceThumbnails", at + 0.05, thumbnails, "pictures/grid.cpp", 42);
        zone(1, "Resize", at + 0.3, thumbnails * 0.45, "pictures/resize.cpp", 88);
        if (slow) { zone(1, "DecodeCover", at + thumbnails + 0.1, cover, "pictures/cover.cpp", 31); zone(1, "DecodeJpeg", at + thumbnails + 2.4, cover - 5, "pictures/jpeg.cpp", 120); }
        zone(1, "DrawGrid", at + thumbnails + cover + 0.15, draw, "pictures/grid.cpp", 77);
        zone(2, "DecodeJpeg", at + 0.6, near(9.2, 0.2), "pictures/jpeg.cpp", 120);
        if (n % 12 === 5) { zone(1, "picture cache", at + 1.1, 0.42, "pictures/cache.cpp", 57, "lock-hold"); zone(2, "picture cache", at + 1.2, 0.3, "pictures/cache.cpp", 112, "lock-wait"); }
        events.push({ ph: "C", pid: 1, tid: 0, ts: us(at), name: "private_mb", args: { value: Math.round((96 + n * 0.8) * 10) / 10 } });
        at += Math.max(16.6, whole);
    }
    events.push({ ph: "i", s: "t", pid: 1, tid: 1, ts: us(34 * 16.6 + 30), cat: "log", name: "heron-cover.jpg is decoded on the main thread", args: { level: "warn", text: "heron-cover.jpg is decoded on the main thread" } });
    events.sort((a, b) => a.ts - b.ts);
    const mb = 1048576;
    return { "capture.json": lines({
        displayTimeUnit: "ms",
        otherData: { source: "tracy", app: "Reed Logbook", captureName: "reed-logbook-2026-12-19.tracy", firstUs: 0, lastUs: Math.round(at * 1000), events: events.length },
        memory: [
            { zone: "KeepPicture", file: "pictures/cache.cpp", line: 64, bytes: 62 * mb, count: 96, grew: 46.5 * mb },
            { zone: "DecodeJpeg", file: "pictures/jpeg.cpp", line: 120, bytes: 48 * mb, count: 61, grew: 0 },
            { zone: "Resize", file: "pictures/resize.cpp", line: 88, bytes: 9 * mb, count: 1440, grew: 0 },
        ],
        traceEvents: [{ ph: "M", pid: 1, tid: 1, name: "thread_name", args: { name: "main" } }, { ph: "M", pid: 1, tid: 2, name: "thread_name", args: { name: "pictures" } }, ...events],
    }) };
}

// ---- Written as a Froglet module. ----

const text = (t) => '"' + t.replace(/\\/g, "\\\\").replace(/"/g, '\\"').replace(/\$/g, "\\$").replace(/\r/g, "\\r").replace(/\n/g, "\\n").replace(/\t/g, "\\t") + '"';
const list = (name, items) => `export fun ${name}(): List<String> {\n    return [${items.map(text).join(", ")}];\n}\n`;
const pair = (name, files) => { const names = Object.keys(files).sort(); return list(name + "Names", names) + list(name + "Texts", names.map((n) => files[n])); };
fs.writeFileSync(process.argv[2], "/// The invented recordings (recordings.mjs writes this file).\n" + pair("box", blackBox()) + pair("capture", tracy()));
