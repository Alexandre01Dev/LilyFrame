# Samples for Scalpel's report reader

What `test/scalpel-report.test.cjs` and `shots.cjs` read. Each says where it comes from.

| Sample | What it is | Where it comes from |
|---|---|---|
| `ScalpelSample-20261203-145403/` | a black box report: a slow frame | written by FrogEngine's own writer, `engine_trace.cpp` of `FrogEngine-CPP` at `feat/blackbox-phase2`, built alone on Linux and driven through `frog_trace_*` (240 frames, a 70 ms shader compile that allocates 24 MB, log lines of every level, a marker, a counter) |
| `EcoleDemo-20261203-145408/` | a black box report: a crash | the same program ended by a SIGSEGV; the writer's fault handler wrote it |
| `chrome-trace-node.json` | Chrome trace events, object form | recorded by Node 22 (`node --trace-event-categories v8,node,node.fs.sync,node.perf`) |
| `scalpel-measure.json` | Scalpel's own JSON | `node tools/scalpel.cjs measure --pid <pid> --hardware --json` on Linux |
| `chrome-trace-array.json` | Chrome trace events, array form, zones begun and ended (B/E), a counter with two values | made by hand in the format |
| `logs-pino.ndjson` | JSON logs, one object a line (pino's members and levels) | made by hand in the format |
| `logs-array.json` | JSON logs, a list of objects, ISO times, level words | made by hand in the format |
| `logs-text.log` | text logs with dates, a stack trace under an error | made by hand in the format |
| `tracy-export.json` | a Tracy capture exported as JSON | made by hand in the shape proposed to the session writing the export (trace events, `otherData.source` = `tracy`); no real export exists yet |
| `froglight-memory.txt` | `FROG_MEMORY_MAP=1` with `FROG_MEMORY_MAP_AT`, and `FROG_HEAP_PROFILE=1` | made by hand from the lines `native/froglight/src/memmap.rs` and `heapprof.rs` print (both are Windows only) |

The two black box reports hold what the machine that wrote them was: its thread count, its memory, a thread id.
