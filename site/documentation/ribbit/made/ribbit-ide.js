// Ribbit over a page: the real workbench, in a window that grows out of an element of the page and goes back into it.
//
//   import { ouvre, precharge } from "./ribbit-ide.js";
//   button.addEventListener("pointerenter", precharge);     // if you like: Ribbit loads while the pointer comes
//   await ouvre({
//     files: { "main.fletx": "…", "roue.flet": "…" },       // they are in the explorer
//     actif: "main.fletx",                                  // this one is in a tab
//     depuis: element,                                      // the window grows out of it
//     onFerme(files) {},                                    // the files, as the reader leaves them
//     compile,                                              // froglet-page.js's: the red lines and the problems are the compiler's
//     runner, vue: true,                                    // maker.js's: what the code draws, at the right (« Rendu »)
//     frog: () => import("./frog-cli.js"),                  // the command line: with it come a terminal and a Run button
//     projet: "roue", langue: "fr",                         // the project's name; the page's language by default
//     theme: "light",                                       // "dark" or "light", until the reader chooses one in the settings
//   });
//
// `ouvre` answers once Ribbit can be used, with { ferme }. It is one window: a call while it is open changes nothing.
// `frog` is frog-cli.js's module, a function that loads it (called at the first command), or just a function:
//   frog(args, { files, cwd, onOut, onWait, signal }) → { code, out, files }
// args: the words after "frog"; files: the workbench's, by full path, in cwd or under it ("/roue/main.fletx" in "/roue");
// onOut(text, { error }) prints at once, and out is printed at the end when nothing was; the files it gives back go in the
// workbench. For a program that reads, onWait() then the module's send(line); for Ctrl+C, its stop(), and signal.
//
// `runner(answer, files)` makes a page of what `compile` answered: maker.js gives the two of them, for Froglet as for HTML, CSS
// and JavaScript. The view is then in the Extensions menu, where the reader turns it on and off; `vue: false` leaves it off at
// first. What the reader chose the last time comes before what the page asks.
//
// This file depends on no other and loads nothing before the first call. Ribbit is in dist/, beside it: the frame must be
// of the page's own origin, and the server must let the page frame it.

const HOME = new URL("dist/index.html", import.meta.url).href;
const TIME = 260;
const calm = matchMedia("(prefers-reduced-motion: reduce)");
const words = {
  fr: { close: "Fermer Ribbit", tip: "Fermer (Échap)", wait: "Ribbit arrive…", failed: "Ribbit n’a pas pu se charger.", again: "Réessayer" },
  en: { close: "Close Ribbit", tip: "Close (Esc)", wait: "Ribbit is coming…", failed: "Ribbit could not be loaded.", again: "Try again" },
};

let win = null; // the window's elements, once made
let frame = null; // the promise of the frame's side (window.ribbit in dist/frame.js)
let shown = null; // what is open: { ferme, ready, … }

/** Loads Ribbit without showing it. */
export function precharge() { return load().then(() => {}, () => {}); }

export function ouvre(options) { return (shown ?? (shown = show(options))).ready; }

// ---- The window

const LOOK = `
:host { all: initial; }
dialog { position: fixed; inset: 0; width: 100%; height: 100%; height: 100dvh; max-width: none; max-height: none; margin: 0; border: 0; padding: 0; background: none; overflow: hidden; overscroll-behavior: contain; }
dialog::backdrop { background: none; }
.veil { position: absolute; inset: 0; background: rgb(9 22 17 / .55); touch-action: none; }
.box { --ground: #0b0b0c; --ink: #ececef; --gap: clamp(20px, 4.5vmin, 48px); position: absolute; inset: 0; margin: auto; width: min(100% - 2 * var(--gap), 1520px); height: min(100% - 2 * var(--gap), 1000px); border-radius: 16px; overflow: hidden; background: var(--ground); color: var(--ink); box-shadow: 0 30px 90px rgb(0 0 0 / .38); transform-origin: 0 0; font: 500 14px/1.4 system-ui, sans-serif; }
iframe { position: absolute; inset: 0; width: 100%; height: 100%; border: 0; opacity: 0; color-scheme: normal; }
.wait { position: absolute; z-index: 1; inset: 0; display: grid; place-content: center; justify-items: center; gap: 14px; opacity: 0; transition: opacity .2s; pointer-events: none; }
.wait.on { opacity: 1; }
.wait.failed { pointer-events: auto; }
.wait svg { width: 34px; height: 34px; fill: #71d7a2; animation: breathe 1.6s ease-in-out infinite; }
.wait.failed svg { animation: none; opacity: .5; }
.wait p { margin: 0; }
@keyframes breathe { 50% { opacity: .35; } }
button { font: inherit; color: inherit; cursor: pointer; border: 0; }
.wait button { background: #71d7a2; color: #0b1f14; font-weight: 600; padding: 9px 16px; border-radius: 9px; }
.close { position: absolute; z-index: 2; top: 8px; right: 10px; width: 32px; height: 32px; padding: 0; display: grid; place-items: center; border-radius: 9px; background: none; opacity: .8; }
.close:hover { opacity: 1; background: color-mix(in srgb, var(--ink) 14%, transparent); }
:focus-visible { outline: 2px solid #71d7a2; outline-offset: 2px; }
.close:focus-visible { outline-offset: -2px; opacity: 1; }
.close svg { width: 15px; height: 15px; fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; }
@media (max-width: 640px), (max-height: 480px) {
  .box { inset: var(--top, 0) 0 auto; width: 100%; height: var(--high, 100%); margin: 0; border-radius: 0; box-shadow: none; }
}
@media (prefers-reduced-motion: reduce) { .wait svg { animation: none; } .wait { transition: none; } }
`;

