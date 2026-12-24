// Ribbit in the documentation, mounted here and nowhere else: its editor alone in the block of a lesson (Small), and the whole of
// it over the page (large). Both come from one folder (ribbit/made, by ribbit/build.sh; tools/build.mjs, --desk), when a reader
// puts the hand on the code, not before: a page that is only read loads nothing of it.

/** The colours of the page, by the names that Ribbit gives them: the code looks the same before and under the hand. */
const COLOURS = {
    "editor.background": "deep", "editor.foreground": "code", "editor.lineHighlightBackground": "veil", "editor.selectionBackground": "veilMore", "editor.inactiveSelectionBackground": "veil",
    "editor.wordHighlightBackground": "veil", "editorCursor.foreground": "ink", "editorLineNumber.foreground": "number", "editorLineNumber.activeForeground": "ink", "editorIndentGuide.background": "thin",
    "editorBracketMatch.background": "veilMore", "editorError.foreground": "lamp", "editorWarning.foreground": "lamp", "editorInfo.foreground": "good",
    "editorWidget.background": "choices", "editorWidget.foreground": "ink", "editorWidget.border": "thin", "list.activeSelectionBackground": "lit", "list.highlightForeground": "good", "focusBorder": "water",
    "tok.keyword": "codeWord", "tok.control": "codeWord", "tok.constant": "codeNumber", "tok.type": "codeType", "tok.function": "codeCall", "tok.string": "codeText", "tok.escape": "codeText", "tok.number": "codeNumber",
    "tok.comment": "codeNote", "tok.operator": "codeSign", "tok.punct": "codePoint", "tok.property": "codeMember", "tok.tag": "codeTag", "tok.attr": "codeCall", "input.background": "ground", "input.border": "thin",
};
const SETTINGS = {
    "editor.fontSize": 14, "editor.lineHeight": 24, "editor.minimap.enabled": false, "editor.scrollBeyondLastLine": false, "editor.folding": false, "editor.guides.indentation": false,
    "editor.bracketPairColorization.enabled": false, "editor.mouseWheelZoom": false,
};
const look = () => {
    const style = getComputedStyle(document.documentElement);
    const colors = Object.fromEntries(Object.entries(COLOURS).map(([name, token]) => [name, style.getPropertyValue(`--lf-${token}`).trim()]));
    return { theme: document.documentElement.dataset.theme === "dark" ? "etang-dark" : "etang-light", colors: JSON.stringify(colors) };
};

/** Ribbit's editor in a block. from is the folder of Ribbit, files are [{ name, text }], change(name, text) hears of what the reader
 *  writes, leave() that the keyboard goes back to the page. box is what goes in the block. */
export class Small {
    constructor({ from, files, title, change, leave }) {
        this.given = { files, change, leave };
        this.box = Object.assign(document.createElement("div"), { className: "ribbit" });
        this.frame = Object.assign(document.createElement("iframe"), { title, src: `${from}small/index.html` });
        this.frame.setAttribute("allow", "clipboard-read; clipboard-write");
        this.box.append(this.frame);
        this.ready = new Promise((done, fail) => this.frame.addEventListener("load", () => {
            const inside = this.frame.contentWindow.ribbit;
            if (inside) inside.ready.then(() => done(inside));
            else fail(new Error("Ribbit could not be loaded"));
        }, { once: true }));
        this.ready.catch(() => {});
    }

    /** One of the files comes in front, with the caret at { line, column } when it is given. */
    async show(name, at = null) {
        this.tall(name);
        const inside = await this.ready;
        if (!this.open) {
            this.open = true;
            const { files, change, leave } = this.given;
            // The last line break of a file makes no line that one sees.
            this.ends = Object.fromEntries(files.map(({ name, text }) => [name, text.endsWith("\n") ? "\n" : ""]));
            inside.open({ files: files.map(({ name, text }) => ({ name, text: this.without(name, text) })), active: name, ...look(), settings: JSON.stringify(SETTINGS), locale: document.documentElement.lang.startsWith("fr") ? "fr" : "en", change: (one, text) => { change(one, text + this.ends[one]); this.tall(one); }, leave });
            new MutationObserver(() => inside.tell("theme", look())).observe(document.documentElement, { attributeFilter: ["data-theme"] });
            if (this.wrong) inside.tell("problems", { problems: this.wrong });
        } else inside.tell("show", { active: name });
        this.frame.focus();
        inside.tell(at ? "at" : "focus", at ?? {});
    }

    without(name, text) { return this.ends[name] && text.endsWith("\n") ? text.slice(0, -1) : text; }

    /** The place that a file takes: its lines, and none of them hidden. */
    tall(name) {
        const lines = this.given.files.find((file) => file.name === name)?.text.replace(/\n$/, "").split("\n").length ?? 1;
        this.box.style.setProperty("--lines", lines);
    }

    /** The page puts a text in, as one change that can be undone. */
    put(name, text) { if (this.open) this.ready.then((inside) => inside.tell("put", { name, text: this.without(name, text) })); }

    /** What the compiler has against the files, { file, line, column, length, message, help, severity }. */
    problems(problems) {
        this.wrong = problems;
        if (this.open) this.ready.then((inside) => inside.tell("problems", { problems }));
    }
}

/** The whole of Ribbit over the page, on the same files: they are in its explorer, what they draw is at the right, and they come
 *  back as the reader leaves them. from is the folder of Ribbit, froglet that of the compiler, and view what its page takes besides:
 *  { page, others, ahead, css } (maker.js of the kit). */
export async function large({ from, froglet, files, active, out, project, view, close }) {
    const [{ ouvre }, { maker }] = await Promise.all([import(`${from}ribbit-ide.js`), import(`${from}maker.js`)]);
    const langue = document.documentElement.lang, theme = document.documentElement.dataset.theme === "dark" ? "dark" : "light";
    await ouvre({
        files: Object.fromEntries(files.map(({ name, text }) => [name, text])), actif: active, depuis: out, projet: project, langue, theme,
        ...maker({ froglet, locale: langue, ...view }),
        frog: () => import(`${froglet}frog-cli.js`),
        onFerme: close,
    });
}
