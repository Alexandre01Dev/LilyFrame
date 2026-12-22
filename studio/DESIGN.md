---
version: beta
name: LilyFrame Studio
description: The visual editor of LilyFrame projects - pages, logic, services and an assistant over one set of sources.
colors:
  frame: "#e3dfd9"
  well: "#f0ede9"
  sheet: "#fefdfc"
  ink: "#1f1b16"
  dim: "#68625c"
  line: "#e2dfdb"
  soft: "#f3f1ed"
  raised: "#fffffe"
  you: "#cd330b"
  on-you: "#fffcfc"
  you-ground: "#ffe7e1"
  ai: "#046879"
  on-ai: "#f7fdfe"
  ai-ground: "#d9f0f6"
  leaf: "#2f8f4e"
  flower: "#ea5f98"
  dark-frame: "#141210"
  dark-well: "#0e0d0b"
  dark-sheet: "#22201d"
  dark-ink: "#efece9"
  dark-dim: "#ada8a3"
  dark-line: "#393633"
  dark-soft: "#302d2a"
  dark-raised: "#4a4743"
  dark-you: "#fe7f57"
  dark-on-you: "#270d08"
  dark-you-ground: "#4d2d25"
  dark-ai: "#72cede"
  dark-on-ai: "#021c22"
  dark-ai-ground: "#1b383e"
  dark-leaf: "#4fb36b"
  dark-flower: "#f78bb6"
typography:
  body: {fontFamily: "system-ui", fontSize: 13px, fontWeight: 400, lineHeight: 18px}
  small: {fontFamily: "system-ui", fontSize: 12px, fontWeight: 400, lineHeight: 17px}
  heading: {fontFamily: "system-ui", fontSize: 13px, fontWeight: 600, lineHeight: 18px}
  title: {fontFamily: "system-ui", fontSize: 22px, fontWeight: 650, lineHeight: 28px}
  source: {fontFamily: "ui-monospace", fontSize: 12.5px, fontWeight: 400, lineHeight: 20px}
rounded: {mark: 5px, row: 8px, field: 9px, card: 12px, panel: 14px, sheet: 16px, round: 99px}
---

# The look of LilyFrame Studio

This describes the editor in `studio/editor/`. The earlier workspace in `studio/src/` keeps the look it had; the
text that described it is this file at commit `41c166ef`. The owner chose this direction on 2026-12-22 (`SPEC.md`).
Pictures: `docs/design/pictures/`, two of the former look (`before-*`) and six of this one.

## What it is for

One person makes a page and what is behind it, by hand, with an assistant, or both. The page being made is the most
colourful thing in the window. Everything around it is quiet, and is there because it can be used now.

## The idea: two hands on one page

Colour says who is acting, and nothing else.

- **Vermilion (`you`)** is what the user holds or does: the selection, its handles and spacing, the current section,
  Publish, a value changed here, an error that waits for them.
- **Teal (`ai`)** is the assistant, and only the assistant: its pins and frames on the page, its Keep button. When no
  proposal is open the only teal is the word Ask, and the assistant's field while it is typed in. While a proposal is
  shown, the marks of the selection step back.
- **Green and pink (`leaf`, `flower`)** are the lily's own. The mark uses them, and the logic section borrows them for
  what a step is: green goes outside or has gone well, pink chooses a way (if, for each, try), grey is memory.
- Everything else is one warm neutral hue at different lightness. No second grey, no gradient, no glow.

`node studio/docs/design/palette.mjs` computes the colours in OKLCH and fails when a text loses its contrast: 4.5:1 for
text on every ground it is used on, 7:1 for ink. The same roles exist in the dark theme with their own values. The
theme follows the computer until the user chooses.

## The window

A frame, one sheet in it, and the canvas as a well in the sheet. The sections are tabs cut into the sheet's left edge:
the current one is the sheet itself, so where you are needs no other sign. Making is at the top (Page, Theme, Add,
Logic), checking and running below a gap (Brief, Code, Server, Tests), the Studio's own settings at the foot. Each has
a word under its icon.

Left is what there is, middle is the thing, right is what can be said of the selection. The assistant is one field at
the foot of the canvas: it says what it is about (the selection, in vermilion) before anything is typed.

Corners follow size: 4 to 6px for a mark, 8 or 9px for a row or a field, 12px for a card, 14 to 16px for a panel and
the sheet, round only for the main action of a place. A shadow means "this floats and will go": menus, the assistant,
the toolbar of the selection.

## Words

Texts are in `locales/editor.fr.json` and `locales/editor.en.json`, never in the code; a test compares the two. Plain
words before the trade's: "Quand on clique", "À revoir avant de partager". The compiler's own messages are shown as
they are, next to the name of the step or the file they are about. An error says what to do next.

Sentence case. No welcome, no praise, no exclamation. A number shown is one that was measured.

## Honesty

- Nothing is shown as working that is not. What needs a tool that is absent says which one, or is not there.
- What will leave the computer is shown first, whole, with where it goes.
- A proposal is drawn from a real build. It cannot be kept before the compiler has read it.
- The site is said to be in a folder of the computer, not online.

## States and keyboard

Every control has a rest, hover and focus state; one that cannot be used now is dimmed, or absent. There is no pressed
state yet. Focus is a two-pixel ring, vermilion on a neutral ground and ink on a vermilion or teal button, or an inner
line in a field, teal in the assistant's. Everything reachable with the mouse is reachable with Tab, except drawing on
the canvas, which has the settings as its other way: the arrow keys go from an element to the next, with Alt they move
it, and sizes are fields. Icon buttons carry a name. Undo is the same everywhere, for the hand and for the assistant.

Nothing moves by itself: the editor has no animation, so reduced motion has nothing to remove. The project's pages keep
theirs in the preview.

## Logic, twice

Blocks and wires are two drawings of the same function, and its code is a third. A block is a sentence whose holes are
fields; what it contains is inside it. Wires run left to right, a loop returns under itself, and the places
come from the code: nobody arranges them. After a run each step shows its time or its trouble where it stands.

## Do and don't

- Do give each place one main action, and let the rest be plain words or icons.
- Do use the project's own content in thumbnails and previews; never a picture of a page that does not exist.
- Do vary the size of things by their weight, and align left.
- Don't use colour for decoration, for categories in lists or for a state a word can say.
- Don't put a card around what a title and some space already hold together.
- Don't add gradients, glows, glass, large soft shadows, emoji, uppercase labels or three equal cards in a row.
- Don't use one radius everywhere, or a pill for anything but an action.
- Don't invent numbers, names of clients or activity.
- Don't imply that something was sent, saved or checked when it was not.
