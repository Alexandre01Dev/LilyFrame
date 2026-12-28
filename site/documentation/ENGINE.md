# The engine of LilyFrame's documentation

A copy of the engine of froglet.run (`~/build/froglet-site/Site/`, 24 December 2026, with the correction of `markdown.mjs` of 10:58),
without its pages, its examples, its home page and its data on Froglet. Those who write pages need `HOW-TO-WRITE.md`, not this file.

```sh
zsh build.sh                                  # the whole site, in both languages
zsh build.sh learn/01-window                  # one page, in English
zsh build.sh --lang en,fr learn/01-window     # in both
OUT=<folder> zsh build.sh                     # elsewhere
node tools/build.mjs --check --frog <frog>    # nothing written: only what is wrong
```

It writes `../maquettes/site/`, served at <http://localhost:8125/lilyframe/site/en/learn/index.html>. A page that has a fault is not
written; the others are.

## Which frog

`~/build/site-frog-3/frog`, the newest. It compiles everything here, with nothing changed in the tools for it. What it refused was in
the shell and the pages, written for this site:

| Message | What to write |
|---|---|
| FLET1236 | `x ?? …` when `x` is already known not to be null: `x` |
| FLET1215 | a bare `[]` is a `List<Any>`: `List<Entry>()` |
| FLET1922 | `{if (…) <a/>}` in the markup shows one node, not a list: call a function that returns a node |
| FLET1912, FLET1920 | `<iframe>`, and its attributes, in the markup. `shell/blocks.mjs` puts the frame of a window in the HTML |
| FLET1216 | `style=` takes a map, `style={{"left": a}}`, not a string |
| FLET1102 | after `={`, the value begins on the same line |
| FLET1101 | `on` is a word of the language: no field of a record has this name |

The older one (`~/build/site-frog/frog`, `FROG=<it> zsh build.sh`) was not needed.

