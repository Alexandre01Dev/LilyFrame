'use strict';
// UNBOUND_ELECTRON_HEAP_STATS=<folder>: each isolate of unbound-electron (the main process's, and each utility process's,
// forked or a thread of the main process) writes what its V8 heap holds, space by space, to <folder>/<pid>-<thread>.json:
// at once, then every two seconds, for tools/scalpel.cjs to put beside each process's footprint. A footprint says how much
// of a process is JS heap; this says which of the heap's spaces (old objects, code, large objects, the young generation
// a scavenge empties…) and how much of it is live. Not set: nothing is started.

const fs = require('node:fs');
const path = require('node:path');
const v8 = require('node:v8');
const threads = require('node:worker_threads');

/** This isolate's heap now: its totals and each space's size, live part and pages in memory, in bytes. */
function snapshot(what) {
  const heap = v8.getHeapStatistics();
  return {
    pid: process.pid,
    thread: threads.threadId,
    what,
    at: Date.now(),
    heap: {
      total: heap.total_heap_size,
      used: heap.used_heap_size,
      physical: heap.total_physical_size,
      malloced: heap.malloced_memory,
      external: heap.external_memory ?? null,
      limit: heap.heap_size_limit,
      contexts: heap.number_of_native_contexts,
    },
    spaces: v8.getHeapSpaceStatistics().map((s) => ({ name: s.space_name, size: s.space_size, used: s.space_used_size, physical: s.physical_space_size })),
  };
}

/**
 * Writes this isolate's heap to `<env.UNBOUND_ELECTRON_HEAP_STATS>/<pid>-<thread>.json` now and every `every` ms (a timer
 * that keeps nothing alive), `what` naming it (main, the module a utility process runs). Returns the timer, or null when
 * the variable is not set.
 */
function start(what, env = process.env, every = 2000) {
  const folder = env.UNBOUND_ELECTRON_HEAP_STATS;
  if (!folder) return null;
  const file = path.join(folder, `${process.pid}-${threads.threadId}.json`);
  const write = () => {
    try {
      // (Whole or not at all: a reader never sees half a file.)
      fs.writeFileSync(`${file}.tmp`, JSON.stringify(snapshot(what)));
      fs.renameSync(`${file}.tmp`, file);
    } catch {}
  };
  write();
  const timer = setInterval(write, every);
  timer.unref();
  return timer;
}

module.exports = { start, snapshot };
