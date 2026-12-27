// The reader's hand on the code of a lesson, and the window that follows it. web/bloc.js loads this when the window comes into
// view. The painted lines stay what one reads, until a click or Enter: Ribbit's editor then takes their place, on the files of the
// lesson (ribbit.js), and Escape gives them back as they are now. The files of a program in Froglet go through its compiler first
// (froglet.js); what it refuses is said under them, and the window keeps the last page that was right.
import { inLines, typeOf } from "./paint.js";
import { large, Small } from "./ribbit.js";
import { Folder, standIn, whole } from "./window.js";

const held = new WeakMap();
/** The hand of a lesson, made once. says are the words of the page (shell/frame.fletx, Says), froglet the folder of the compiler
 *  and ribbit the one of the editor, "" for a site that is built without it. */
export function hold(lesson, says, froglet, ribbit) {
    if (!held.has(lesson)) held.set(lesson, new Hand(lesson, says, froglet, ribbit));
    return held.get(lesson);
}
/** The words of a compiler as they go in a page: what stands between two \` is code. */
const inWords = (text) => text.split("`").map((part, at) => {
    if (at % 2 === 0) return part;
    const code = document.createElement("code");
    code.textContent = part;
    return code;
});

const failed = (problem) => console.error("Ribbit could not be loaded.", problem);

/** Where a click is in a file: { line, column }, from 1. */
function placeOf(file, event) {
    const line = event.target.closest?.(".l"), spot = document.caretPositionFromPoint?.(event.clientX, event.clientY) ?? document.caretRangeFromPoint?.(event.clientX, event.clientY);
    const node = spot?.offsetNode ?? spot?.startContainer, offset = spot?.offset ?? spot?.startOffset ?? 0;
    if (!line) return { line: file.text.replace(/\n$/, "").split("\n").length, column: 1e6 };
    if (!node || !line.contains(node)) return { line: Number(line.dataset.n), column: 1e6 };
    const before = document.createRange();
    before.setStart(line, 0);
    before.setEnd(node, offset);
    return { line: Number(line.dataset.n), column: before.toString().length + 1 };
}

class Hand {
    constructor(lesson, says, froglet, ribbit) {
        this.lesson = lesson;
        this.says = says;
        // The folder that frog makes of an application in Froglet; "" when the window shows the files themselves.
        this.made = lesson.dataset.made ?? "";
        this.froglet = froglet;
        this.ribbit = ribbit;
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
        this.block = block;
        for (const file of this.files) if (!file.fixed && ribbit) this.lend(file);
        block.addEventListener("shown", () => this.follow());
        addEventListener("message", ({ data, source }) => {
            if (source !== this.frame.contentWindow || !data?.lesson) return;
            if (data.title && this.folder().named(this.page)) this.call(data.title);
            if (data.stopped) this.tell([data.stopped]);
        });
    }

    /** The painted lines of a file wait for a hand: a click between two letters, or Enter. */
    lend(file) {
        file.pre.classList.add("hand");
        file.pre.setAttribute("aria-label", this.says.change.replace("{name}", file.name));
        file.pre.addEventListener("click", (event) => { if (getSelection().isCollapsed) this.edit(file, placeOf(file, event)).catch(failed); });
        file.pre.addEventListener("keydown", (event) => {
            if (event.key !== "Enter" || event.target !== file.pre) return;
            event.preventDefault();
            this.edit(file, { line: file.marked[0] ?? 1, column: 1 }).catch(failed);
        });
        // The editor comes while the pointer rests on the code, before the click that needs it.
        let wait = 0;
        file.pre.addEventListener("pointerenter", ({ pointerType }) => { if (pointerType === "mouse" && !navigator.connection?.saveData) wait = setTimeout(() => this.editor(), 250); });
        file.pre.addEventListener("pointerleave", () => clearTimeout(wait));
    }

    /** Ribbit's editor on the files of the lesson, made once. */
    editor() {
        if (!this.small) {
            const files = this.files.filter((file) => !file.fixed);
            this.small = new Small({ from: this.ribbit, files, title: this.says.change.replace("{name}", this.name), change: (name, text) => this.change(files.find((file) => file.name === name), text), leave: () => this.leave() });
            this.block.insertBefore(this.small.box, this.tells);
        }
        return this.small;
    }

    /** Ribbit takes the place of the painted lines of a file, with its caret at { line, column }. */
    async edit(file, at) {
        // The compiler comes when the hand is on a file that it has to read, and compiles it once as it is: the first change is then
        // as fast as the next ones.
        if (this.made && !file.name.endsWith(".css")) this.warm ??= this.compile().catch(() => { this.warm = null; });
        const editor = this.editor();
        this.block.setAttribute("aria-busy", "true");
        try { await editor.ready; } catch (problem) { this.small.box.remove(); this.small = null; throw problem; } finally { this.block.removeAttribute("aria-busy"); }
        if (file.pane.hidden) return;
        this.block.dataset.editing = "";
        await editor.show(file.name, at);
    }

    /** Another file came in front: the editor shows it too, when the hand was in it. */
    follow() {
        if (this.block.dataset.editing === undefined) return;
        const file = this.files.find(({ pane }) => !pane.hidden);
        if (file.fixed) delete this.block.dataset.editing;
        else this.small.show(file.name).catch(failed);
    }

    /** The painted lines are back, as the files are now, and the keyboard with them. */
    leave() {
        delete this.block.dataset.editing;
        const file = this.files.find(({ pane }) => !pane.hidden);
        file.pre.focus({ preventScroll: true });
    }

    /** The whole of Ribbit, over the page. What the reader changes there comes back here. */
    large() {
        const files = this.files.filter((file) => !file.fixed), shown = this.files.find(({ pane }) => !pane.hidden);
        const folder = this.folder(), scripts = files.filter(({ name }) => /\.(?:html|m?js)$/.test(name)).map(({ text }) => text).join("\n");
        const view = { page: this.page, others: Object.fromEntries(this.others.map(({ name }) => [name, folder.address(name)])), ahead: standIn(scripts) };
        return large({ from: this.ribbit, froglet: this.froglet, files, active: shown.fixed ? files[0].name : shown.name, out: this.block, project: this.name, view, close: (texts) => {
            for (const file of files) if (file.name in texts && texts[file.name] !== file.text) { this.change(file, texts[file.name]); this.small?.put(file.name, file.text); }
        } });
    }

    /** Shows the whole of a file that was folded, without moving what one looks at. */
    open(file) {
        const at = file.code.querySelector(".marked"), before = at?.getBoundingClientRect().top ?? 0;
        file.pane.classList.remove("folds");
        file.pane.querySelector(".more")?.remove();
        if (at) scrollBy(0, at.getBoundingClientRect().top - before);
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
        this.changed.add(file.name);
        this.again.hidden = this.files.every((one) => one.text === one.first);
        clearTimeout(this.waits);
        this.waits = setTimeout(() => this.show(), 220);
    }

    reset() {
        for (const file of this.files) {
            if (file.text === file.first) continue;
            this.change(file, file.first);
            this.small?.put(file.name, file.first);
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
        this.small?.problems(problems);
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
