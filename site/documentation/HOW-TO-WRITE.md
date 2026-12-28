# How to write a page of LilyFrame's documentation

> **Froglet comes first, from lesson 1** (24 December). The screen of the course is `notes.fletx`, its
> style a plain `notes.css`; the same window in HTML and JavaScript is the second tab. `learn/index` and `learn/01-window` are written in
> this form, in both languages: copy their shape. Nobody has to redo them.

**What this documentation is** (27 December 2026, asked by the owner): complete, easy to follow, interesting and progressive. **It is not a book**, and
takes nothing of the shape of another language's book: no chapter, no foreword, no appendix, no guessing game. Three kinds of pages:

- **The lessons** (`learn/`). One makes something, and sees it in a window, from the first minute. Each lesson adds one thing to what the reader has already
  made, takes five to ten minutes, and builds on the lessons before it and on nothing else: a word or a tag that no earlier lesson has shown is
  explained there, or is a `<Term>`. It opens on the finished window, which runs in the page; the reader changes it, breaks it, repairs it, then
  learns why it works. It ends with `<Recap>` (three to five things they can do now) and one or two `<Try>` with an `<Answer>`. Lessons 2, 17 and
  30 are whole applications, that the reader keeps and uses.
- **The guides** (`guides/`, `platforms/`, `embed/`). One task, one page: somebody arrives from the search with a question, and leaves with it done.
- **The reference** (`reference/`, `embed/functions`, `froglight/messages`, `packages/`, `inside/`). Everything that LilyFrame has, by name. One page a
  family: two sentences on what the family is for, one example that runs, then a `<table>` or an `<h3>` a name: what it does, its values, its
  first value, what surprises. Complete before being long.

**Nothing is forgotten.** `coverage/features.tsv` holds the names that `coverage/inventory.mjs` reads in the engine's sources. Each one stands in
`<code>` on a page of its family, in both languages. `node coverage/check.mjs --family css-property` lists those that are missing.

**What may be said.** Each fact comes from the sources as they are today (the clone in `~/RiderProjects/LilyFrame`, read only: `native/`, `docs/`,
`packages/`, `bindings/`, the tests) or from a run. `docs/*.md` is sometimes older than the code: the code wins. No figure without its
source, its date and its system. We never write where LilyFrame loses, nor belittle it: we say what it does, and how to do the task. A value
that the engine does not read is left out of the tables, or has the way to do the same thing beside it. Electron, Tauri, WebView2 and
CEF may be named, with respect. Never "lighter than Electron" about Unbound, never "100 % faithful". The engine is "its own engine": no "Rust engine".
iPhone, iPad, Android and Linux are systems like the others: no "coming soon" beside them, no state of progress. LilyFrame says "LilyFrame", never
"we have".

**How it reads.** Plain words, short sentences, one idea each. No small capitals above a title, no middle dot, no arrow in a link or a button, no
exclamation mark, no em dash, no slogan, no "not only… but", no "simply", "just", "powerful", "seamless". No word alone in colour. Read each page aloud, in both
languages, and take out what a person would not say. French is written, not translated: « vous », and words that a beginner knows.

The model: `content/en/learn/index.fletx` and `content/en/learn/01-window.fletx`, with their French in `content/fr/learn/`. Open them
beside this file, and look at them: the page `learn/01-window` of a build of yours. Change the title in the code there,
then write `css.remidner`: that is what your pages do too, with nothing more to write.

```
site/
  content/en/<page>.fletx     the pages, in English                       yours
  content/fr/<page>.fletx     the same, in French                         yours
  examples/<page>/            what a page shows, and its proof            yours
  run-example                 runs an example as its page says, and draws it    shared
  frog, froglight             one command at a time, the real ones        shared
  build.sh                    builds pages                                shared
  coverage/ locales/ shell/ tools/                                        the engine's: ask, do not change
```

## 1. The way to a page

1. Say the question of the page aloud, in the reader's words: column `question` of `coverage/pages.tsv`. One page, one question.
2. Make the example (section 4), first in Froglet, then in HTML and JavaScript, and **run both with the real FrogLight** (section 5). Look at
   the pictures.
3. Write the English page (sections 2 and 3). The answer is in the first screen: what one gets, the few lines, the window. Then
   why, then the one or two traps that everybody meets, then the next step.
4. Build it (section 6). Read it on a wide screen and at 390 pixels, at night and by day, on both tabs.
5. Write the French page (section 7), build both, read both again.
6. Go through the list of section 8.

## 2. The file of a page

