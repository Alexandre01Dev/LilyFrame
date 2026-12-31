// scalpel.js: the section about Scalpel, the tool that looks inside a running application.
//
// Scalpel's own window (window/) runs in this page. Beside it, the application it measures: a team's chat that does not exist. Open its
// photos, close them: Scalpel shows what they left behind, and so does the water, which keeps their reflection.
import { paint } from "./photos.js";
import { print } from "./print.js";
import { water } from "./water.js";
import { hear, rest } from "../design/rest/rest.js";

export const strings = {
    en: {
        title: "Where does the memory go?",
        lead: "Scalpel looks inside an application while it runs, on a Mac. It shows what takes memory, and which part of the application it comes from. Mark a moment, go on using the application, and you see what has changed since.",
        invented: "The application and all its figures are invented for this demonstration.",
        app: "Team Chat", day: "Today", frame: "Scalpel, measuring the chat",
        entries: [["10:32", "Lily", "Who takes the last share?"], ["10:33", "Mint", "Too late. Sorry."], ["10:40", "Moss", "The photos are in the album!"]],
        open: "Open the photos", close: "Close the photos", photos: "Photos",
        steps: ["Open the first line in Scalpel. It is this chat.", "Press Mark. Scalpel remembers this moment.", "Open the photos. The memory goes up.", "Close them. It comes down, but not all the way.", "Open main, at the bottom of Scalpel. What stayed is there."],
        found: "That is a leak: main still holds the pictures of a window that is closed.",
        recording: "Open a recording of the chat, with one slow picture in it",
    },
    fr: {
        title: "Où passe la mémoire\u00a0?",
        lead: "Scalpel regarde dans une application pendant qu’elle tourne, sur un Mac. Il montre ce qui pèse, et de quelle partie de l’application cela vient. Posez un repère, continuez à vous servir de l’application, et vous voyez ce qui a changé depuis.",
        invented: "L’application et tous ses chiffres sont inventés pour cette démonstration.",
        app: "Team Chat", day: "Aujourd’hui", frame: "Scalpel mesure la messagerie",
        entries: [["10 h 32", "Lily", "Qui prend la dernière part ?"], ["10 h 33", "Mint", "Trop tard. Désolé."], ["10 h 40", "Moss", "Les photos sont dans l’album !"]],
        open: "Ouvrir les photos", close: "Fermer les photos", photos: "Photos",
        steps: ["Ouvrez la première ligne dans Scalpel. C’est cette messagerie.", "Appuyez sur Repère. Scalpel retient ce moment.", "Ouvrez les photos. La mémoire monte.", "Fermez-les. Elle redescend, mais pas jusqu’en bas.", "Ouvrez main, en bas de Scalpel. Ce qui est resté est là."],
        found: "C’est une fuite : main garde les images d’une fenêtre fermée.",
        recording: "Ouvrir un enregistrement de la messagerie, avec une image lente dedans",
    },
};

const safe = (text) => text.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const bar = (name = "") => `<div class="bar"><span class="dots" aria-hidden="true"><i></i><i></i><i></i></span><b>${safe(name)}</b></div>`;

