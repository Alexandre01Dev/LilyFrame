# Version 2: Froglet's mascot

The first version of this module (volume, fingers, coloured coats) was refused by the owner. Do not use it again, nor anything drawn from it.
The frogs are **Froglet's own mascot**, exactly. `frogs.js` does not redraw it: the outline of its head, the centre line and the width of its body
and of each limb, its eye, its mug and its parcel are the numbers of Froglet's identity (`~/dev/froglet-identite/mascotte/*.svg`, which come from
`marionnette.mjs`); the open mouth is that of `Site/home/pantin.js`. `compare.html` in this folder shows eight poses beside the original files.

One ES module, no dependency, nothing to load. `index.html` shows everything at once: http://localhost:8125/lilyframe/computer/frogs/

## What makes it

Flat. A body like the letter F, one smooth line; a long head that tapers to a rounded snout; one large yellow eye with a square dark pupil and a white
dot; limbs that are plain tubes with round ends. No fingers, toes, belly, shading, gradient, spots, cheeks, smile.

They are all the same drawing. One tells them apart by **one flat thing**: Lily wears a `flower`, Mint has the teal of the identity, the one who
delivers wears a `cap`, a `napkin` says that it is a meal. No other coat.

## The story

Frogs order a lily pad, and share it. A pad is round, with a notch, so it is cut like what it replaces. It is treated as a real order: one large pad,
with a flower, delivered by water. The notch is nobody's: the shares are equal without it (`shares(4)`). **The names, decided for the whole site: Lily, Mint, Moss, Dew, and "Vous" / "You"**, the same
in French and in English; no other name, and no human first name for a frog. Lily wears the flower, Mint is teal, Moss is the one who delivers (`coat: 'courier'`,
the cap), Dew has the napkin (`coat: 'guest'`). The last share is for the reader. No day, no hour, nobody's evening: a lily pad ordered and shared is enough. No jokes in the text: the order form is a real one. The poses tell the rest: `push` brings the pad on the water, `carry`
delivers, `cheer` receives, `sit` with `holds: 'mug'` enjoys it.

## Drawing

    import { frog, face, pad, flower, drop, shares, shadow, paint, svg, COATS, INK, NOTCH, POSE_NAMES, blend } from '../frogs/frogs.js'

    paint(ctx, frog({ pose: 'sit', holds: 'mug', lid: 1 }))                      // on a canvas: translate and scale it before
    box.innerHTML = svg(pad({ dew: 9, flower: 1 }), [-120, -80, 240, 160])       // in a page: shapes, then the viewBox
    svg(face({ wears: ['flower'] }), [-14, -42, 90, 52])                         // the head alone, for something small

Every function gives a list of shapes, and moves nothing by itself: to animate, call it again with other numbers. The same numbers always give the
same picture.

| | Origin | Size | Main numbers |
| - | - | - | - |
| `frog(…)` | the ground under it | about 100 high, looks to the right (mirror it with `scale(-1, 1)`) | `pose`: `stand`, `walk`, `sit`, `jump`, `carry`, `wave`, `cheer`, `push`, or `[from, to, k]` between two of them; on top of the pose, in degrees: `head`, `lean`, `arm`, `armFar`, `leg`, `legFar`; `look: [x, y]`, `lid` (more than .5 is closed), `joy`, `mouth` 0 to 1, `squash`, `wears`: `cap`, `napkin`, `flower`; `holds`: `mug`, `parcel`; `steam`; `stool: false`; `water`: hides what is under that height; `coat`: `lily`, `mint`, `night` (the lighter green of the identity, for a dark ground) |
| `face(…)` | the neck | about 70 wide | the same, for the head |
| `pad(…)` | its middle, on the water | `r` | `tilt` (1 from above, .46 lying on the pond), `many` shares, `cut` 0 to 1 (the lines being cut), `away` (a distance, or one for each share), `only` (one share alone), `veins` 0 to 1, `dew` (drops), `flower` 0 to 1, `notch: { at, wide }`, `colours: { top, under, vein, deep }` |
| `flower(…)` | its foot | `r` | `tilt`, `open` 0 to 1, `petals: [light, middle, dark]` |

The pad is the teal one the mascot sits on (`#138A7A`, veins `#35C2AE`), the flower three flat pinks. `paint` and `svg` also take shapes of your own:
`{ d, fill, stroke, w, alpha }`, or `{ m: [a, b, c, d, e, f], clip, kids: [...] }`.

Please do not change what a number already means: the film (`computer/motion/film/`), the order page (`computer/page/script/`) and the cake
(`computer/turn/`) use them. New numbers are welcome.
