# Black box: ExampleGame — slow frame

- Reason: slow frame — frame of 81.4 ms (threshold 50 ms)
- End of the buffer: 2026-12-03 15:18:59.343; window 30.0 s
- Frames: 70, median 2.2 ms, p95 2.2 ms, max 81.4 ms (threshold 50 ms)
- Machine: 16 threads, 31 GB (4425 MB free)
- Backend: Vulkan 1.3; GPU: llvmpipe
- Commits: engine  ; game abc1234

## The 10 slowest frames (what took the time, in self time)
- 15:18:58.758, 81.4 ms: compile water.frag 70.0 ms (85 %) ; outside phases 9.2 ms
- 15:18:58.392, 2.3 ms: decode atlas.png [thread 418150] 3.0 ms (133 %) ; draw scene 1.2 ms (52 %) ; physics 0.6 ms (26 %) ; scripts 0.4 ms (17 %)
- 15:18:58.458, 2.2 ms: draw scene 1.2 ms (55 %) ; physics 0.6 ms (26 %) ; scripts 0.4 ms (17 %)
- 15:18:58.946, 2.2 ms: draw scene 1.2 ms (54 %) ; physics 0.6 ms (27 %) ; scripts 0.4 ms (18 %)
- 15:18:58.449, 2.2 ms: draw scene 1.2 ms (54 %) ; physics 0.6 ms (27 %) ; scripts 0.4 ms (18 %)
- 15:18:58.508, 2.2 ms: draw scene 1.2 ms (54 %) ; physics 0.6 ms (27 %) ; scripts 0.4 ms (18 %)
- 15:18:58.625, 2.2 ms: draw scene 1.2 ms (54 %) ; physics 0.6 ms (27 %) ; scripts 0.4 ms (18 %)
- 15:18:59.037, 2.2 ms: draw scene 1.2 ms (54 %) ; physics 0.6 ms (27 %) ; scripts 0.4 ms (18 %)
- 15:18:58.750, 2.2 ms: draw scene 1.2 ms (54 %) ; physics 0.6 ms (27 %) ; scripts 0.4 ms (18 %)
- 15:18:58.929, 2.2 ms: draw scene 1.2 ms (54 %) ; physics 0.6 ms (27 %) ; scripts 0.4 ms (18 %)

## Where the time goes (30 s, self time by phase, every thread)
- render: draw scene: 84.0 ms (0.3 %), x70
- shader: compile water.frag: 70.0 ms (0.2 %), x1, 6.0 MB allocated
- update: physics: 42.0 ms (0.1 %), x70
- texture: decode atlas.png: 30.1 ms (0.1 %), x10
- update: scripts: 28.0 ms (0.1 %), x70

## Errors and warnings (2 errors, 5 warnings)
- E connection to 10.0.0.5:7777 lost (×2)
- W texture atlas.png has no mipmaps (×5)

## Memory
- Private: 0.3 MB at the start, 0.3 MB at the highest (15:18:58.792), 0.3 MB at the end
- (no measure in the window)

## Markers in the window
- texture ×10 (30.1 ms); shader ×1 (70.0 ms); page ×1

## Next
- `trace.json`: 373 events, Chrome trace format; open it in https://ui.perfetto.dev (Open trace file) and look for the time of a slow frame above.
- `logs.txt`: 9 log lines (every level) of the window.
