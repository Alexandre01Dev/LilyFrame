# Black box: ScalpelSample — slow frame

- Reason: slow frame — frame of 82.1 ms (threshold 50 ms)
- End of the buffer: 2026-12-03 14:54:03.212; window 30.0 s
- Frames: 201, median 2.2 ms, p95 2.2 ms, max 82.1 ms (threshold 50 ms)
- Machine: 16 threads, 31 GB (8335 MB free)
- Backend: Vulkan 1.3; GPU: llvmpipe
- Commits: engine  ; game abc1234

## The 10 slowest frames (what took the time, in self time)
- 14:54:02.628, 82.1 ms: compile water.frag 70.0 ms (85 %) ; outside phases 9.9 ms
- 14:54:01.973, 3.8 ms: draw scene 2.8 ms (73 %) ; physics 0.6 ms (15 %) ; scripts 0.4 ms (10 %)
- 14:54:01.464, 2.2 ms: decode atlas.png [thread 129926] 3.0 ms (134 %) ; draw scene 1.2 ms (53 %) ; physics 0.6 ms (26 %) ; scripts 0.4 ms (17 %)
- 14:54:01.813, 2.2 ms: draw scene 1.2 ms (54 %) ; physics 0.6 ms (27 %) ; scripts 0.4 ms (18 %)
- 14:54:02.058, 2.2 ms: decode atlas.png [thread 129926] 3.0 ms (135 %) ; draw scene 1.2 ms (54 %) ; physics 0.6 ms (27 %) ; scripts 0.4 ms (18 %)
- 14:54:01.754, 2.2 ms: draw scene 1.2 ms (54 %) ; physics 0.6 ms (27 %) ; scripts 0.4 ms (18 %)
- 14:54:02.521, 2.2 ms: draw scene 1.2 ms (54 %) ; physics 0.6 ms (27 %) ; scripts 0.4 ms (18 %)
- 14:54:01.873, 2.2 ms: decode atlas.png [thread 129926] 3.0 ms (135 %) ; draw scene 1.2 ms (54 %) ; physics 0.6 ms (27 %) ; scripts 0.4 ms (18 %)
- 14:54:01.696, 2.2 ms: draw scene 1.2 ms (54 %) ; physics 0.6 ms (27 %) ; scripts 0.4 ms (18 %)
- 14:54:01.932, 2.2 ms: draw scene 1.2 ms (54 %) ; physics 0.6 ms (27 %) ; scripts 0.4 ms (18 %)

## Where the time goes (30 s, self time by phase, every thread)
- render: draw scene: 242.9 ms (0.8 %), x201
- texture: decode atlas.png: 128.7 ms (0.4 %), x40
- update: physics: 120.7 ms (0.4 %), x201
- update: scripts: 80.5 ms (0.3 %), x201
- shader: compile water.frag: 70.0 ms (0.2 %), x1, 6.0 MB allocated

## Errors and warnings (2 errors, 6 warnings)
- E connection to 10.0.0.5:7777 lost (×2)
- W texture atlas.png has no mipmaps (×6)

## Memory
- Private: 0.3 MB at the start, 0.3 MB at the highest (14:54:02.465), 0.3 MB at the end
- (no measure in the window)

## Markers in the window
- texture ×40 (128.7 ms); shader ×1 (70.0 ms); page ×1

## Next
- `trace.json`: 1061 events, Chrome trace format; open it in https://ui.perfetto.dev (Open trace file) and look for the time of a slow frame above.
- `logs.txt`: 10 log lines (every level) of the window.
