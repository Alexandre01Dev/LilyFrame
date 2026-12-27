// machine.js: an invented computer, for the demonstration.
//
// Scalpel's window asks its host two things only (std.system's `available` and `ask`). On a Mac, the host reads the
// system. Here this file answers in its place, in the same words, with figures made up below: an application that does
// not exist, its processes, memory that breathes, and one leak. Nothing of the visitor's computer is read.

const MB = 1048576;
const started = Date.now();

/** The hour here, in ms. The window opens with a short past behind it: it first asks about times gone by ("ago", in seconds). */
const settings = { lang: "en", theme: "dark", ago: "0" };
const clock = () => Date.now() - settings.ago * 1000;

/** Seconds since the page opened: below zero for what came before. */
const seconds = () => (clock() - started) / 1000;

/** A slow, repeatable movement between -1 and 1: `seed` keeps two processes from breathing together. */
const breath = (t, seed) => 0.55 * Math.sin(t / 7.3 + seed) + 0.3 * Math.sin(t / 2.9 + seed * 2.7) + 0.15 * Math.sin(t / 1.3 + seed * 5.1);

/** What a garbage collected heap does: it fills for `period` seconds, then gives back. From 0 to 1. */
const filling = (t, seed, period) => ((t / period + seed) % 1 + 1) % 1;

// ---- The invented applications. ----

const STATS = "/tmp/reed-logbook-stats";
const NODE = "/apps/reed-logbook/runtime/node";
const LOGBOOK = "/apps/reed-logbook";
const TIDES = "/Applications/Reed Tides.app/Contents";

/** The logbook's windows. The photos are the one that opens and closes. */
export const logbook = {
    main: 4120,
    photos: 0,        // the photos window's pid, 0 while it is closed
    openedAt: 0,
    kept: 0,          // how many times the photos were closed: each one leaves its pictures behind (the leak)
    seen: 0,          // the same number when Scalpel last measured
    nextPid: 4178,
};

const listeners = new Set();
/** Calls `f` each time the logbook changes. */
export const onChange = (f) => { listeners.add(f); return () => listeners.delete(f); };
const changed = () => listeners.forEach((f) => f(logbook));

export function openPhotos() {
    if (logbook.photos) return;
    logbook.photos = logbook.nextPid;
    logbook.nextPid += 7;
    logbook.openedAt = seconds();
    changed();
}

export function closePhotos() {
    if (!logbook.photos) return;
    logbook.photos = 0;
    logbook.kept += 1;
    changed();
}

const command = (executable, ...options) => [executable, ...options].join(" ");
const row = (pid, ppid, executable, ...options) => ({ pid, ppid, executable, name: executable.split("/").pop(), command: command(executable, ...options) });

/** Every process running now. */
function table() {
    const rows = [
        row(4120, 1, NODE, "/apps/unbound/bin/unbound-electron.js", LOGBOOK),
        row(4126, 4120, "/apps/unbound/froglight", "--app-name", "Logbook", "--electron"),
        row(4131, 4120, "/apps/unbound/froglight", "--app-name", "Chart", "--electron"),
        row(4139, 4120, NODE, "/apps/unbound/lib/utility-child.cjs", LOGBOOK + "/tide-worker.js"),
        row(3866, 1, TIDES + "/MacOS/Reed Tides"),
        row(3870, 3866, TIDES + "/Frameworks/Reed Tides Helper (GPU).app/Contents/MacOS/Reed Tides Helper (GPU)", "--type=gpu-process", "--user-data-dir=/data/reed/tides"),
        row(3871, 3866, TIDES + "/Frameworks/Reed Tides Helper.app/Contents/MacOS/Reed Tides Helper", "--type=utility", "--utility-sub-type=network.mojom.NetworkService", "--user-data-dir=/data/reed/tides"),
        row(3879, 3866, TIDES + "/Frameworks/Reed Tides Helper (Renderer).app/Contents/MacOS/Reed Tides Helper (Renderer)", "--type=renderer", "--user-data-dir=/data/reed/tides", "--app-path=" + TIDES + "/Resources/app.asar"),
    ];
    if (logbook.photos) rows.push(row(logbook.photos, 4120, "/apps/unbound/froglight", "--app-name", "Photos", "--electron"));
    return rows;
}