It refused nothing of the lessons' programs either. One thing it does without a word, and the older one does the same: `frog build
--target web main.fletx -o out` checks the names of a plain `include "notes.css" as css;`, then writes a `main.html` that does not load
`notes.css`, and does not copy the sheet. The window has no style. So the folder of a lesson has a page of its own, `index.html`, which links
the sheet and names the screen (`<script type="application/froglet" src="main.fletx"></script>`), and the command is `frog build --target web
notes -o out`, then `froglight --site out`. A sheet in MOSS is loaded by the `main.html` that frog writes; a page of one's own links it by its
name in `out`, `tasks.css` for `tasks.moss`.

## The compiler in the page

A reader changes `main.fletx`, and the window beside it follows. The build gives the page Froglet's own compiler for that (`--page`, the
folder `~/build/froglet-site/.work/page-compiler/dist`, made by `design/page-compiler/build.sh` of Froglet's repository). Four of its files are
taken (`settings.json`, `compiler`): `froglet-page.js`, `froglet-compiler.js`, `compiler.js`, `froglet-run.js`.

Nothing of it is loaded with a page. It comes when a reader puts the cursor in a file that a compiler reads, 3.7 MB, 0.8 MB compressed,
works in a thread of its own, and compiles the program once as it is, so that the first change is as fast as the next ones. A change of a
style sheet needs none of it. `shell/parts/froglet.js` then makes what `frog build --target web` writes: the same module, the same templates,
the page around them. What the compiler refuses is said under the files, with frog's own words, and the window keeps the last page that was
right.

It must say the same thing as the frog that builds the pages. When the site takes a newer frog, make `dist/` again from the same commit.

`PAGE= zsh build.sh` builds a site without it: the code in Froglet is then read, its style sheets can still be changed.

## Ribbit, the editor of the pages

The code of an example is text in the page: it is read without JavaScript. When a reader puts the hand on it, `shell/parts/edit.js` asks
`shell/parts/ribbit.js`, **the only file that knows Ribbit**, for one of two things: `Small`, the editor alone, in the place of the code; `large`,
the whole of Ribbit over the page, with the files in its explorer, what they draw at the right and frog's command line in its terminal.

Both come from `ribbit/made/`, which `zsh ribbit/build.sh` makes from the kit `~/build/ribbit-kit` (its file `READY` says its version, kept in
`ribbit/made/READY`). Nothing of it is loaded before it is needed; frog's command line (5 MB) comes with the first command. `build.sh` takes the
compiler of the pages from the kit too. For a new kit: `zsh ribbit/build.sh`, `zsh build.sh --lang en,fr`, then a page of each kind.

An example that is built for the machine (`frog build --lib`) has a window too: `tools/examples.mjs` builds it for the web, without its
`project.pad`; what a browser has not is in a file beside, such as `files.web.flet`.

## What is here

| | |
|---|---|
| `tools/` | the engine of Froglet's site, with the changes below |
| `tools/settings.json` | what makes it the site of LilyFrame |
| `shell/docs.moss` | the colours of the day and of the night, the faces. Nothing else |
| `shell/web/site.css` | the form of all the pages |
| `shell/web/site.js`, `bloc.js`, `search.js` | the bar, the light, the menus; copy, tabs, unfold, the two sides of an application; the search |
| `shell/web/live.js` | Froglet's, as it is: the tools ask for it. No page of LilyFrame has a program without a window |
| `shell/site.fletx` | the components of the pages |
| `shell/frame.fletx` | the bar, the list of the pages, the contents, the foot |
| `shell/bloc.fletx`, `shell/blocks.mjs` | a block of code, drawn; then what the frog's markup cannot hold: the colours of HTML, CSS and JavaScript, the frame of a window |
| `shell/parts/` | what a page asks for when it needs it: `window.js` makes the page of an application one text that a browser can draw, `stand-in.js` is `window.lilyframe` there, `edit.js` lets the reader change the code, `froglet.js` compiles it, `take.js` makes the .zip, `paint.js` colours |
| `coverage/` | the tables: pages, parts of the menu, course, glossary, words of the search, addresses that moved |
| `locales/` | the texts of the interface, the titles and the questions, in each language |
| `content/`, `examples/` | the pages and what they show |
| `ai/` | the pieces of the part "AI", once it has been brought here |
| `froglight`, `frog` | the real ones, for one command: FrogLight out of sight and one at a time, frog with what it needs around it |
| `run-example` | types the commands of an example with these two, on both sides and in both languages, keeps the pictures and says by how many dots the sides differ |

What a page loads: its HTML, one sheet, one script, and the letters (weights at the end of this file). The running window is in the HTML as a
frame that the browser draws when it comes near (`loading="lazy"`); the one of the side that is not open waits in a `<template>`.
`parts/edit.js` comes when a window is seen, `parts/take.js` at the click on the folder, the search and its index the first time one asks for
them, the compiler when a hand is on a program.

**The two sides.** An example may hold the same application twice, `froglet/notes/` and `html/notes/`. The page then has two blocks, one after
the other, and `:root[data-written="html"]` says which is seen (`web/site.css`). The choice is kept in the reader's browser
(`lilyframe-written`) and is there before the first picture (`shell/page.html`). `<InFroglet>` and `<InHtml>` follow it.

A new part of the documentation is one line in `coverage/entries.tsv`, its pages in `coverage/pages.tsv`, its names in
`locales/fr.json`. For **Embed**, `Embed	embed	Embed	embed/	Test and ship	A page in your own program…`: the bar, the menus, the search and the
foot follow. The last two columns are the word of the bar that opens the part (none: the part is itself a word of the bar) and what the menu
says of it; its drawing is `shell/drawings/<part>.svg`, named in `shell/web/site.css` (`.picture-<part>`). A page that is not written yet shows its name without a link; a door of the bar leads to the first page of its part that is written, and is a word
without a link until then.

## Each line that was changed in the tools

Froglet's values are the defaults: with Froglet's `settings.json`, these files still build Froglet's site, so that the two can have
one engine later. Not tried on Froglet's site: its folder was not touched.

Not copied, because LilyFrame has no use for them: `diagnostics.mjs` (the page of the messages of frog), `tadpole-check.mjs`.
Not in the list: the same file as Froglet's.

**`settings.mjs`** reads six more keys: `name` ("Froglet"), `version` (that of the frog), `theme` ("auto", "dark" or "light"), `course`
(`{ "part": "book", "page": "book/index" }`), `links` (`{}`), `compiler` (all the files of `--page`).

**`pages.mjs`** the part that is a course, its first page and the name of the site come from the settings instead of being written there;
the column `question` of `pages.tsv` is a text that is translated (`question/<page>`); a link to a page also gives its level and its
question.

**`machines.mjs`, `search.mjs`** one line each: the name of the site instead of "Froglet".

**`code-language.mjs`** `froglight`, `scalpel`, `mkdir` and `node` are commands too; `fenced(text)`: a piece of code may start with a line
that says what it is, `~~~html notes/index.html from=12 mark=13,15-17`.

**`examples.mjs`** an example may be an application in a folder of its own (`"folder"`), which a page shows with its window (`"window"`) and
the commands that open it (`"run"`, `commandsOf`); it says after which example it comes (`"after"`), and the lines that are new are marked
(`newLines`); it says the order of its files (`"order"`); its pictures and fonts go with it. It may be there twice, in Froglet and in HTML
(`SIDES`, `sidesOf`, `readSide`): the lines are compared with the same side of the lesson before, or of the one before that when it has none
(`filesBefore`). Its window shows what frog makes of it, which the build gives (`compile`), or what another compiler made of it, in a second
folder (`"from"`). Its files may have their words in another language, in a second folder (`notes.fr/`), with the same number of lines
(`spokenIn`). An id may end with `@` and a language, then with `#`: `#folder`, `#window`, some lines of a file, or a command and the file that
keeps its answer (`pieceOf`). An `example.json` that cannot be read stops its page, with its name, and not the build.