function make() {
  const host = document.createElement("ribbit-ide");
  const root = host.attachShadow({ mode: "open" });
  const look = new CSSStyleSheet();
  look.replaceSync(LOOK);
  root.adoptedStyleSheets = [look];
  root.innerHTML = `<dialog aria-label="Ribbit"><div class="veil"></div><div class="box">
    <div class="wait" role="status"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 12 19.5 8.6A8.5 8.5 0 1 0 20.5 12z"/></svg><p></p><button type="button" hidden></button></div>
    <button class="close" type="button"><svg viewBox="0 0 16 16" aria-hidden="true"><path d="m3 3 10 10M13 3 3 13"/></svg></button>
    <iframe title="Ribbit" allow="clipboard-read; clipboard-write"></iframe></div></dialog>`;
  const $ = (name) => root.querySelector(name);
  win = { host, dialog: $("dialog"), veil: $(".veil"), box: $(".box"), wait: $(".wait"), say: $(".wait p"), again: $(".wait button"), close: $(".close"), view: $("iframe") };
  win.close.onclick = () => shown?.ferme();
  // Escape on the window's own button, the back gesture of Android: the browser asks to close the dialog.
  win.dialog.addEventListener("cancel", (e) => { e.preventDefault(); shown?.ferme(); });
  win.dialog.addEventListener("close", () => shown?.gone());
  // A click outside, begun outside.
  let down = null;
  win.dialog.addEventListener("pointerdown", (e) => { down = e.target; });
  win.dialog.addEventListener("click", (e) => { if (e.target === win.veil && down === win.veil) shown?.ferme(); });
  document.body.append(host);
}

/** The frame's side, loaded: the same promise at each call, a new try after a failure. */
function load() {
  if (!win) make();
  return frame ??= arrive(() => { win.view.src = HOME; }).catch((error) => { frame = null; throw error; });
}

function arrive(go) {
  return new Promise((done, fail) => {
    win.view.addEventListener("load", () => {
      let ribbit = null;
      try { ribbit = win.view.contentWindow.ribbit; } catch { /* the page of an error */ }
      if (ribbit) ribbit.ready.then(() => done(ribbit)); else fail(new Error("Ribbit could not be loaded: " + HOME));
    }, { once: true });
    go();
  });
}

// ---- One visit