// ---- What each process holds, in MB, by the categories macOS's footprint names. ----

const V8 = "App-Specific Tag 16";
const DOM = "App-Specific Tag 13";
const PARTITION = "App-Specific Tag 14";
const CHROMIUM = "App-Specific Tag 15";
const GPU_MAPPED = "IOAccelerator (graphics)";
const GPU_OWNED = "Owned physical footprint (unmapped) (graphics)";

/** What a closed photos window leaves in the main process: the list of its pictures, and the pictures. */
const LEFT_JS = 6.4;
const LEFT_BUFFERS = 15.5;

/** The V8 heap of each isolate, in MB: what it holds from the system, and what of it is alive. */
function isolates(pid) {
    const t = seconds();
    if (pid === 4120) {
        const kept = logbook.kept * LEFT_JS;
        const young = 1 + 7 * filling(t, 0.2, 11);
        return [{ thread: 0, what: "main", spaces: {
            old_space: [21.5 + kept, 18.2 + kept * 0.97],
            new_space: [8, young],
            code_space: [2.4, 2.1],
            large_object_space: [3.1, 3.0],
            trusted_space: [2.2, 1.9],
        } }];
    }
    if (pid === 4139) {
        const young = 0.5 + 3.4 * filling(t, 0.6, 5);
        return [{ thread: 0, what: "tide-worker.js", spaces: {
            old_space: [9.6, 7.9], new_space: [4, young], code_space: [1.1, 0.9], trusted_space: [1.0, 0.8],
        } }];
    }
    return [];
}

const heapOf = (pid) => isolates(pid).reduce((sum, i) => sum + Object.values(i.spaces).reduce((a, [held]) => a + held, 0), 0);

