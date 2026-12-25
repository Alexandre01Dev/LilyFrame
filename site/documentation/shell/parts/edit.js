// The reader's hand on the code of a lesson, and the window that follows it. web/bloc.js loads this when the window comes into
// view. A field lies over the colours of each file (web/site.css, .hand): the letters one sees are those of the painted lines,
// the caret and the selection are the field's own, so that keyboard, mouse, touch and screen reader have what they know. The
// files of a program in Froglet go through its compiler first (froglet.js); what it refuses is said under them, and the window
// keeps the last page that was right.
import { inLines, typeOf } from "./paint.js";
import { Folder, whole } from "./window.js";

const held = new WeakMap();
/** The hand of a lesson, made once. says are the words of the page (shell/frame.fletx, Says), and froglet the folder of the
 *  compiler, "" for a site that is built without it. */
export function hold(lesson, says, froglet) {
    if (!held.has(lesson)) held.set(lesson, new Hand(lesson, says, froglet));
    return held.get(lesson);
}
/** The words of a compiler as they go in a page: what stands between two \` is code. */
const inWords = (text) => text.split("`").map((part, at) => {
    if (at % 2 === 0) return part;
    const code = document.createElement("code");
    code.textContent = part;
    return code;
});

class Hand {
    constructor(lesson, says, froglet) {
        this.lesson = lesson;
        this.says = says;
        // The folder that frog makes of an application in Froglet; "" when the window shows the files themselves.
        this.made = lesson.dataset.made ?? "";
        this.froglet = froglet;
        this.window = lesson.querySelector("[data-window]");
        this.frame = this.window.querySelector("iframe");
        this.page = this.frame.parentElement.dataset.page;
        this.start = { html: this.frame.srcdoc, title: this.frame.title, light: this.window.style.getPropertyValue("--light") };
        this.again = lesson.querySelector('[data-do="reset"]');
        this.files = [...lesson.querySelectorAll("pre[data-file]")].map((pre) => {
            const code = pre.querySelector("code"), text = code.textContent;
            const marked = [...code.querySelectorAll(".l.marked")].map((line) => Number(line.dataset.n));
            return { name: pre.dataset.file, pre, code, pane: pre.closest(".pane"), first: text, text, marked, folds: pre.closest(".pane").classList.contains("folds"), fixed: pre.dataset.fixed !== undefined };
        });
        // The pictures of the folder are in "What you have now", on the same page.
        this.name = lesson.querySelector(".head .where").textContent.replace(/\/$/, "");
        const side = lesson.dataset.written ? `[data-written="${lesson.dataset.written}"]` : "";
        this.others = [...document.querySelectorAll(`[data-folder="${this.name}"]${side} [data-base64]`)].map((one) => ({ name: one.dataset.name, data: one.dataset.base64 }));
        // What the window does not show yet.
        this.changed = new Set();
        this.turn = 0;
        this.tells = document.createElement("p");
        this.tells.className = "tells";
        this.tells.setAttribute("role", "status");
        this.tells.hidden = true;
        const block = lesson.querySelector(".files");
        block.insertBefore(this.tells, block.querySelector(".does"));
        for (const file of this.files) {
            if (file.folds) file.pre.addEventListener("click", (event) => this.open(file, event.target.closest?.(".l")));
            else this.put(file);
        }
        addEventListener("message", ({ data, source }) => {
            if (source !== this.frame.contentWindow || !data?.lesson) return;
            if (data.title && this.folder().named(this.page)) this.call(data.title);
            if (data.stopped) this.tell([data.stopped]);
        });
    }