```fletx
include std.dom;
import site.{Page, Lead, Run, Example, Folder, InFroglet, InHtml, Xref};

export fun App(): Node {
    return <Page>
        <Lead>You write a screen with the tags that you know. Two commands open it in a window of its own.</Lead>
        <Example id="learn/01-window"/>
        <p>
            Write another title in <code>notes.fletx</code>, or another colour in <code>notes.css</code>: the window
            follows.
        </p>

        <h2>Open it</h2>
        <p>
            In a terminal, go to the folder that holds <code>notes</code>. Then type the two commands that stand under
            the code.
        </p>
    </Page>;
}
```

- `import site.{…}` names the components that the page uses, and no other.
- The title is not in the file: it is in `coverage/pages.tsv`, with the question and the group of the menu.
- `<Lead>` comes first: one or two sentences, what one gets. It is also what a search engine shows of the page.
- `<h2>` starts a section. Three to six a page. It says what one does: "Open it", "When something is wrong". `<h3>` is there too, and
  is rarely needed. The contents of the page and the addresses of the sections are made from them.
- Plain elements: `<p>`, `<ul>`, `<ol>`, `<li>`, `<code>`, `<strong>`, `<em>` (the words of a button, or what one reads on the
  screen), `<table>` with `<thead>` and `<tbody>`.
- A line of text can be broken between two words, never beside an inline element: `<code>notes</code>` must have a word before it
  and after it on its line. The build says which line is wrong.
- In the text, `{` opens a value: write `{"{"}`. `<` is `&lt;` and `&` is `&amp;`.
- In a string, `"` is `\"`, a line break is `\n`, and `${` is `\${`. A string stays on one line; long ones are joined with `+`:
  `text={"first line\n" +` and the next string on the next line.

**The text speaks of Froglet.** One sentence at most says what differs in the other tab. Froglet is explained as it comes, a word at a time,
in a lesson where it is needed: `include` in lesson 1, `state` where something first changes. A link leads to Froglet's own pages for
the rest.

## 3. The components

They are in `shell/site.fletx`, each with a line that says what it is for.

### Code that one runs

**`<Example id="learn/03-change"/>`** the block of a lesson. It has two tabs, *Froglet* and *HTML and JavaScript*; under them the files of the
application, then the commands that one types, and beside them its window, which runs. The reader can change the code, on both sides:
Froglet is compiled in the page, a mistake is said under the files, and the window follows. Only the lines that are new since the
lesson before are shown, lit; the whole file is one click away. All of it comes from the folder of the example: there is nothing to
type here, and no `<Run>` above it for the same commands.

**`<Folder id="learn/03-change"/>`** the end of a lesson, "What you have now": all the files of the side that is open, each with its copy
button, and the folder to take away as a .zip.

**`<Window id="learn/03-change"/>`** the window alone, without its code.

**`<InFroglet>…</InFroglet>`, `<InHtml>…</InHtml>`** what is seen with one tab only: a command that names `out` on one side and `notes` on the
other. For commands and code. Prose that has to be written twice is prose that says too much.

**`<Run command="froglight --site out --watch"/>`** a command. Without the `$`. More words when they are needed:

```fletx
<Run command="froglight --site out --size 720x480 --capture notes.bmp" on="Windows, macOS"/>
<Run command={"cd notes\n" + "npm install"}/>
<Run command="frog check main.flet" answer={"main.flet: OK"}/>
<Run command="frog build --target web notes -o out" output="learn/01-window/output/wrong-class.txt"/>
```

`on` says where it runs, when it does not run everywhere: that is the only place where a page says it. `output` is the file, in the
folder of your example, that keeps what the command gave when you ran it. Prefer it to `answer`: nobody can mistype it.

**`<Excerpt id="guides/network" file="notes.js" lines="3-12" mark="5"/>`** some lines of a file of an example, with their numbers.
`mark` lights some of them ("5", "3-5,9"). Without `lines`, the whole file; `fold={12}` then shows twelve lines, and the others one
click away. Prefer it to `<Code>`: the page shows what was run. With two sides, the file is looked for in Froglet's folder first.

**`<Change file="notes/notes.css" text={" body {\n-  background: #f4f7f5;\n+  background: #dff3e4;\n }"}/>`** a change to a file. Each
line starts with a blank, `-` or `+`.

**`<Code text={"…"}/>`** code that is not in an example: a line of a manifest, a piece of another project. `file="notes/manifest.json"`
gives it a name and its language; `type="json"` its language alone.

**`<Ask question={"inspect_describe {\"selector\": \"#text\"}"} answer={"…"}/>`** a question to the inspector, and what it says.

### In the text