**`finish.mjs`** a link `site:<name>` leads to one of the `links` of the settings; `picture:<file>` and `own:<file>` are a picture of the
site and a file of the page's own folder, and a picture has its size written on it; `data-after="<selector>"` puts something of the frame
inside the text; an address that is only `#` is refused; the children of a `data-only` box take its place, each with `data-written`.

**`shared.mjs`** `shell/parts/` is given as a folder; without a folder `home/`, no home page; with `parts/paint.js`, no painter made by frog;
of the folder of `--page`, only the files that the settings name; a folder that the cleaning has emptied goes too.

**`markdown.mjs`** the text of a page for machines names the files of an application, says each of them once, with the commands that open it,
and leaves its window out; it names the two sides; a picture has its words (`alt`) and its address.

**`build.mjs`**
- the version and the name in the titles and the messages come from the settings;
- `shell/blocks.mjs`, when there is one, is asked before a block is drawn (`ready`) and after (`dress`), and may refuse the block;
- `picture(name)`: the pictures of a page are shared, with their size;
- `inWords(drawn, language)`: a page that is not in English shows its examples in its own language, when they have it;
- `llms.txt` is made when the site has one; `coderun-examples.json` when it has programs;
- `--check` does not run an example that is an application, and `--page` does not ask what it prints;
- `windowOf`: the window of an application in Froglet is made here, with the command that the page gives, in a folder outside the site (frog
  would read the site's own `project.pad` above it), and kept in `.cache/windows/`; when frog refuses the program, the page is refused with
  frog's words;
- an application that is there twice is drawn as two blocks, one after the other.

**`transfer.mjs`** is new, and only for LilyFrame: the part "AI", below.

## The part "AI"

Another team is finishing it in `../maquettes/docs/`. Its place is ready here: its six pages are in `coverage/pages.tsv`, its
components are those of all the pages (`Run`, `Ask`, `Said`, `Care`, `Change`, `Shot`…), and `tools/transfer.mjs` makes pages of the
site of its pages. On 24 December 2026 at 12:43 its twelve pages, in both languages, went through the tool and were built with the rest of the
site, in a copy of this folder; `ai/index` was looked at there. Its texts tell the new story; its driver still tells the old one
(`driver/strings.js`, `driver/pages/*/boats.html`, `berth.html`).

### The transfer, step by step

1. **Wait** until its team says that it is finished. Then look for the old story, and for what the pages must not say:

   ```sh
   cd ~/build/lilyframe-site/.work/maquettes/docs
   grep -rniE "boat|sail|tide|harbour|soup|club|bateau|voile|marée|soupe|oiseau|\bbird" ai driver --include='*.html' --include='*.js'
   ```

   Each line that is found goes back to the team. The next steps start when there is none. Then the same with
   `chromium|chrome|electron|tauri|webview|open source|sandbox`: no other engine is named, and the rights are no sandbox.

2. **Bring it.** In `~/build/lilyframe-site/.work/site`:

   ```sh
   node tools/transfer.mjs ~/build/lilyframe-site/.work/maquettes/docs
   ```

   It writes `content/en/ai/` and `content/fr/ai/`, `ai/` (the pieces, the driver, their sheet and their script) and
   `examples/ai/pictures/`. It answers `12 pages, … files of the pieces`. If it meets a thing that it does not know, it says which one,
   in which page, and writes nothing: correct `tools/transfer.mjs`, or the page with its team.

3. **Titles.** A title that is not the one of the site stops it too. Put the new one in `coverage/pages.tsv`, then:

   ```sh
   node tools/locales.mjs --fill
   ```

   write the French one in `locales/fr.json` (`page/ai/…`), then `node tools/locales.mjs --done fr page/ai/<page>`, and go back to
   step 2. The same for a page that is new. When `ai/studio` can be used by a reader, its level in `pages.tsv` goes from `soon` to `all`.

4. **Build it, and look at it.**

   ```sh
   zsh build.sh --lang en,fr ai/index ai/set-up ai/try ai/see ai/allow ai/studio
   ```

   Each page, in both languages, wide and at 390 pixels, at night and by day; each piece used with the mouse, then with the keyboard. The
   pieces were drawn for the night alone: the tool gives their colours the names of the tokens, and a colour that it does not know stays
   as it is. By day the driver keeps a panel of the night around it.

5. **The links of `ai/index`.** It ends with one link to the author's letter on AI (`site:froglet-ai`), "Where we stand on AI", « Notre rapport
   à l’IA », and nothing more about it. The tool puts it there when the page has none.

6. **Build the whole site** (`zsh build.sh`): the pages of the course that link to `ai/…` get their links, and the search its pages.

7. **What leads to it from elsewhere** changes with its owners: the plan (`maquettes/all/docs.html`) finds the new pages by itself,
   `maquettes/overview/overview.js` and the bar of `maquettes/home/` still name `maquettes/docs/ai/`.

8. **From then on**, the pages of the part are changed here, in `content/<language>/ai/`, and `transfer.mjs` is not run again: it would
   write over them. It can be deleted.

To see it beforehand, without touching the site, make it in a copy of this folder. In the site itself, the menus of the live pages would
lead to pages that are not there.

```sh
rsync -a --exclude .cache ~/build/lilyframe-site/.work/site <an empty folder>/
cd <that folder>/site
node tools/transfer.mjs ~/build/lilyframe-site/.work/maquettes/docs
OUT=~/build/lilyframe-site/.work/maquettes/site-trial zsh build.sh
```

It is served at <http://localhost:8125/lilyframe/site-trial/en/ai/index.html>. Then delete the copy and `maquettes/site-trial/`.

## Going online

- `tools/settings.json`, `links`: `home`, `studio`, `unbound` lead to the drafts beside this folder, `froglet` and `froglet-ai` to Froglet's site
  as it is served here. Put their addresses there. `enterprise` is the page of the site beside.
- `address` is where the site will be: the addresses that each page gives to search engines, the site map and the feeds are made from it.
- The folder that the build writes is the whole site: files alone, which GitHub Pages or Cloudflare Pages serve as they are.

## Weights

`learn/01-window` on 24 December 2026, in KB, as files and as they travel (gzip -9):

| | | |
|---|---|---|
| the page, with its two windows and the two folders | 125 | 25 |
| the sheet; the script | 38; 17 | 9; 5 |
| when the window is seen: `edit.js`, `paint.js`, `window.js`, `stand-in.js` | 36 | 14 |
| the letters: Fira Sans 400 and 500, JetBrains Mono | 276 | 276 |
| when a hand is on a program in Froglet: `froglet.js`, and four files of the compiler | 3,791 | 862 |

The Fira files hold every script and weigh 130 KB each. Cut to the letters of the site’s languages they would weigh much less; it takes a
tool that is not on this Mac, and another name for the face (its licence reserves "Fira").

## What to know before changing something

- The colours of the night exist for the names that `site.css` reads as `var(--lf-<token>)`. A token that only another sheet reads has
  its colour of the day at night too: read it in `site.css`.
- The frog puts the ground of LilyFrame's components in the sheet (`@layer lf-page`, where a `<div>` is a row). `site.css` undoes it in
  its first rule. Leave it there.
- `sheets.mjs` refuses a rule inside a rule.
- What `shell/bloc.fletx`, `blocks.mjs` or `parts/` draw is kept in `.cache/`, by what they are made of: a change there makes all the blocks
  again. Deleting `.cache/` is always safe.
- The French signs are put by the build (`tools/french.mjs`), in the text and not in code.
