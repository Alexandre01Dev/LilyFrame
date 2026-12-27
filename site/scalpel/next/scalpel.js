// scalpel.js: the section about Scalpel, the tool that looks inside a running application.
//
// Scalpel's own window (window/) runs in this page. Beside it, the application it measures: a logbook that does not exist. Open its
// photos, close them: Scalpel shows what they left behind, and so does the water, which keeps their reflection.
import { paint } from "./photos.js";
import { print } from "./print.js";
import { water } from "./water.js";

export const strings = {
    en: {
        title: "Where does the memory go?",
        lead: "Scalpel looks inside an application while it runs, on a Mac. It shows what takes memory, and which part of the application it comes from. Mark a moment, go on using the application, and you see what has changed since.",
        invented: "The application and all its figures are invented for this demonstration.",
        app: "Reed Logbook", day: "Saturday 19 December", frame: "Scalpel, measuring the logbook",
        entries: [["9:10", "Basile", "Second coat on the hull. Dry on Monday."], ["10:40", "Inès", "New ropes on board, 24 metres."], ["11:25", "Nour", "Photos of the day."]],
        open: "Open the photos", close: "Close the photos", photos: "Photos",
        steps: ["Press *Mark*. Scalpel remembers this moment.", "Open the photos. The memory goes up.", "Close them. It comes down, but not all the way.", "Open *main*. What stayed is there."],
        found: "That is a leak: main still holds the pictures of a window that is closed.",
        away: "To come back to this logbook, open the first line in Scalpel.",
        recording: "Open a recording of the logbook, with one slow picture in it",
    },
    fr: {
        title: "Où passe la mémoire ?",
        lead: "Scalpel regarde dans une application pendant qu’elle tourne, sur un Mac. Il montre ce qui pèse, et de quelle partie de l’application cela vient. Posez un repère, continuez à vous servir de l’application, et vous voyez ce qui a changé depuis.",
        invented: "L’application et tous ses chiffres sont inventés pour cette démonstration.",
        app: "Reed Logbook", day: "Samedi 19 décembre", frame: "Scalpel mesure le journal de bord",
        entries: [["9 h 10", "Basile", "Deuxième couche sur la coque. Sèche lundi."], ["10 h 40", "Inès", "Cordages neufs à bord, 24 mètres."], ["11 h 25", "Nour", "Photos du jour."]],
        open: "Ouvrir les photos", close: "Fermer les photos", photos: "Photos",
        steps: ["Appuyez sur *Repère*. Scalpel retient ce moment.", "Ouvrez les photos. La mémoire monte.", "Fermez-les. Elle redescend, mais pas jusqu’en bas.", "Ouvrez *main*. Ce qui est resté est là."],
        found: "C’est une fuite : main garde les images d’une fenêtre fermée.",
        away: "Pour revenir à ce journal de bord, ouvrez la première ligne dans Scalpel.",
        recording: "Ouvrir un enregistrement du journal, avec une image lente dedans",
    },
};

const safe = (text) => text.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
/** A step's words; *between stars*, the name of something in Scalpel's window. */
const step = (text) => safe(text).replace(/\*(.+?)\*/g, "<b>$1</b>");
const dots = `<span class="dots" aria-hidden="true"><i></i><i></i><i></i></span>`;
const bar = (name) => `<div class="bar">${dots}<b>${safe(name)}</b></div>`;