    /** Puts the field over a file, unless a compiler has to read it. */
    put(file) {
        if (file.field || file.fixed) return;
        const field = document.createElement("textarea");
        // The last line break of a file makes no line that one sees.
        file.end = file.text.endsWith("\n") ? "\n" : "";
        field.value = file.text.slice(0, file.text.length - file.end.length);
        Object.assign(field, { rows: 1, cols: 1, wrap: "off", spellcheck: false, autocomplete: "off", autocapitalize: "off" });
        field.setAttribute("autocorrect", "off");
        field.setAttribute("aria-label", this.says.change.replace("{name}", file.name));
        field.addEventListener("input", () => this.change(file, field.value + file.end));
        field.addEventListener("keydown", (event) => {
            // Enter goes on at the same distance from the edge. Tab leaves the field, as everywhere.
            if (event.key !== "Enter" || event.isComposing || event.metaKey || event.ctrlKey || event.altKey) return;
            const line = field.value.slice(0, field.selectionStart).split("\n").at(-1);
            const indent = /^[ \t]*/.exec(line)[0] + (/[{([]\s*$/.test(line) ? (/\.(?:fletx?|moss)$/.test(file.name) ? "    " : "  ") : "");
            event.preventDefault();
            // The way that keeps the undo of the browser; the other one for a browser that has it no more.
            if (!document.execCommand("insertText", false, "\n" + indent)) {
                field.setRangeText("\n" + indent, field.selectionStart, field.selectionEnd, "end");
                field.dispatchEvent(new Event("input"));
            }
        });
        // The compiler comes when the hand is on a file that it has to read, and compiles it once as it is: the first change is then
        // as fast as the next ones.
        if (this.made && !file.name.endsWith(".css")) field.addEventListener("focus", () => { this.warm ??= this.compile().catch(() => { this.warm = null; }); });
        file.code.setAttribute("aria-hidden", "true");
        file.pre.removeAttribute("tabindex");
        file.pre.classList.add("hand");
        file.pre.append(field);
        file.field = field;
    }

    /** Shows the whole of a file that was folded, without moving what one looks at, and gives it to the reader, at a line. */
    open(file, line = null) {
        const at = line ?? file.code.querySelector(".marked");
        const before = at?.getBoundingClientRect().top ?? 0;
        file.pane.classList.remove("folds");
        file.pane.querySelector(".more")?.remove();
        if (at) scrollBy(0, at.getBoundingClientRect().top - before);
        this.put(file);
        if (!line || !file.field) return;
        const number = Number(line.dataset.n), end = file.field.value.split("\n").slice(0, number).join("\n").length;
        file.field.focus({ preventScroll: true });
        file.field.setSelectionRange(end, end);
    }

    /** The lines that this lesson brought stay lit where they are now: those before the change, those after it, and the ones in
     *  between when a lit line was there. */
    marks(file) {
        const was = file.first.split("\n"), now = file.text.split("\n"), least = Math.min(was.length, now.length);
        let head = 0, tail = 0;
        while (head < least && was[head] === now[head]) head++;
        while (tail < least - head && was[was.length - 1 - tail] === now[now.length - 1 - tail]) tail++;
        const lit = new Set(file.marked), moved = now.length - was.length, found = [];
        const between = file.marked.some((line) => line > head && line <= was.length - tail);
        for (let line = 1; line <= now.length; line++) if (line <= head ? lit.has(line) : line > now.length - tail ? lit.has(line - moved) : between) found.push(line);
        return found.join(",");
    }

    change(file, text) {
        file.text = text;
        file.code.innerHTML = inLines(text, typeOf(file.name), { from: 1, marks: this.marks(file) });
        // A field that has grown may have moved inside itself before its place grew with it.
        file.field.scrollTop = file.field.scrollLeft = 0;
        this.changed.add(file.name);
        this.again.hidden = this.files.every((one) => one.text === one.first);
        clearTimeout(this.waits);
        this.waits = setTimeout(() => this.show(), 220);
    }

    reset() {
        for (const file of this.files) {
            if (file.text === file.first) continue;
            this.put(file);
            file.field.value = file.first.slice(0, file.first.length - file.end.length);
            this.change(file, file.first);
        }
    }

    folder(name = this.name, files = this.files) { return new Folder(name, files, this.others, { bar: this.window.dataset.bar }); }

    /** The answer of the compiler to the files as they are now: make() of froglet.js. */
    async compile() {
        const { make } = await import("./froglet.js");
        return make({ from: this.froglet, texts: Object.fromEntries(this.files.map(({ name, text }) => [name, text])), page: this.page });
    }

    /** What frog makes of the files, a Folder. null when it refuses them, and the block says why, or when a newer change has come. */
    async make(turn) {
        const slow = setTimeout(() => this.note(this.says.loading), 500);
        try {
            const made = await this.compile();
            clearTimeout(slow);
            if (!made || turn !== this.turn) return null;
            this.tell(made.problems);
            return made.files ? this.folder(this.made, made.files) : null;
        } catch (problem) {
            clearTimeout(slow);
            this.note(this.says.unloaded);
            console.error("The compiler of Froglet could not be loaded.", problem);
            return null;
        }
    }

    /** A sentence under the files. */
    note(text) {
        this.tells.hidden = !text;
        this.tells.replaceChildren(text);
    }

    /** What the compiler has against the files: the first problem, with its place and what to write instead. */
    tell(problems = []) {
        for (const line of this.lesson.querySelectorAll(".l.wrong")) line.classList.remove("wrong");
        const [problem] = problems;
        if (!problem) return this.note("");
        const { file, line, column, message, help } = problem;
        const place = document.createElement("b");
        place.textContent = [file, line, column].filter(Boolean).join(":");
        this.tells.hidden = false;
        this.tells.replaceChildren(place, " ", ...inWords([message, help && help[0].toUpperCase() + help.slice(1)].filter(Boolean).join(" ")));
        this.files.find(({ name }) => name === file)?.code.querySelectorAll(".l")[line - 1]?.classList.add("wrong");
    }

    /** The title of the window. */
    call(title) {
        this.window.querySelector("[data-window-title]").textContent = title;
        this.frame.title = title;
    }

    /** The window shows what the files say now: a sheet takes the place of the old one and the page goes on; for the rest the
     *  page starts again, with what was written in its fields. */
    async show() {
        const turn = ++this.turn, names = [...this.changed], plain = this.folder();
        const lit = (light) => this.window.style.setProperty("--light", this.window.dataset.light || light);
        if (names.every((name) => name.endsWith(".css"))) {
            const { html, light } = whole(plain, this.page);
            if (names.every((name) => html.includes(`data-file="${name}"`))) {
                this.changed.clear();
                lit(light);
                for (const name of names) this.frame.contentWindow.postMessage({ lesson: true, sheet: name, text: plain.sheet(name) }, "*");
                return;
            }
        }
        // As it was at first, it needs no compiler.
        const first = this.files.every((file) => file.text === file.first);
        if (first) this.tell();
        const folder = first ? null : this.made ? await this.make(turn) : plain;
        if (!first && !folder) return;
        this.changed.clear();
        const { html, title, light } = first ? this.start : whole(folder, this.page);
        lit(light);
        const fields = await this.ask();
        const next = this.frame.cloneNode();
        next.loading = "eager";
        next.srcdoc = html;
        const old = this.frame;
        next.addEventListener("load", () => {
            next.contentWindow.postMessage({ lesson: true, ...fields, scheme: this.window.style.colorScheme }, "*");
            old.remove();
        }, { once: true });
        // Two changes that follow each other closely: the page that was still loading is not waited for.
        old.nextElementSibling?.remove();
        old.after(next);
        this.frame = next;
        this.call(title);
    }

    /** What is written in the fields of the page, null when it does not answer. */
    ask() {
        return new Promise((done) => {
            const from = this.frame.contentWindow;
            const hear = ({ data, source }) => { if (source === from && data?.lesson && data.fields) end({ fields: data.fields, at: data.at }); };
            const end = (answer) => {
                removeEventListener("message", hear);
                done(answer);
            };
            addEventListener("message", hear);
            setTimeout(() => end(null), 200);
            from?.postMessage({ lesson: true, asks: true }, "*");
        });
    }
}