export function scalpel(root, { lang = "en" } = {}) {
    const t = strings[lang] ?? strings.en;
    const here = new URL(".", import.meta.url);
    root.classList.add("scalpel-section");
    const title = document.querySelector("h1") ? "h2" : "h1"; // (alone on its page, it is the title of the page)
    root.innerHTML = `
<header class="words"><${title}>${safe(t.title)}</${title}><p>${safe(t.lead)}</p></header>
<div class="desk">
  <div class="path"><ol>${t.steps.map((step, i) => `<li><i aria-hidden="true">${i + 1}</i><span>${safe(step)}</span></li>`).join("")}</ol><p class="found" aria-live="polite"></p></div>
  <div class="chat window">${bar(t.app)}
    <div class="page">
      <p class="day">${safe(t.day)}</p>
      <ul>${t.entries.map(([at, who, what]) => `<li><time>${safe(at)}</time><p><b>${safe(who)}</b> ${safe(what)}</p></li>`).join("")}</ul>
      <button class="open" type="button">${safe(t.open)}</button>
    </div>
    <div class="photos window closed">${bar(t.photos)}<canvas width="600" height="500"></canvas><button class="close" type="button">${safe(t.close)}</button></div>
  </div>
  <div class="tool window">${bar()}<iframe title="${safe(t.frame)}"></iframe></div>
</div>
<div class="shore"><canvas aria-hidden="true"></canvas><div class="notes"><button class="recording" type="button">${safe(t.recording)}</button><p>${safe(t.invented)}</p></div></div>`;

    const $ = (selector) => root.querySelector(selector);
    const frame = $("iframe"), tool = $(".tool"), chat = $(".chat"), photos = $(".photos"), shore = $(".shore");
    const still = matchMedia("(prefers-reduced-motion:reduce)");
    const machine = () => frame.contentWindow?.machine;
    const inside = (selector) => frame.contentDocument?.querySelector(selector);

    // ---- The chat: its photos are a window that Scalpel sees open and close. ----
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
        pond?.ring(x + width / 2, 18, seconds(), open ? 0.5 : 0.9);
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
    let at = -1, before = 0;
    const follow = () => {
        const app = machine()?.chat;
        let now = Math.max(at, 0);
        if (app && inside('[data-key="p"]')) now = 0;
        else if (app && inside('[data-key="g"]')) {
            if (!inside('[data-key="u"]')) { now = 1; before = app.kept; }
            else if (app.seen > before) now = inside('[data-id^="r:main/"]') ? 5 : 4;   // (Scalpel has measured since the photos closed)
            else now = app.photos || app.kept > before ? 3 : 2;
        }
        if (now === at) return;
        at = now;
        items.forEach((item, i) => { item.className = i < at ? "done" : i === at ? "now" : ""; if (i === at) item.setAttribute("aria-current", "step"); else item.removeAttribute("aria-current"); });
        $(".found").textContent = at === 5 ? t.found : "";
    };

    // ---- The water: the windows upside down, as they are now. It keeps the photos that were closed, a little more each time. ----
    const pond = water(shore.querySelector("canvas"));
    let born = performance.now(); const seconds = () => (performance.now() - born) / 1000;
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
        mirror(reflection(chat), 1);
        if (isOpen()) mirror(reflection(photos), 1);
        else if (ghost) mirror({ canvas: ghost, place: placeOf(photos) }, Math.min(0.9, 0.58 + 0.12 * (machine()?.chat.kept ?? 1)));
    };

    // ---- It works only while it is looked at. ----
    let near = false, held = false, turn = 0, watch = 0, pace = 0;
    const picture = (now) => {
        turn = 0;
        if (!still.matches) pace = setTimeout(() => { turn = requestAnimationFrame(picture); }, 26);   // (thirty pictures a second are enough for calm water)
        const fresh = stale && now - painted > 400;
        if (fresh) { stale = false; painted = now; paintMap(); }
        pond.draw(still.matches ? 40 : seconds(), fresh);
    };
    const work = () => {
        const on = near && !held && !away && !document.hidden;
        if (near && !frame.src) frame.src = new URL(`window/?lang=${lang}`, here);
        frame.contentWindow?.hold?.(!on);
        clearInterval(watch);
        cancelAnimationFrame(turn);
        clearTimeout(pace);
        turn = 0;
        if (!on) return;
        watch = setInterval(() => { follow(); if (still.matches && pond && stale) requestAnimationFrame(picture); }, 400);
        if (pond) turn = requestAnimationFrame(picture);
    };
    frame.addEventListener("load", () => {
        const page = frame.contentDocument;
        if (!page?.body) return;
        hear(frame.contentWindow);                     // (whoever uses Scalpel is there)
        if (isOpen()) machine()?.openPhotos();         // (they were opened before Scalpel was there)
        page.addEventListener("scroll", () => { stale = true; }, { capture: true, passive: true });
        // A new mark is a new start: what was left behind before it does not count.
        const marks = (e) => { if (e.type === "keydown" ? e.key === "m" : e.target.closest?.('[data-key="m"]')) before = machine().chat.kept; };
        page.addEventListener("click", marks, true);
        page.addEventListener("keydown", marks, true);
        new MutationObserver(() => { stale = true; tool.dataset.theme = page.documentElement.dataset.theme ?? "dark"; }).observe(page.documentElement, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ["class", "data-theme"] });
        work();
    });
    new ResizeObserver(() => { pond?.size(shore.offsetWidth, shore.offsetHeight); stale = true; painted = 0; }).observe(shore);
    new IntersectionObserver(([entry]) => { near = entry.isIntersecting; work(); }, { rootMargin: "300px" }).observe(root);
    document.addEventListener("visibilitychange", work);
    let away = false, left = 0;                        // (nobody there: the water stands still, and the chat too; later they go on from there)
    rest((v) => { away = v; if (v) left = performance.now(); else born += performance.now() - left; work(); });
    follow();
    return { pause() { held = true; work(); }, resume() { held = false; work(); } };
}
