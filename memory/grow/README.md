# A page that goes on changing must not grow

Fifteen pages, each of which changes one kind of picture at every frame: a drawing, a gradient, a shadow, a mask, a picture's source,
the elements themselves. A page like these held more and more without anybody noticing, since nothing on the screen says so: one large drawing in
motion took 260 MB a second in FrogLight, and a gradient a gigabyte in an application that embeds LilyFrame (1 January 2027).

```bash
python3 memory/grow/grow.py --froglight <program> [--engine <library>] [--bridge <library>]
python3 memory/grow/grow.py --embed <folder of the lilyframe_embed library>
```

The first shows them in a window of FrogLight that nobody sees. The second builds [embed.c](embed.c), a small application that asks an
embedded page for each of its pictures, as the kits of [`bindings/`](../../bindings/README.md) do; it needs a C compiler. Python needs nothing but itself.
Each page runs for 13 seconds, three minutes and a half in all; `--pages` and `--seconds` choose, `--json` keeps every figure read.

Each page has two bounds in [bounds.json](bounds.json), for FrogLight and for an application: the most it may hold, in MB, and what it may gain
between the middle of its run and the end. The program ends with 1 when a page passes one, 2 when a page could not be run. The memory is what the system counts
as the process's own, compressed and swapped pages too: the footprint on macOS, the private bytes on Windows, the private dirty and
swapped pages on Linux.

The bounds are about one and a half times what each page held on a Mac with Apple silicon, its window at two pixels to a point, on 1 January 2027.
Two pages come to rest high in an application, near 380 MB after forty seconds: a picture whose source changes leaves the ones before it among
those the page keeps, up to 256 MB of them, for it may show them again.

A new way of keeping pictures is a new page here: it changes what is kept at every frame, and never shows it again.