| Component | What for |
|---|---|
| `<Xref page="learn/18-identity">lesson 6</Xref>` | a link to another page, or to a section of it, `page="guides/network#ports"`. A page that is not written yet shows its words without the link: link to it all the same |
| `<Care>…</Care>` | to keep in mind: what everybody stumbles on, where one meets it. Two a page at most |
| `<Yet>…</Yet>` | in a sentence, something that does not exist yet. Say in the same line what to do instead |
| `<Said>…</Said>` | what a person says or asks |
| `<Aside>…</Aside>` | a small line: where and when something was measured |
| `<Term id="state">state</Term>` | a word of `coverage/glossary.tsv`, where the page uses it first. Only the ids that are there: ask for another one in your result |
| `<Margin kind="electron">…</Margin>` | two or three lines for some readers: `electron`, `tauri`, `web`, `react`, `hood` (how it works inside), `froglet`. Its children are `<p>`. One or two a page, never what everybody needs |
| `<Recap><ul>…</ul><Try>…</Try><Answer><p>…</p></Answer></Recap>` | the end of a lesson. The answer is code or words that were run |

### Pictures

```fletx
<Shot src="examples/guides/dark/output/night.png" alt="Pond notes at night: the field is dark, and its words are pale">
    The same page, when the system is dark.
</Shot>
```

A picture is one that LilyFrame drew, from the folder of your example. **No picture that comes out of an image generator, ever.** `alt`
says what one sees. The text inside is the caption; it can be left out: `<Shot src="…" alt="…"/>`. `spot={["37%", "26%", "22%", "9%"]}`
shows where to look (left, top, width, height). `<Pair>` puts two of them side by side.

## 4. The folder of an example

```
examples/learn/03-change/
  example.json        what the page must know
  froglet/            the first tab
    notes/              the application, as the reader has it
      notes.fletx          the screen
      index.html          the page around it
      notes.css
    notes.fr/           the files that have words in them, in French
      notes.fletx
      index.html
  html/               the second tab: the same window
    notes/
      index.html
      notes.css           the same file as on the other side
      notes.js
    notes.fr/
  output/             what FrogLight gave: pictures, answers of commands
```

```json
{
    "id": "learn/03-change",
    "folder": "notes",
    "after": "learn/01-window",
    "run": {
        "froglet": "frog build --target web notes -o out\nfroglight --site out --size 720x480",
        "html": "froglight --site notes --size 720x480",
        "on": "Windows, macOS"
    },
    "window": { "height": 440 }
}
```

| Key | |
|---|---|
| `id` | the way to the folder |
| `folder` | the name of the application's folder. It is `notes` for the whole course |
| `after` | the example that this one starts from: only what changed since, on the same side, is lit and unfolded |
| `run` | what one types, for each side; it stands under the files. `on` when it does not run everywhere |
| `order` | the files in the order of the tabs. Without it `notes.fletx`, `main.flet`, `index.html`, then the alphabet. The first file that changed is in front |
| `window` | the window beside the code; without this key there is none. `height` in pixels (380); `"under": true` puts it under the code, on the whole width; `"bar": "page"` when the page draws its own title bar (lesson 6); `"width": true` lets the reader make it narrower (lesson 3: put it under the code); `"scheme": true` lets them see the page by day and at night; `"from": "out"` below |

Pictures and fonts can be in the folder: they are not shown as code, the window has them, and `<Folder>` gives them.

**Copy the folder of the lesson before, then change it**, on both sides. The lines that the page lights are found by comparing the two.

**The build makes the window in Froglet itself**, with the command of `run`, and stops with frog's own words when it refuses the program.
Keep no `out/`.

**The screen is called `notes.fletx`**, never `main.fletx`: a library built for the machine cannot be called `main` (FLETC1516).

**Where it does not run from Froglet today**, one honest line on the page, and the gap in `FROGLET-GAPS.md`. Show what works. Say in your result which one, and give
the exact message. The lesson after it, when it has both sides again, is compared in Froglet with the last lesson that had that side.

**The application speaks French on the French page.** `notes.fr/` holds the files whose words change (*Pond notes* is *Carnet*, *Write
here* is *Écrivez ici*), and those files only; the page takes the others from `notes/`. Nothing to write in the page for it. A file has
the same lines in both, since the text of the page names them by their number: the build checks that there are as many. Names of files,
of classes and of variables do not change.

**A page that another compiler makes** (a React project). The sources are the folder that the reader sees, and the window shows what was
built from them, in a folder beside: `"window": { "from": "out" }`. Build it yourself, with the command of the page, and keep it, in the
same place as `notes/` (`out.fr/` for the French one). Such code is read, and cannot be changed in the page.