function show({ files, actif, depuis, onFerme, compile, frog, runner, vue = true, theme = "", projet = "", langue = document.documentElement.lang || navigator.language }) {
  const locale = /^fr/i.test(langue) ? "fr" : "en", say = words[locale];
  const back = document.activeElement;
  let ribbit = null, closing = false, given = false, late = 0;
  if (!win) make();
  const { dialog, box, wait, view } = win;

  const unlock = lock();
  // Cmd+W closes a tab in an editor, and the whole page here: the browser asks first when there is something to lose.
  const stay = (e) => { if (ribbit?.changed()) e.preventDefault(); };
  addEventListener("beforeunload", stay);
  win.close.setAttribute("aria-label", say.close);
  win.close.title = say.tip;
  wait.className = "wait";
  dialog.showModal();
  fit();
  visualViewport?.addEventListener("resize", fit);
  visualViewport?.addEventListener("scroll", fit);
  fly(depuis, true);
  const begun = performance.now();

  const ready = (async () => {
    // The window's first picture before the work: its flight then goes on by itself, whatever the page does meanwhile.
    await new Promise((ok) => requestAnimationFrame(() => setTimeout(ok)));
    for (;;) {
      wait.classList.remove("failed");
      win.say.textContent = say.wait;
      win.again.hidden = true;
      late = setTimeout(() => wait.classList.add("on"), 350);
      try {
        ribbit = await load();
        if (!ribbit.takes(files, { runner, frog, theme })) ribbit = await (frame = arrive(() => view.contentWindow.location.reload()));
        if (closing) return { ferme };
        ribbit.open(files, { active: actif ?? Object.keys(files)[0], project: projet, locale, compile, frog, runner, view: vue, theme, leave: ferme, colours });
        break;
      } catch (error) {
        console.error(error);
        ribbit = null;
        frame = null;
        clearTimeout(late);
        if (closing) return { ferme };
        wait.classList.add("on", "failed");
        win.say.textContent = say.failed;
        win.again.textContent = say.again;
        win.again.hidden = false;
        await new Promise((ok) => { win.again.onclick = ok; });
      }
    }
    clearTimeout(late);
    wait.classList.remove("on");
    view.style.opacity = 1;
    // Not before the window has most of its size: until then, what it shows would be squeezed.
    const delay = Math.max(0, TIME * .4 - (performance.now() - begun));
    if (!calm.matches) view.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 160, delay, easing: "ease-out", fill: "backwards" });
    ribbit.focus();
    return { ferme };
  })();

  /** The files go back to the page, then the window to where it came from. */
  function give() {
    if (given) return;
    given = true;
    const now = ribbit ? ribbit.close() : { ...files };
    try { onFerme?.(now); } catch (error) { console.error(error); }
  }
  async function ferme() {
    if (closing) return;
    closing = true;
    clearTimeout(late);
    give();
    const end = await fly(depuis, false);
    dialog.close();
    end();
  }
  function gone() {
    closing = true;
    give();
    shown = null;
    view.style.opacity = "";
    visualViewport?.removeEventListener("resize", fit);
    visualViewport?.removeEventListener("scroll", fit);
    removeEventListener("beforeunload", stay);
    unlock();
    (back?.isConnected && back !== document.body ? back : depuis)?.focus?.({ preventScroll: true });
  }
  return { ready, ferme, gone };
}

/** The colours of the theme that the reader chooses, for what the window shows of itself. */
function colours({ ground, ink, dark }) {
  win.box.style.setProperty("--ground", ground);
  win.box.style.setProperty("--ink", ink);
  win.box.style.colorScheme = dark ? "dark" : "light";
}

/** On a phone, the window is what the keyboard leaves of the screen. */
function fit() {
  const v = visualViewport;
  if (!v || v.scale > 1.01) return;
  win.dialog.style.setProperty("--high", v.height + "px");
  win.dialog.style.setProperty("--top", v.offsetTop + "px");
}

/** The page behind does not scroll, and does not move when its scroll bar goes. */
function lock() {
  const { style } = document.documentElement;
  const before = [style.overflow, style.scrollbarGutter];
  if (innerWidth > document.documentElement.clientWidth) style.scrollbarGutter = "stable";
  style.overflow = "hidden";
  return () => { [style.overflow, style.scrollbarGutter] = before; };
}

/** The window's flight, out of an element or back into it. Only transforms and opacity: the page's work cannot jolt it. */
async function fly(element, opening) {
  const { box, veil, view } = win;
  const still = calm.matches;
  const to = box.getBoundingClientRect(), from = element?.getBoundingClientRect();
  const seen = from && from.width > 0 && from.bottom > 0 && from.top < innerHeight && from.right > 0 && from.left < innerWidth;
  const small = still ? "none" : seen
    ? `translate(${from.left - to.left}px, ${from.top - to.top}px) scale(${from.width / to.width}, ${from.height / to.height})`
    : `translate(${to.width * .02}px, ${to.height * .02 + 10}px) scale(.96)`;
  const way = opening ? "normal" : "reverse";
  const time = { duration: still ? 120 : TIME, direction: way, fill: "both" };
  const flight = box.animate([{ transform: small }, { transform: "none" }], { ...time, easing: opening ? "cubic-bezier(.4, 0, .2, 1)" : "cubic-bezier(.8, 0, .6, 1)" });
  const all = [flight, box.animate([{ opacity: 0 }, { opacity: 1, offset: still ? 1 : .2 }, { opacity: 1 }], time), veil.animate([{ opacity: 0 }, { opacity: 1 }], time)];
  if (!opening && !still) all.push(view.animate([{ opacity: 1 }, { opacity: 0 }], { duration: TIME * .5, fill: "forwards" }));
  const end = () => { for (const a of all) a.cancel(); };
  await Promise.all(all.map((a) => a.finished)).catch(() => {});
  if (opening) end();
  return end;
}