/** One process's memory now: a figure in MB for each category. */
function memoryOf(pid) {
    const t = seconds();
    const b = (seed, size) => size * breath(t, seed);
    if (pid === 4120) {
        return {
            [V8]: heapOf(pid) + 1.2, "Malloc Small": 14.6 + b(1, 0.5), "Malloc Large": 5.2 + logbook.kept * LEFT_BUFFERS, "Malloc Medium": 4.1 + b(2, 0.3), "Malloc Tiny": 2.8,
            __DATA: 5.4, __DATA_DIRTY: 1.1, Stack: 1.3, "page table": 1.6 + logbook.kept * 0.1, "mapped file": 0.4, Untagged: 0.5,
        };
    }
    if (pid === 4126) {
        return {
            [V8]: 26.5 + 5.5 * filling(t, 0.1, 9), "Malloc Small": 31.4 + b(3, 1.2), "Malloc Large": 9.6 + b(4, 0.6), "Malloc Tiny": 6.2, "Malloc Medium": 7.8 + b(5, 0.4),
            IOSurface: 23.6, [GPU_MAPPED]: 17.8 + b(6, 1.1), [GPU_OWNED]: 9.4, CoreAnimation: 0.6, __DATA: 5.1, __DATA_DIRTY: 1.0, Stack: 1.9, "page table": 2.1, "mapped file": 0.9, Untagged: 0.4,
        };
    }
    if (pid === 4131) {
        return {
            [V8]: 13.8 + 2.6 * filling(t, 0.5, 13), "Malloc Small": 18.9 + b(7, 0.7), "Malloc Large": 21.5, "Malloc Tiny": 3.6, "Malloc Medium": 5.4 + b(8, 0.3),
            IOSurface: 15.8, [GPU_MAPPED]: 28.7 + b(9, 1.6), [GPU_OWNED]: 6.2, CoreAnimation: 0.4, __DATA: 5.0, __DATA_DIRTY: 0.9, Stack: 1.7, "page table": 1.7, "mapped file": 3.2, Untagged: 0.3,
        };
    }
    if (pid === 4139) {
        return { [V8]: heapOf(pid) + 0.6, "Malloc Small": 6.3 + b(10, 0.3), "Malloc Tiny": 1.4, "Malloc Large": 1.2, __DATA: 5.0, __DATA_DIRTY: 0.8, Stack: 0.9, "page table": 0.9, Untagged: 0.3 };
    }
    if (pid === logbook.photos) {
        // The pictures arrive one after another in the first seconds.
        const loaded = Math.min(1, (t - logbook.openedAt) / 6);
        return {
            [V8]: 9.8 + 4.5 * loaded + 1.8 * filling(t, 0.3, 8), "Malloc Small": 13.2 + b(11, 0.6), "Malloc Large": 4 + 38 * loaded, "Malloc Tiny": 2.4, "Malloc Medium": 3.7,
            IOSurface: 15.8, [GPU_MAPPED]: 8 + 34 * loaded, [GPU_OWNED]: 4.6, CoreAnimation: 0.4, __DATA: 5.0, __DATA_DIRTY: 0.9, Stack: 1.6, "page table": 1.6, "mapped file": 0.8, Untagged: 0.3,
        };
    }
    if (pid === 3866) {
        return { [V8]: 11.2 + 2 * filling(t, 0.7, 12), [PARTITION]: 5.4 + b(12, 0.2), "Malloc Small": 12.3 + b(13, 0.4), "Malloc Tiny": 2.6, "Malloc Large": 2.2, __DATA: 6.8, __DATA_DIRTY: 1.4, Stack: 1.4, "page table": 1.3, IOSurface: 1.1, "mapped file": 0.6 };
    }
    if (pid === 3870) {
        return { [GPU_MAPPED]: 18.2 + b(14, 0.8), IOSurface: 14.4, [GPU_OWNED]: 7.9, "Malloc Small": 6.1, "Malloc Large": 3.4, [PARTITION]: 2.8, __DATA: 6.1, Stack: 0.8, "page table": 0.9, CoreAnimation: 0.5 };
    }
    if (pid === 3871) {
        return { [PARTITION]: 3.1 + b(15, 0.2), "Malloc Small": 4.2, "Malloc Tiny": 1.1, __DATA: 5.8, Stack: 0.5, "page table": 0.7, "mapped file": 0.3 };
    }
    if (pid === 3879) {
        return { [V8]: 19.4 + 4 * filling(t, 0.4, 10), [DOM]: 6.8 + b(16, 0.4), [PARTITION]: 17.6 + b(17, 0.7), [CHROMIUM]: 5.2, "Malloc Small": 7.7, __DATA: 6.0, Stack: 0.9, "page table": 1.4, "mapped file": 0.5 };
    }
    return {};
}

const bytes = (mb) => Math.max(0, Math.round((mb * MB) / 16384)) * 16384;
const GPU = [GPU_MAPPED, GPU_OWNED, "IOSurface"];

function categoriesOf(pid) {
    return Object.entries(memoryOf(pid)).map(([category, mb]) => ({ category, dirty: bytes(mb), clean: 0, regions: 1 + Math.round(mb * 3) }));
}
const footprintOf = (pid) => categoriesOf(pid).reduce((sum, c) => sum + c.dirty, 0);
const gpuOf = (pid) => categoriesOf(pid).reduce((sum, c) => sum + (GPU.includes(c.category) ? c.dirty : 0), 0);

// ---- What each process does: its share of a core, of the GPU, of the disk. Totals since it started. ----

/** pid: cores busy, share of the GPU, bytes read and written each second, threads. */
const WORK = {
    4120: [0.021, 0, 2300, 900, 14], 4126: [0.034, 0.012, 0, 0, 21], 4131: [0.058, 0.041, 5200, 0, 19], 4139: [0.112, 0, 18400, 2600, 9],
    3866: [0.014, 0, 700, 400, 31], 3870: [0.018, 0.022, 0, 0, 16], 3871: [0.004, 0, 300, 100, 12], 3879: [0.026, 0, 0, 0, 24],
};
const PHOTOS = [0.19, 0.06, 96000, 0, 23];

/** The integral of a movement around its mean, so that a total never goes down. */
function total(mean, t, seed) { return mean * (t + 2.4 * (Math.cos(seed) - Math.cos(t / 7.3 + seed))); }