### The forms in Froglet that were run on 24 December, with frog and the real FrogLight

One command builds them all: `frog build --target web notes -o out`, then `froglight --site out`.

1. **A screen with your own CSS** (lesson 1). `notes.fletx` exports `App()`; `include "notes.css" as css;` gives the names of the classes; `index.html`
   links the sheet and names the screen, `<script type="application/froglet" src="notes.fletx"></script>`. Without that `index.html`, frog
   writes a `notes.html` that does **not** load `notes.css`: the page has no style. That is why the folder has its own page.
2. **Your HTML, kept as it is** (lesson 4). `index.html` is an ordinary page, without any tag for Froglet; `main.flet` says `include "index.html" as
   page;`, and each `id` is a member: `page.text.onInput(fun(e: Event) { page.count.setText("${page.text.value().length} letters"); });`,
   `page.today.onClick(…)`, `page.text.setValue("…")`. A fragment, `include "badge.html" as Badge;`, is a component of a `.fletx`.
3. **A style in MOSS** (lesson 13). `include "tasks.moss" as s;`. frog writes `tasks.css` in `out`; an `index.html` of your own has to link it,
   `<link rel="stylesheet" href="tasks.css">`. Without `index.html`, open `--page notes.html`: that one links it.
4. **The page's own script, beside Froglet** (what asks the system: files, a menu, what is kept). `index.html` names a second script after the
   first, `<script type="module" src="keep.js"></script>`. From Froglet to it, `send("keep", note)`; there, `globalThis.froglet = {
   send(channel, text) { localStorage.setItem('note', text); } };`. From it to Froglet, `document.dispatchEvent(new MessageEvent('note',
   { data: text }));`, heard in `App` by `document.addEventListener("note", fun(e: Event) { note = e.data ?? ""; });`.
   Do **not** `import { call } from './main.js'` in that script: the kit's FrogLight runs a module a second time when another one imports
   it, and the screen is there twice. (A browser runs it once: it is a fault of LilyFrame, told to the lead.)

### What the window of a page can do

The reader's own browser draws it. That is said once, on `learn/index`: do not say it again. It has the title that FrogLight gives.

- Styles, scripts, modules (`import` between files of the folder), `new Worker("primes.js")`, `fetch` of a file of the folder,
  canvas, pictures and fonts of the folder.
- `window.lilyframe`, for lessons 7 to 9, is a stand-in (`shell/parts/stand-in.js`): `fs` (`home`, `stat`, `readFile`,
  `writeFile`, `delete`) over two notes that live in the page, and `dialog` (`showOpenDialog`, `showSaveDialog`) drawn in the page. It has
  no `menu`: your code must test it, `if (!lily.menu) return;`, as an application has to on Windows and Linux.
- `localStorage` lasts as long as the page.
- No Node, no `<iframe>`, no link from one page of the folder to another: for these, no window; show the picture that LilyFrame drew.

A window that shows something else than what LilyFrame draws is a fault of the page. Compare it with your picture.

## 5. Running an example

```sh
cd <this folder>
./run-example learn/03-change                                               # both sides, both languages
./run-example learn/03-change --also "--color-scheme dark" --name night     # the same, with more words for froglight
```

It types the commands of `run` in a copy, with the real frog and the real FrogLight, keeps the pictures in `output/` (`froglet.png`, `html.png`,
`froglet.fr.png`, `html.fr.png`) and says by how many dots the two sides differ. They are the same window: aim at none. **Look at the
pictures.**

For one command, from the folder of the example (`froglet/` or `html/`):

```sh
cd examples/learn/03-change/froglet
../../../../frog check notes/notes.fletx
../../../../froglight --site ../html/notes --click 60,330 --type-text "Records" --wait 300 --capture ../output/after.png
```

`./frog` and `./froglight` are the real ones; the second is out of sight, one at a time for all of us, stopped after a minute, and makes a
`.png` of the `.bmp`. `--in fr` takes the files of `notes.fr/`. `LOG=1` before it shows the log. To keep the answer of a command, send it to
a file of `output/`, then cut what a reader does not need.

- `kit.sh` says which frog and which FrogLight are run. The sources to read are those of `~/RiderProjects/LilyFrame`, read only. When the kit is older than what a page needs, say so in your result and write from the
  tests of the repository.
- To click and type without a hand: `--click x,y`, `--type-text "words"`, `--key Enter`, `--wait 500`, `--exit-after 5`, in this order of doing;
  for a dialog, `LILYFRAME_DIALOG_ANSWER=/tmp/note.txt`.
