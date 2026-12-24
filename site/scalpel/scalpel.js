// scalpel.js: the section about Scalpel, the tool that looks inside a running application.
//
// On the right, Scalpel's own window (window/), running in this page. On the left, the application it measures: a
// logbook that does not exist. Open its photos, close them, and Scalpel shows what they left behind.
import { photos } from "./photos.js";

export const strings = {
    en: {
        title: "Where does the memory go?",
        lead: "Scalpel looks inside an application while it runs, on a Mac. It shows what weighs, and which part of the application it comes from. Mark a moment, go on using the application, and you see what has changed since.",
        invented: "The application and all its figures are invented for this demonstration.",
        app: "Reed Logbook", day: "Saturday 19 December", tool: "Scalpel",
        entries: [["9:10", "Basile", "Second coat on the hull. Dry on Monday."], ["10:40", "Inès", "New ropes on board, 24 metres."], ["11:25", "Nour", "Photos of the day."]],
        open: "Open the photos", close: "Close the photos", photos: "Photos",
        steps: [
            "In Scalpel, open the first line: it is this logbook.",
            "Press Mark, so that Scalpel remembers this moment.",
            "Open the photos, and watch the memory go up.",
            "Now close them.",
            "Their window is gone, and part of their memory is not. Open the line main.",
        ],
        recording: "Look at a recording of the slow picture",
        frame: "Scalpel, measuring the logbook",
    },
    fr: {
        title: "Où passe la mémoire ?",
        lead: "Scalpel regarde dans une application pendant qu’elle tourne, sur un Mac. Il montre ce qui pèse, et de quelle partie de l’application cela vient. Marquez un moment, continuez à vous servir de l’application, et vous voyez ce qui a changé depuis.",
        invented: "L’application et tous ses chiffres sont inventés pour cette démonstration.",
        app: "Reed Logbook", day: "Samedi 19 décembre", tool: "Scalpel",
        entries: [["9 h 10", "Basile", "Deuxième couche sur la coque. Sèche lundi."], ["10 h 40", "Inès", "Cordages neufs à bord, 24 mètres."], ["11 h 25", "Nour", "Photos du jour."]],
        open: "Ouvrir les photos", close: "Fermer les photos", photos: "Photos",
        steps: [
            "Dans Scalpel, ouvrez la première ligne : c’est ce journal de bord.",
            "Appuyez sur Marquer : Scalpel retient ce moment.",
            "Ouvrez les photos, et regardez la mémoire monter.",
            "Fermez-les maintenant.",
            "Leur fenêtre n’est plus là, une partie de leur mémoire si. Ouvrez la ligne main.",
        ],
        recording: "Voir un enregistrement de l’image lente",
        frame: "Scalpel mesure le journal de bord",
    },
};

const escape = (text) => text.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const dots = '<span class="dots" aria-hidden="true"><i></i><i></i><i></i></span>';

export function scalpel(root, { lang = "en" } = {}) {
    const t = strings[lang] ?? strings.en;
    const here = new URL(".", import.meta.url);
    root.classList.add("scalpel-section");
    root.innerHTML = `
<header class="words"><h2>${escape(t.title)}</h2><p>${escape(t.lead)}</p></header>
<div class="desk">
  <div class="side">
    <div class="logbook">
      <div class="bar">${dots}<b>${escape(t.app)}</b></div>
      <div class="pages">
        <p class="day">${escape(t.day)}</p>
        <ol>${t.entries.map(([at, who, what]) => `<li><time>${escape(at)}</time><p><b>${escape(who)}</b> ${escape(what)}</p></li>`).join("")}</ol>
        <button class="open" type="button">${escape(t.open)}</button>
      </div>
      <div class="photos" hidden>
        <div class="bar">${dots}<b>${escape(t.photos)}</b></div>
        <canvas width="600" height="520"></canvas>
        <button class="close" type="button">${escape(t.close)}</button>
      </div>
    </div>
    <p class="step" aria-live="polite"></p>
  </div>
  <div class="tool"><div class="bar">${dots}<b>${escape(t.tool)}</b></div><iframe title="${escape(t.frame)}"></iframe></div>
</div>
<p class="invented">${escape(t.invented)}</p>`;

    const $ = (selector) => root.querySelector(selector);
    const frame = $("iframe"), step = $(".step"), gallery = $(".photos");

    // ---- The logbook: its photos are a window that Scalpel sees open and close. ----
    const machine = () => frame.contentWindow?.machine;
    const show = (open) => {
        gallery.hidden = !open;
        $(".open").disabled = open;
        if (open) { machine()?.openPhotos(); photos($("canvas")); } else machine()?.closePhotos();
        follow();
    };
    $(".open").addEventListener("click", () => { show(true); $(".close").focus({ preventScroll: true }); });
    $(".close").addEventListener("click", () => { show(false); $(".open").focus({ preventScroll: true }); });

    // ---- The next thing to do, read from Scalpel's own window. ----
    const has = (key) => frame.contentDocument?.querySelector(`[data-key="${key}"]`);
    let marked = 0;
    const follow = () => {
        const logbook = machine()?.logbook;
        if (!logbook) return;
        const measuring = has("m"), mark = has("u");
        if (!mark) marked = logbook.kept;
        const at = !measuring && !mark ? 0 : !mark ? 1 : !gallery.hidden ? 3 : logbook.kept > marked ? 4 : 2;
        if (step.textContent !== t.steps[at]) step.textContent = t.steps[at];
    };

    // ---- It works only while it is looked at. ----
    let near = false, held = false, timer = 0;
    const work = () => {
        const on = near && !held && !document.hidden;
        if (near && !frame.src) frame.src = new URL(`window/?lang=${lang}`, here);
        frame.contentWindow?.hold?.(!on);
        clearInterval(timer);
        if (on) timer = setInterval(follow, 400);
    };
    frame.addEventListener("load", work);
    new IntersectionObserver(([entry]) => { near = entry.isIntersecting; work(); }, { rootMargin: "300px" }).observe(root);
    document.addEventListener("visibilitychange", work);
    step.textContent = t.steps[0];
    return { pause() { held = true; work(); }, resume() { held = false; work(); } };
}
