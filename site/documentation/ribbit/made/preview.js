// The page of the reader's files, drawn in an element. The next page is made apart, out of sight, and takes the place of the
// one on screen once it runs: while the code has a mistake, the last page that worked stays. A change of a style sheet alone
// goes in the page that runs, which does not start again.
//
//   import { Preview } from "./preview.js";
//   const view = new Preview(element, { onShown() {}, onWrong({ file, line, column, message }) {} });
//   view.draw(runner(answer, files));     // maker.js; element has a size of its own, and position: relative
//
// The page runs in a frame that is alone (sandbox): it reaches nothing of this site. A loop that never ends is stopped in the
// page itself (guard.js); a page that stops answering for another reason is taken away.

/** A page that has not started after this time is asked whether it is there. */
const PATIENCE = 4000;
const WORDS = {
    en: { title: "What the code draws", loop: "This loop turned for more than a second, so it was stopped. Does it end?", stuck: "The page does not answer: is there a loop that never ends?" },
    fr: { title: "Ce que le code dessine", loop: "Cette boucle a tourné plus d’une seconde, elle a été arrêtée. A-t-elle une fin\u00a0?", stuck: "La page ne répond pas\u00a0: y a-t-il une boucle sans fin\u00a0?" },
};

export class Preview {
    /**
     * What it calls, all of it optional:
     *   onShown()          the page on screen is the code as it is written
     *   onNothing()        the program is right, and draws and prints nothing
     *   onWrong(problem)   the code failed: { file, line, column, length, message, code, severity }, with no file when nobody
     *                      knows where
     *   onOpen(name)       a link to another page of the folder
     *   onEscape()         Escape, in the page
     * scheme: "light" or "dark", what the page takes for the reader's choice; without it, the choice of the system.
     */
    constructor(stage, { locale = document.documentElement.lang, scheme = "", ...calls } = {}) {
        this.stage = stage;
        this.calls = calls;
        this.words = WORDS[/^fr/i.test(locale) ? "fr" : "en"];
        this.scheme = scheme;
        this.made = null; // the page that was asked for last
        this.now = null; // what is on screen: { frame, made, wrong }
        this.next = null; // what is starting
        this.hear = (event) => this.heard(event);
        addEventListener("message", this.hear);
    }

    draw(made) {
        const { now } = this, names = Object.keys(made.sheets);
        const alike = now && !now.wrong && made.bare === now.made.bare && names.join("\n") === Object.keys(now.made.sheets).join("\n");
        this.made = made;
        if (!alike) return this.start(made);
        this.drop(this.next);
        this.next = null;
        for (const name of names) if (made.sheets[name] !== now.made.sheets[name]) this.tell(now, "sheet", { name, text: made.sheets[name] });
        now.made = made;
        this.said(now);
    }

    /** The page from its beginning, as if one opened it. */
    again() { if (this.made) this.start(this.made, { goesOn: false }); }

    /** Stops the page, and takes it away. */
    clear() {
        this.drop(this.next);
        this.drop(this.now);
        this.next = this.now = this.made = null;
    }
    close() { this.clear(); removeEventListener("message", this.hear); }

    setScheme(scheme) {
        this.scheme = scheme;
        for (const one of [this.now, this.next]) if (one) one.frame.style.colorScheme = scheme || "light dark";
    }

    /** goesOn: with what the reader wrote in the last page; back: the page that worked, once more, while the code does not. */
    start(made, { goesOn = true, back = false } = {}) {
        this.drop(this.next);
        const frame = document.createElement("iframe");
        frame.setAttribute("sandbox", "allow-scripts allow-forms allow-modals");
        frame.title = made.title && made.title !== "main" ? `${this.words.title} (${made.title})` : this.words.title;
        // Out of sight, and out of reach of the keyboard: a page that asks for the focus does not take it from who is typing.
        frame.inert = true;
        frame.style.cssText = `position:absolute;inset:0;width:100%;height:100%;border:0;opacity:0;pointer-events:none;background:${made.prints ? "#101114" : "#fff"};color-scheme:${this.scheme || "light dark"}`;
        const one = this.next = { frame, made, goesOn, back, wrong: false, had: document.activeElement };
        frame.srcdoc = made.html;
        this.stage.append(frame);
        one.clock = setTimeout(() => this.late(one), PATIENCE);
    }

