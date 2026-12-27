// The blocks of code, once drawn (shell/bloc.fletx): copy, unfold, one file or another. data-do says what a button does. What
// few readers ask for comes when they do: the reader's hand on the code of a lesson (parts/edit.js) once its window is seen,
// the folder to take away (parts/take.js) at the click.
{
    const { parts, froglet, ribbit } = Object.fromEntries(["parts", "froglet", "ribbit"].map((name) => [name, document.currentScript.dataset[name] && new URL(document.currentScript.dataset[name], document.baseURI).href]));
    const failed = (problem) => console.error("A part of the page could not be loaded.", problem);

    /** Puts a text in the clipboard. Where the browser does not lend it, on an address without https, the old way works. */
    const copy = async (text) => {
        if (navigator.clipboard) return navigator.clipboard.writeText(text);
        const field = document.createElement("textarea");
        field.value = text;
        field.setAttribute("readonly", "");
        field.style.cssText = "position:fixed;top:0;opacity:0";
        document.body.append(field);
        field.select();
        const done = document.execCommand("copy");
        field.remove();
        if (!done) throw new Error("the text could not be copied");
    };
    /** What a block gives: the commands without their answer, the file that is shown, a change as it is afterwards. */
    const textOf = (button) => {
        const block = button.closest("li, .does") ?? button.closest(".block");
        if (block.matches(".runs, .asks, .does")) return [...block.querySelectorAll("i")].map((line) => line.textContent).join("\n");
        const code = block.querySelector(".pane:not([hidden]) code") ?? block.querySelector("pre code");
        return [...code.querySelectorAll(".l:not(.out)")].map((line) => line.textContent).join("");
    };
    const waiting = new WeakMap();
    /** A button says for a moment what it has done. */
    const answer = (button, text) => {
        const first = waiting.get(button)?.first ?? button.textContent;
        clearTimeout(waiting.get(button)?.timer);
        button.textContent = text;
        waiting.set(button, { first, timer: setTimeout(() => { button.textContent = first; waiting.delete(button); }, 1600) });
    };
    const unfold = (button, box, name) => {
        button.dataset.first ??= button.textContent;
        const open = !box.classList.toggle(name);
        button.setAttribute("aria-expanded", String(open));
        button.textContent = open ? says.less : button.dataset.first;
    };
    /** One file of a lesson comes in front, and its tab. */
    const show = (tab) => {
        const tabs = [...tab.parentElement.querySelectorAll('[role="tab"]')], panes = tab.closest(".block").querySelectorAll(".pane");
        tabs.forEach((one, at) => {
            one.setAttribute("aria-selected", String(one === tab));
            one.tabIndex = one === tab ? 0 : -1;
            panes[at].hidden = one !== tab;
        });
        tab.closest(".block").dispatchEvent(new Event("shown"));
    };
    /** The windows of the side that one sees are there; those of the other one wait (shell/blocks.mjs). */
    const wake = () => { for (const later of document.querySelectorAll(".window-page > template")) if (later.parentElement.getClientRects().length) later.replaceWith(later.content); };
    wake();
    /** The other side of the applications, on this page and on the next ones. Its block is the neighbour of this one, and comes at
     *  the same place under the eyes. */
    const written = (button) => {
        if (button.getAttribute("aria-pressed") === "true") return;
        const root = document.documentElement, block = button.closest("[data-written]"), before = block.getBoundingClientRect().top;
        const twin = button.value === "html" ? block.nextElementSibling : block.previousElementSibling;
        if (button.value === "html") root.dataset.written = "html";
        else delete root.dataset.written;
        try { localStorage.setItem("lilyframe-written", button.value); } catch { /* the choice holds for this page */ }
        wake();
        twin.querySelector('.sides [aria-pressed="true"]').focus({ preventScroll: true });
        scrollBy({ top: twin.getBoundingClientRect().top - before, behavior: "instant" });
    };
    // A lesson whose window follows its code. One that shows what a compiler made of it is only read.
    const CHANGES = ".with-window:not([data-fixed])";
    const hand = (lesson) => import(`${parts}edit.js`).then((program) => program.hold(lesson, says, froglet, ribbit));

    const DO = {
        copy: (button) => copy(textOf(button)).then(() => answer(button, says.copied)).catch(failed),
        unfold: (button) => unfold(button, button.closest(".block"), "folded"),
        // One way: the whole file then lies under the reader's hand.
        whole: (button) => {
            const pane = button.closest(".pane"), lesson = button.closest(".lesson");
            if (lesson.matches(CHANGES)) return hand(lesson).then((held) => held.open(held.files.find((file) => file.pane === pane))).catch(failed);
            pane.classList.remove("folds");
            button.remove();
        },
        show,
        written,
        ribbit: (button) => hand(button.closest(".lesson")).then((held) => held.large()).catch(failed),
        reset: (button) => hand(button.closest(".lesson")).then((held) => held.reset()).catch(failed),
        take: (button) => import(`${parts}take.js`).then((program) => program.take(button.closest(".folder"))).catch(failed),
    };
    document.addEventListener("click", (event) => {
        const button = event.target.closest("[data-do]");
        if (button) DO[button.dataset.do]?.(button);
    });
    document.addEventListener("keydown", (event) => {
        const tab = event.target.closest?.('[role="tab"]');
        const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
        if (!tab || !step) return;
        const tabs = [...tab.parentElement.querySelectorAll('[role="tab"]')];
        const next = tabs[(tabs.indexOf(tab) + step + tabs.length) % tabs.length];
        event.preventDefault();
        show(next);
        next.focus();
    });

    // ---- The width of a window, and the light of its page, where a lesson lets the reader change them.
    for (const box of document.querySelectorAll(".window-tools")) {
        const window = box.closest("[data-window]"), range = box.querySelector('[type="range"]'), lights = [...box.querySelectorAll('[type="radio"]')];
        if (range) {
            const output = box.querySelector("output");
            let chosen = false;
            const fit = () => {
                const room = window.clientWidth;
                range.max = room;
                if (!chosen) range.value = room;
                const now = Math.min(Number(range.value), room);
                window.style.setProperty("--wide", chosen ? `${now}px` : "100%");
                range.style.setProperty("--done", (now - 320) / Math.max(1, room - 320));
                output.textContent = says.pixels.replace("{name}", now.toLocaleString(document.documentElement.lang));
                range.parentElement.hidden = room < 420;
            };
            range.addEventListener("input", () => { chosen = true; fit(); });
            new ResizeObserver(fit).observe(window);
        }
        if (lights.length) {
            // Until the reader chooses, the page of the window has the light of this one.
            const root = document.documentElement;
            let chosen = "";
            const show = () => {
                const now = chosen || root.dataset.theme;
                for (const one of lights) one.checked = one.value === now;
                window.style.colorScheme = now;
                window.querySelector("iframe:last-of-type")?.contentWindow?.postMessage({ lesson: true, scheme: now }, "*");
            };
            // The page comes later than this script, and starts again when its code changes.
            window.addEventListener("load", show, true);
            box.addEventListener("change", (event) => { if (event.target.type === "radio") { chosen = event.target.value; show(); } });
            new MutationObserver(show).observe(root, { attributeFilter: ["data-theme"] });
            show();
        }
    }

    const seen = new IntersectionObserver((lessons) => {
        for (const { target, isIntersecting } of lessons) {
            if (!isIntersecting) continue;
            seen.unobserve(target);
            hand(target).catch(failed);
        }
    }, { rootMargin: "200px" });
    for (const lesson of document.querySelectorAll(CHANGES)) seen.observe(lesson);
}