export function scalpel(root, { lang = "en" } = {}) {
    const t = strings[lang] ?? strings.en;
    const here = new URL(".", import.meta.url);
    root.classList.add("scalpel-section");
    root.innerHTML = `
<header class="words"><h2>${safe(t.title)}</h2><p>${safe(t.lead)}</p></header>
<div class="desk">
  <div class="path"><ol>${t.steps.map((words, i) => `<li><i aria-hidden="true">${i + 1}</i><span>${step(words)}</span></li>`).join("")}</ol><p class="said" aria-live="polite"></p></div>
  <div class="logbook window">${bar(t.app)}
    <div class="page">
      <p class="day">${safe(t.day)}</p>
      <ul>${t.entries.map(([at, who, what]) => `<li><time>${safe(at)}</time><p><b>${safe(who)}</b> ${safe(what)}</p></li>`).join("")}</ul>
      <button class="open" type="button">${safe(t.open)}</button>
    </div>
    <div class="photos window closed">${bar(t.photos)}<canvas width="600" height="500"></canvas><button class="close" type="button">${safe(t.close)}</button></div>
  </div>
  <div class="tool window"><iframe title="${safe(t.frame)}"></iframe>${dots}</div>
</div>
<div class="shore"><canvas aria-hidden="true"></canvas><div class="notes"><button class="recording" type="button">${safe(t.recording)}</button><p>${safe(t.invented)}</p></div></div>`;

    const $ = (selector) => root.querySelector(selector);
    const frame = $("iframe"), tool = $(".tool"), logbook = $(".logbook"), photos = $(".photos"), shore = $(".shore");
    const still = matchMedia("(prefers-reduced-motion:reduce)");
    const machine = () => frame.contentWindow?.machine;
    const inside = (selector) => frame.contentDocument?.querySelector(selector);

    // ---- The logbook: its photos are a window that Scalpel sees open and close. ----
    const pictures = paint(photos.querySelector("canvas"), () => { stale = true; });
    const isOpen = () => !/closed|sinks/.test(photos.className);
    let sinking = 0;
    const show = (open) => {
        if (!open) ghost = reflection(photos).canvas;
        clearTimeout(sinking);
        photos.classList.toggle("sinks", !open);
        if (open) photos.classList.remove("closed");
        else sinking = setTimeout(() => { photos.classList.replace("sinks", "closed"); stale = true; }, still.matches ? 0 : 300);
        $(".open").disabled = open;
        if (open) { machine()?.openPhotos(); pictures(); } else machine()?.closePhotos();
        const [x, , width] = placeOf(photos);
        pond?.ring(x + width / 2, 18, flow, open ? 0.5 : 0.9);
        touch();
        stale = true;
        follow();
        $(open ? ".close" : ".open").focus({ preventScroll: true });
    };
    $(".open").addEventListener("click", () => show(true));
    $(".close").addEventListener("click", () => show(false));

    // ---- The recording: the key Scalpel gives it, pressed in its window. ----
    $(".recording").addEventListener("click", () => {
        const page = frame.contentWindow;
        page?.document.dispatchEvent(new page.KeyboardEvent("keydown", { key: "o", bubbles: true }));
        frame.focus({ preventScroll: true });
        tool.scrollIntoView({ block: "nearest", behavior: still.matches ? "auto" : "smooth" });
    });

    // ---- The path: where the visitor is, read from Scalpel's own window. ----
    const items = [...root.querySelectorAll(".path li")];
    let at = -1, before = 0, away = false;
    const follow = () => {
        const app = machine()?.logbook, was = [at, away];
        let now = Math.max(at, 0);
        away = !!app && !!inside('[data-key="p"]') && !!inside('[data-key="o"]');   // (the list of what runs: one step back from the logbook)
        if (app && inside('[data-key="g"]')) {
            if (!inside('[data-key="u"]')) { now = 0; before = app.kept; }
            else if (app.seen > before) now = inside('[data-id^="r:main/"]') ? 4 : 3;   // (Scalpel has measured since the photos closed)
            else now = app.photos || app.kept > before ? 2 : 1;
        }
        if (now === was[0] && away === was[1]) return;
        at = now;
        items.forEach((item, i) => { item.className = i < at ? "done" : i === at ? "now" : ""; if (i === at) item.setAttribute("aria-current", "step"); else item.removeAttribute("aria-current"); });
        $(".path").classList.toggle("away", away);
        $(".said").textContent = away ? t.away : at === 4 ? t.found : "";
        // What to open is at the bottom of Scalpel's page: it goes there by itself, once the fall has been seen.
        if (at === 3 && was[0] !== 4) reveal("[data-id]", 1600);
        if (at === 4) reveal('[data-id^="r:main"]', 150);
    };
    /** Scalpel's page moves until the last `selector` is in view, in `wait` ms, unless the visitor takes it in hand before. */
    let moving = 0;
    const reveal = (selector, wait) => {
        clearTimeout(moving);
        moving = setTimeout(() => {
            const last = [...frame.contentDocument.querySelectorAll(selector)].at(-1), view = inside("main");
            const under = last ? last.getBoundingClientRect().bottom + 16 - view.getBoundingClientRect().bottom : 0;
            if (under > 0) view.scrollBy({ top: under, behavior: still.matches ? "auto" : "smooth" });
        }, wait);
    };

    // ---- The water: the windows upside down, as they are now. It keeps the photos that were closed, a little more each time. ----
    const pond = water(shore.querySelector("canvas"));
    let ghost = null;
    let stale = true, painted = 0;
    /** A window's place on the shore: its left edge, its foot under the water's edge, its width. */
    const placeOf = (element) => {
        const s = shore.getBoundingClientRect(), r = element.getBoundingClientRect();
        return [r.left - s.left, r.bottom - s.top, r.width];
    };
    /** A window's picture, and its place. */
    const reflection = (element) => {
        const canvas = document.createElement("canvas"), tall = shore.offsetHeight;
        print(element, canvas, pond?.q ?? 0.5, tall);
        if (element === tool && frame.contentDocument?.body) {
            const page = document.createElement("canvas");
            print(frame.contentDocument.body, page, pond?.q ?? 0.5, tall);
            canvas.getContext("2d").setTransform(1, 0, 0, 1, 0, 0);
            canvas.getContext("2d").drawImage(page, 0, canvas.height - page.height);
        }
        return { canvas, place: placeOf(element) };
    };
    const mirror = ({ canvas, place: [left, foot, width] }, light) => {
        const { map, q } = pond;
        if (foot < -20) return;                        // (on a phone, a window that does not stand on the water)
        const height = canvas.height / (canvas.width / width);
        map.setTransform(q, 0, 0, -q, left * q, (foot + height) * q);
        map.globalAlpha = light;
        map.drawImage(canvas, 0, 0, width, height);
        map.setTransform(q, 0, 0, q, 0, 0);
        map.globalAlpha = light * 0.35;
        map.fillStyle = "#fff";
        map.fillRect(left, foot, width, 1.4);          // (the edge of the water shines)
        map.globalAlpha = 1;
    };
    const paintMap = () => {
        const { map } = pond;
        map.setTransform(1, 0, 0, 1, 0, 0);
        map.clearRect(0, 0, map.canvas.width, map.canvas.height);
        mirror(reflection(tool), 1);
        mirror(reflection(logbook), 1);
        if (isOpen()) mirror(reflection(photos), 1);
        else if (ghost) mirror({ canvas: ghost, place: placeOf(photos) }, Math.min(0.9, 0.58 + 0.12 * (machine()?.logbook.kept ?? 1)));
    };

    // ---- It works only while it is looked at, and the water comes to rest when nothing has been touched for ten seconds. ----
    let near = false, held = false, wet = false, on = false, turn = 0, watch = 0, last = 0;
    let flow = 40, touched = 0;                        // (the water's own time, in seconds; the last touch, in ms)
    const picture = (now) => {
        turn = 0;
        const pace = still.matches ? 0 : Math.max(0, Math.min(1, (touched + 10000 - now) / 3000));
        if (pace && wet) turn = requestAnimationFrame(picture);
        if (now - last < 30) return;                   // (thirty pictures a second are enough for calm water)
        flow += Math.min(now - last, 100) / 1000 * pace;
        last = now;
        const fresh = stale && now - painted > 400;
        if (fresh) { stale = false; painted = now; paintMap(); }
        pond.draw(flow, fresh);
    };
    const draw = () => { if (pond && on && wet && !turn) turn = requestAnimationFrame(picture); };
    const touch = () => { touched = performance.now(); if (!still.matches) draw(); };
    const work = () => {
        on = near && !held && !document.hidden;
        if (near && !frame.src) frame.src = new URL(`window/?lang=${lang}`, here);
        frame.contentWindow?.hold?.(!on);
        clearInterval(watch);
        cancelAnimationFrame(turn);
        turn = 0;
        if (!on) return;
        watch = setInterval(() => { follow(); if (stale) draw(); }, 400);
        touch();
    };
    const touches = ["pointermove", "pointerdown", "wheel", "touchmove", "keydown", "scroll"];
    for (const type of touches) addEventListener(type, touch, { capture: true, passive: true });
    frame.addEventListener("load", () => {
        const page = frame.contentDocument;
        if (!page?.body) return;
        if (isOpen()) machine()?.openPhotos();         // (they were opened before Scalpel was there)
        page.addEventListener("scroll", () => { stale = true; }, { capture: true, passive: true });
        for (const type of touches) page.addEventListener(type, touch, { capture: true, passive: true });
        for (const type of ["wheel", "touchstart", "pointerdown", "keydown"]) page.addEventListener(type, () => clearTimeout(moving), { capture: true, passive: true });
        // A new mark is a new start: what was left behind before it does not count.
        const marks = (e) => { if (e.type === "keydown" ? e.key === "m" : e.target.closest?.('[data-key="m"]')) before = machine().logbook.kept; };
        page.addEventListener("click", marks, true);
        page.addEventListener("keydown", marks, true);
        new MutationObserver(() => { stale = true; tool.dataset.theme = page.documentElement.dataset.theme ?? "dark"; }).observe(page.documentElement, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ["class", "data-theme"] });
        work();
    });
    new ResizeObserver(() => { pond?.size(shore.offsetWidth, shore.offsetHeight); stale = true; painted = 0; }).observe(shore);
    new IntersectionObserver(([entry]) => { near = entry.isIntersecting; work(); }, { rootMargin: "300px" }).observe(root);
    new IntersectionObserver(([entry]) => { wet = entry.isIntersecting; draw(); }).observe(shore);
    document.addEventListener("visibilitychange", work);
    follow();
    return { pause() { held = true; work(); }, resume() { held = false; work(); } };
}