    /** The page is slow: it waits for a picture, and can be shown, or it is in a loop that never ends. */
    late(one) {
        one.asked = () => this.show(one);
        this.tell(one, "asks");
        one.clock = setTimeout(async () => {
            this.drop(one);
            if (this.next === one) this.next = null;
            if (one.back) return;
            this.calls.onWrong?.({ file: "", line: 1, column: 1, length: 0, message: this.words.stuck, code: "", severity: "error" });
            // The page on screen may be in the same process, and stuck with it: once both are gone, it starts again.
            const { now } = this;
            if (!now || await this.ask(now, 400) || this.now !== now) return;
            this.drop(now);
            this.now = null;
            if (!this.next) setTimeout(() => { if (!this.now && !this.next && this.made === one.made) this.start(now.made, { back: true }); }, 300);
        }, 800);
    }

    drop(one) {
        if (!one) return;
        clearTimeout(one.clock);
        one.frame.remove();
    }

    tell(one, ribbit, what = {}) { one.frame.contentWindow?.postMessage({ ribbit, ...what }, "*"); }

    heard({ data, source }) {
        const one = data?.ribbit && [this.next, this.now].find((one) => one?.frame.contentWindow === source);
        if (!one) return;
        if (data.ribbit === "was") one.asked?.(data);
        if (data.ribbit === "ready") {
            one.empty = data.empty;
            if (one === this.next) this.show(one); else this.said(one);
        }
        if (data.ribbit === "wrong") {
            const { file = "", line, column, message = "", code = "" } = data;
            // The page that was on screen stays there. The first page of all has nothing behind it: it is shown as it is.
            if (one === this.next && this.now) {
                this.drop(one);
                this.next = null;
            } else one.wrong = true;
            this.calls.onWrong?.({ file, line: line || 1, column: column || 1, length: 0, message: code === "Loop" ? this.words.loop : message, code, severity: "error" });
        }
        if (one !== this.now) return;
        if (data.ribbit === "open" && data.page) this.calls.onOpen?.(data.page);
        if (data.ribbit === "open" && data.link) open(data.link, "_blank", "noopener");
        if (data.ribbit === "escape") this.calls.onEscape?.();
    }

    /** What is written in the fields of a page and where it is; null when it does not answer. */
    ask(one, patience = 120) {
        return new Promise((done) => {
            const clock = setTimeout(() => done(null), patience);
            one.asked = (answer) => { clearTimeout(clock); one.asked = null; done(answer); };
            this.tell(one, "asks");
        });
    }

    async show(one) {
        clearTimeout(one.clock);
        one.asked = null;
        const old = this.now, { frame } = one;
        if (old && one.goesOn && !old.wrong) {
            const was = await this.ask(old);
            // Another change came meanwhile.
            if (this.next !== one) return;
            if (was) this.tell(one, "takes", { count: was.count, fields: was.fields, at: was.at });
        }
        this.now = one;
        this.next = null;
        const { activeElement } = document;
        frame.inert = false;
        frame.style.opacity = 1;
        frame.style.pointerEvents = "";
        if (activeElement === frame) one.had?.focus?.({ preventScroll: true });
        else if (old && activeElement === old.frame) frame.focus();
        this.drop(old);
        this.said(one);
    }

    /** A page is on screen, and works. */
    said(one) {
        if (one.wrong || one.back) return;
        if (one.empty) this.calls.onNothing?.(); else this.calls.onShown?.();
    }
}