- Never `froglight` without this wrapper: a window would open over the owner's work.
- Try the mistakes too. The messages of lesson 1 were read on the screen, not imagined.

A fact that neither the sources nor the tests show, and that you have not run, is not written.

## 6. Building and looking

```sh
OUT=<your own folder> zsh build.sh learn/03-change                    # in English
OUT=<your own folder> zsh build.sh --lang en,fr learn/03-change       # both
```

About ten seconds. A second build waits for the first one. Serve the folder that you gave as `OUT`, on a port of your own, and look at it.

Pictures of the page itself, with the shared tool (`…/scratchpad/shot.sh`, one scenario at a time): 1440x900 and 390x844. The
site is at night by default; for the day, `localStorage.setItem('lilyframe-theme', 'light')` and load it again. For the second tab,
`localStorage.setItem('lilyframe-written', 'html')`.

Beside its window, a file shows 65 characters a line; on a phone, 40. A longer line is reached by scrolling, and is read badly.
Keep the lines of an example under 60 characters: in a `.fletx`, whose lines are set back by four, that is short.

## 7. French

`content/fr/<page>.fletx`, the same components in the same order, the same facts. It is **written**, not translated word for word:
read it aloud. « vous », « … », and the words of the site: *fenêtre*, *feuille de style* or *CSS*, *dossier*, *fichier*, *écran*, *leçon*,
*compiler*. Names of files, commands and what the terminal says stay in English. The application speaks French (`notes.fr/`, section 4), and
the text names its buttons as one reads them there.

- Type plain spaces before `: ; ? !` and inside `« »`: the build makes them no-break spaces, in the text and not in code.
- When the page is finished: `node tools/locales.mjs --done fr --page learn/03-change`. It writes at the top from which English
  page it was made; change the English afterwards, and the reader is told until the French has followed.
- Its title and its question are in `locales/fr.json`, already there. If you want another one, tell the engine.

## 8. Before you say that it is finished

- [ ] One question, answered in the first screen. The page reads in five to eight minutes.
- [ ] Froglet's tab is the one that the text follows. Both sides were run, and draw the same window.
- [ ] Everything on it was run today, or is proved by the tests of the repository. The pictures are LilyFrame's.
- [ ] On the page, a change in each file is followed by the window, on both tabs.
- [ ] The notebook, everyday notes, the first names. No pizza, boat, tide, bird or soup, in the code either. The frogs who order lily
      pads and share them are a light wink, now and then, not the subject of each example.
- [ ] The people of the examples are **Lily, Mint, Moss and Dew**, the same in both languages (owner, 24 December). Nour, Basile, Inès and Théo
      are gone. On a page about MOSS or DEW, the languages, only Lily and Mint, so that nobody mixes them up.
- [ ] A date, a day or a time is there only when the page needs one.
- [ ] **Tried, or coming.** A page never says that something is written and not tried. Either the steps are there, because we ran them or because the
      repository proves that they run (its tests, its recorded runs), or the page says `<Yet/>` ("Coming soon", « Bientôt ») and one or two sentences on
      what it will bring, with no date, no excuse and no steps. What is tried and what is not goes to `PROGRESS.md`. `node data/check.mjs` finds the words
      (`data/jamais.json`), and a build refuses the page.
- [ ] No "open source", no "sandbox", no figure without its date and its system.
- [ ] What runs on one system only says so in `on`, and nowhere else.
- [ ] A limit is where the reader meets it, in one line, with what to do instead. No list of what is missing.
- [ ] Short sentences, plain words. No slogan, no exclamation mark, no em dash, no "not only … but".
- [ ] Copied into a new folder, the files of `<Folder>` give what the page promises.
- [ ] Wide and 390 pixels, night and day, English and French.

## 9. What is shared

`coverage/pages.tsv` (titles, questions, groups), `coverage/glossary.tsv`, `coverage/search-words.tsv` (the words of a reader for which the
search must find your page), `locales/`, `shell/` and `tools/` belong to the engine. Do not change them: write in your result what you
need, exactly (the new title in both languages, the words of the search, the component that is missing).

A new part of the documentation, such as **Embed**, is one line in `coverage/entries.tsv` (`Embed	embed	Embed	embed/	Test and ship	A page in your own program…`:
the word of the bar that opens it, then its line in the menu), its pages in `coverage/pages.tsv`, its names in `locales/fr.json` (`part/embed`,
`line/embed`, `page/embed/…`, `question/embed/…`), and its drawing, `shell/drawings/embed.svg`. The bar, the menus, the search and the foot follow.