function countersOf(pid) {
    const work = pid === logbook.photos ? PHOTOS : WORK[pid];
    if (!work) return { pid };
    // (The photos' totals start with their window; the others' started long before the visitor came.)
    const t = pid === logbook.photos ? seconds() - logbook.openedAt : seconds() + 1900;
    const [cpu, gpu, read, written, threads] = work;
    return {
        pid, threads,
        cpuNs: Math.round(total(cpu, t, pid) * 1e9), gpuNs: Math.round(total(gpu, t, pid + 1) * 1e9),
        diskRead: Math.round(total(read, t, pid + 2)), diskWritten: Math.round(total(written, t, pid + 3)),
    };
}

// ---- The files an application on Unbound writes about itself: its V8 heaps, its windows' frames. ----

function heapFile(pid, isolate) {
    const spaces = Object.entries(isolate.spaces).map(([name, [held, used]]) => ({ name, size: bytes(held), used: Math.round(used * MB), physical: bytes(held) }));
    const sum = (key) => spaces.reduce((a, s) => a + s[key], 0);
    const external = pid === 4120 ? (3.4 + logbook.kept * LEFT_BUFFERS) * MB : 0.9 * MB;
    return { pid, thread: isolate.thread, what: isolate.what, at: clock(), heap: { total: sum("size"), used: sum("used"), physical: sum("physical"), malloced: Math.round(0.4 * MB), external: Math.round(external), limit: 4096 * MB, contexts: 2 }, spaces };
}

/** The JavaScript heap of a window's page, space by space. */
function pageHeap(pid) {
    const held = memoryOf(pid)[V8];
    const spaces = Object.entries({ old_space: [0.6, 0.54], new_space: [0.2, 0.12], code_space: [0.07, 0.06], large_object_space: [0.09, 0.09], trusted_space: [0.04, 0.03] })
        .map(([name, [size, used]]) => ({ name, size: bytes(held * size), used: Math.round(held * used * MB), physical: bytes(held * size) }));
    const sum = (key) => spaces.reduce((a, s) => a + s[key], 0);
    return {
        at: clock(),
        worlds: [{ world: "page", heap: { total: sum("size"), used: sum("used"), physical: sum("physical"), malloced: Math.round(0.3 * MB), external: Math.round(0.6 * MB), limit: 4096 * MB, contexts: 1, detached: 0 },
            code: { code: Math.round(held * 0.04 * MB), bytecode: Math.round(held * 0.03 * MB), sources: Math.round(1.1 * MB) }, spaces }],
    };
}

function windowFile(pid) {
    const t = seconds();
    const photos = pid === logbook.photos;
    const width = photos ? 720 : pid === 4131 ? 960 : 1180;
    const height = photos ? 560 : pid === 4131 ? 700 : 760;
    const rate = pid === 4131 ? 60 : photos ? 38 : 12;
    const presented = Math.round(rate * 2);
    const work = pid === 4131 ? 6.1 + 0.8 * breath(t, 21) : 3.2 + 0.4 * breath(t, 22);
    const slow = photos ? 184.6 : work * 2.3;
    const frame = (n, ms, at) => ({ frame: n, at_s: at, work: ms, events: 1, input: 0.1, steps: 0.2, scripts: ms * 0.62, view: ms * 0.14, draw: ms * 0.17, present: ms * 0.06, drawn: true });
    const life = photos ? t - logbook.openedAt : t + 1900;
    const opening = photos && life < 3;   // (the last two seconds still hold the three slow pictures of its opening)
    const slowest = [frame(photos ? 9 : 1204, slow, photos ? 0.4 : 101.3), frame(photos ? 14 : 5210, slow * 0.45, photos ? 0.9 : 434.1), frame(photos ? 22 : 6033, slow * 0.3, photos ? 1.4 : 502.7)];
    const count = Math.round(life * rate);
    return {
        what: "froglight", pid, at: clock(), started: clock() - Math.round(life * 1000), window: { width, height, scale: 2 },
        frames: { presented: count, skipped: Math.round(count * 0.04) },
        interval: {
            seconds: 2, presented, skipped: 2, over_16_7: opening ? 3 : 0, over_33: opening ? 3 : 0,
            work_ms: { count: presented, p50: work, p90: work * 1.5, p99: opening ? slow * 0.45 : work * 2.1, max: opening ? slow : work * 2.3 },
            gap_ms: { count: presented, p50: 1000 / rate, p90: 1080 / rate, p99: opening ? 96 : 1300 / rate, max: opening ? 191 : 1500 / rate },
            stages_ms: { input: presented * 0.1, steps: presented * 0.2, scripts: presented * work * 0.55, view: presented * work * 0.16, draw: presented * work * 0.21, present: presented * work * 0.08 },
            slowest: opening ? slowest : [frame(count - 31, work * 2.3, life - 0.6), frame(count - 12, work * 1.9, life - 0.2)],
        },
        slowest,
        gpu: { layer_targets: 3, layer_target_bytes: Math.round(width * height * 4 * 4 * 1.2), images: photos ? 7 : pid === 4131 ? 41 : 9, image_bytes: Math.round((photos ? 31 : pid === 4131 ? 18 : 4) * MB), glyph_faces: 4, glyphs: photos ? 96 : 388 },
        process: { footprint: footprintOf(pid), resident: Math.round(footprintOf(pid) * 1.2) },
        js: pageHeap(pid),
    };
}

