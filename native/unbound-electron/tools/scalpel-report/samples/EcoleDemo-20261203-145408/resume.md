# Black box: EcoleDemo — crash

- Reason: crash — signal 11 at 0x0
- End of the buffer: 2026-12-03 14:54:08.042; window 30.0 s
- Frames: 240, median 2.2 ms, p95 2.2 ms, max 2.3 ms (threshold 50 ms)
- Machine: 16 threads, 31 GB (8387 MB free)
- Backend: Vulkan 1.3; GPU: llvmpipe
- Commits: engine  ; game abc1234
- **Crash**: signal 11 at 0x0

## The 10 slowest frames (what took the time, in self time)
- 14:54:06.040, 2.3 ms: decode atlas.png [thread 130713] 3.0 ms (133 %) ; draw scene 1.2 ms (52 %) ; physics 0.6 ms (26 %) ; scripts 0.4 ms (17 %)
- 14:54:07.787, 2.2 ms: draw scene 1.2 ms (54 %) ; physics 0.6 ms (26 %) ; scripts 0.4 ms (17 %)
- 14:54:06.399, 2.2 ms: draw scene 1.2 ms (54 %) ; physics 0.6 ms (27 %) ; scripts 0.4 ms (18 %)
- 14:54:06.239, 2.2 ms: draw scene 1.2 ms (54 %) ; physics 0.6 ms (27 %) ; scripts 0.4 ms (18 %)
- 14:54:06.162, 2.2 ms: draw scene 1.2 ms (54 %) ; physics 0.6 ms (27 %) ; scripts 0.4 ms (18 %)
- 14:54:06.103, 2.2 ms: draw scene 1.2 ms (54 %) ; physics 0.6 ms (27 %) ; scripts 0.4 ms (18 %)
- 14:54:06.220, 2.2 ms: draw scene 1.2 ms (54 %) ; physics 0.6 ms (27 %) ; scripts 0.4 ms (18 %)
- 14:54:06.136, 2.2 ms: draw scene 1.2 ms (54 %) ; physics 0.6 ms (27 %) ; scripts 0.4 ms (18 %)
- 14:54:07.506, 2.2 ms: draw scene 1.2 ms (54 %) ; physics 0.6 ms (27 %) ; scripts 0.4 ms (18 %)
- 14:54:07.804, 2.2 ms: draw scene 1.2 ms (54 %) ; physics 0.6 ms (27 %) ; scripts 0.4 ms (18 %)

## Where the time goes (30 s, self time by phase, every thread)
- render: draw scene: 288.1 ms (1.0 %), x240
- update: physics: 144.2 ms (0.5 %), x240
- texture: decode atlas.png: 121.8 ms (0.4 %), x40
- update: scripts: 96.1 ms (0.3 %), x240

## Errors and warnings (3 errors, 7 warnings)
- E connection to 10.0.0.5:7777 lost (×2)
- E save file is corrupt: slot 2
- W texture atlas.png has no mipmaps (×7)

## Memory
- Private: 0.2 MB at the start, 0.4 MB at the highest (14:54:07.942), 0.4 MB at the end
- (no measure in the window)

## Markers in the window
- texture ×40 (121.8 ms); page ×1

## Next
- `trace.json`: 1260 events, Chrome trace format; open it in https://ui.perfetto.dev (Open trace file) and look for the time of a slow frame above.
- `logs.txt`: 12 log lines (every level) of the window.
