# What it costs

The health bar and bag of [`../examples/hud.fletx`](../examples/hud.fletx), written again the usual way of a few toolkits, and what
each one costs its program: `bash bindings/measures/run.sh`. The figures are in [`docs/embedding.md`](../../docs/embedding.md).

| File | What it is |
|---|---|
| `page.c`, `process.h` | opens a page of LilyFrame, changes one value 300 times; the clock, the process's memory |
| `hud.html` | the same interface in HTML, CSS and JavaScript, shown by LilyFrame |
| `Hud.swift` | in SwiftUI |
| `Avalonia/` | in Avalonia (XAML, C#) |
| `Hud.java` | in Swing |

Each is drawn in memory, at 300 by 260 and scale 2, by the processor: the toolkits whole at each change, LilyFrame both ways (what
changed, as it always does, and all of it). A real window gives the toolkits a graphics card's help, so their time for a change
says what this drawing costs, not what a window would.
