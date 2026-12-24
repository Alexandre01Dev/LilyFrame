# The marsh's page

One page of HTML and CSS, `harbour.html`. The old computer, the telephone and the laptop of the game show it, each in its own format, always in the same state.
It says who is still missing, shows where they are, and lets one call them. The page is the pond: a map of it, a sheet of paper for the words, and the water in front, exactly as high as the water of the game.

Opened alone in a tab, it shows an example state: one lamp is lit, the water rises, the friends answer. English without `?lang=fr`. In a frame it waits for the game and shows nothing by itself.

It is at home from 300 to 1100 pixels wide. Only the style sheet decides: 300 x 620 (telephone, one column, it scrolls), 760 x 570 and 760 x 443 (the old computer, larger letters; 600 x 350 on a small picture), 1000 x 640 (laptop).
In all of them, in both languages, every sentence finds its room, however high the water. A longer one may not: the sheet of the old computer has room for two lines of Lily and two of a friend.

## The interface. It is fixed.

The same as the HUD's: `frame.contentWindow.program` has `set(name, value)`, `get(name)`, `call(name, ...)`, `define(name, function)`, `style(property, value)`.

Values the game gives:

| name | what it is |
| --- | --- |
| `ground` | the rows of letters of the map |
| `lamps` | `[[x, z, lit], ...]`, five, in the order nour, basile, ines, theo, mint |
| `pads` | `[[x, z], ...]`, the same order: where each friend's lily pad is |
| `place` | `[x, z, turn]`, where the player is |
| `water` | how high the water is, 0 to 1 |
| `left` | the seconds that are left before all is under water |
| `said` | `{ nour: 'words' }`, what each friend answered when one called |
| `sought` | the number of the lamp one looks for, -1 for none |

Values that belong to the page. It asks for them with `share`, and the game gives them back to every screen:

| name | what it is |
| --- | --- |
| `open` | the friend whose lines are shown, `null` for the first one still missing |
| `turned` | how far the map is turned, in radians |

Functions the page asks of the game (`program.define`):

| name | when |
| --- | --- |
| `call(who)` | one calls a friend. The game answers with `said`, a message in the HUD, and what it likes in the world |
| `seek(lamp)` | one looks for a lamp. The game shows it on the HUD's map, and gives `sought` for five seconds |
| `share(name, value)` | something was done on this screen: the game sets it on all of them |

`site.js` is the game's side, ready made: it holds every screen that shows the page and answers these three functions.

```js
import { site } from './harbour/site.js'
const harbour = site(t.game)                        // needs t.game.names and t.game.calls
play = new Play(world, harbour.over(page), t.game)  // `page`: the HUD's program
harbour.play = play
harbour.show(frame)                                 // any frame with harbour.html?lang=.. in it
```

## Files

`harbour.html`, `harbour.css`, `harbour.js`: the page. `alone.js`: stands for LilyFrame in a browser, and the example state. `site.js`: the game's side.
A game that shows a picture of the page instead of the page may give the root the class `asleep`: the water waits, everything else goes on (screen.js does so).
The faces are the HUD's own, `../hud/art/`, and so are the lotus and the Fira font. Newsreader is for the title and for what people say.
Nothing in the map is a stroke, only filled shapes: on the glass of the old computer, which one sees at an angle, Chrome sometimes drew strokes too thick or too thin.