function statsIn(folder) {
    const files = {};
    if (folder !== STATS) return files;
    for (const pid of [4120, 4139]) for (const isolate of isolates(pid)) files[`${pid}-${isolate.thread}.json`] = heapFile(pid, isolate);
    for (const pid of [4126, 4131, logbook.photos]) if (pid) files[`${pid}-window.json`] = windowFile(pid);
    return files;
}

// ---- The host's words, as std.system asks them. ----

const pidsIn = (text) => text.split(",").filter(Boolean).map(Number);
const running = (pid) => table().some((p) => p.pid === pid);

const answers = {
    self: () => 1,
    processes: () => table().map((p) => {
        const c = countersOf(p.pid);
        return { ...p, started: started - 1900000, cpuNs: c.cpuNs, rss: Math.round(footprintOf(p.pid) * 1.25), threads: c.threads };
    }),
    environments: (text) => pidsIn(text).filter((pid) => running(pid) && pid >= 4000).map((pid) => ({ pid, name: "UNBOUND_ELECTRON_HEAP_STATS", value: STATS })),
    footprints: (text) => {
        logbook.seen = logbook.kept;
        return pidsIn(text).filter(running).map((pid) => ({ pid, name: table().find((p) => p.pid === pid).name, categories: categoriesOf(pid) }));
    },
    memory: (text) => {
        const [all, gpu = ""] = text.split(";");
        const measured = pidsIn(gpu);
        return pidsIn(all).filter(running).map((pid) => (measured.includes(pid) ? { pid, footprint: footprintOf(pid), gpu: gpuOf(pid) } : { pid, footprint: footprintOf(pid) }));
    },
    counters: (text) => pidsIn(text).filter(running).map(countersOf),
    bridge: () => [],
    machine: () => ({ cpu: "", cores: 8, memory: 16 * 1024 * MB, gpus: [] }),
    stats: statsIn,
    running: (text) => running(Number(text)),
    clock: () => ({ epochMs: clock(), offsetMinutes: -new Date().getTimezoneOffset() }),
};

let tickets = 0;
/** std.system's host: a word and its argument, the answer as text. */
export function ask(verb, argument) {
    if (verb === "settings.get") return settings[argument] ?? "";
    if (verb === "settings.put") { const [name, value] = argument.split("\n"); settings[name] = value; return ""; }
    if (verb === "later") {
        // The answer comes back as a message, after the page has gone on: what the real host's thread does.
        const [what, rest = ""] = argument.split("\n");
        const ticket = ++tickets;
        setTimeout(() => globalThis.froglet.message("std.system", `${ticket}\n1\n${ask(what, rest)}`), 40);
        return String(ticket);
    }
    const answer = answers[verb];
    if (!answer) throw new Error(`the invented machine does not know "${verb}"`);
    return JSON.stringify(answer(argument));
}

export const choose = (name, value) => { settings[name] = value; };
