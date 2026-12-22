// Inside each page the canvas shows: says where every node is drawn, shows a value while it is being dragged, and lets
// a text be typed in place. It is served by the launcher and is never part of what is published.
(() => {
    const editor = document.currentScript.dataset.editor;
    const asked = new URLSearchParams(location.search);
    const frame = asked.get("canvas");
    const root = document.documentElement;

    // The page's runtime says it runs on the web, on the device of the browser; here it is told what the frame stands for.
    const said = { "data-platform": asked.get("platform") || "web", "data-form-factor": asked.get("form") || "desktop" };
    const set = root.setAttribute.bind(root);
    root.setAttribute = (name, value) => set(name, said[name] ?? value);
    for (const [name, value] of Object.entries(said)) { set(name, value); }
    if (asked.get("theme")) { set("data-theme", asked.get("theme")); }

    const tell = (kind, ...parts) => parent.postMessage({ frame, kind, parts: parts.map(String) }, editor);
    const nodes = () => [...document.querySelectorAll("[data-n]")].filter((e) => !(e.ownerSVGElement && e.ownerSVGElement.closest("[data-n]")) || e.tagName === "svg");
    const named = (name) => [...document.querySelectorAll("[data-n], [data-use]")]
        .filter((e) => e.dataset.n === name || (e.dataset.use || "").split(" ").includes(name));

    function flow(style) {
        if (style.display.includes("grid")) { return "g"; }
        if (style.display.includes("flex")) { return style.flexDirection.startsWith("row") ? "r" : "c"; }
        return style.display === "none" ? "n" : "b";
    }

    let last = "";
    function report() {
        const all = nodes();
        const index = new Map(all.map((e, i) => [e, i]));
        const parts = [root.scrollWidth, Math.ceil(document.body.getBoundingClientRect().bottom + scrollY), all.length];
        for (const e of all) {
            const box = e.getBoundingClientRect();
            const style = getComputedStyle(e);
            let up = e.parentElement;
            while (up && !index.has(up)) { up = up.parentElement; }
            parts.push(e.dataset.n, e.dataset.use || "", Math.round(box.left + scrollX), Math.round(box.top + scrollY), Math.round(box.width), Math.round(box.height),
                up ? index.get(up) : -1, flow(style), style.position === "absolute" || style.position === "fixed" ? 1 : 0,
                Math.round((e.offsetLeft ?? 0) - (parseFloat(style.marginLeft) || 0)), Math.round((e.offsetTop ?? 0) - (parseFloat(style.marginTop) || 0)));
        }
        const now = parts.join("|");
        if (now !== last) {
            last = now;
            tell("layout", ...parts);
        }
    }
    let waiting = 0;
    const soon = () => { cancelAnimationFrame(waiting); waiting = requestAnimationFrame(report); };

    const NAMES = { direction: "flex-direction", wrap: "flex-wrap", justify: "justify-content", align: "align-items", grow: "flex-grow", shrink: "flex-shrink", basis: "flex-basis", radius: "border-radius", shadow: "box-shadow", grid: "grid-template-columns" };
    const READ = ["display", "flex-direction", "flex-wrap", "justify-content", "align-items", "row-gap", "column-gap", "grid-template-columns", "position", "top", "left",
        "padding-top", "padding-right", "padding-bottom", "padding-left", "margin-top", "margin-right", "margin-bottom", "margin-left", "width", "height", "max-width",
        "color", "background-color", "font-family", "font-size", "font-weight", "line-height", "letter-spacing", "text-align", "text-transform",
        "border-top-left-radius", "border-top-width", "border-top-style", "border-top-color", "box-shadow", "opacity"];

    /// The colour a text is read on: the first background that is not transparent, from the node up.
    function behind(element) {
        for (let e = element; e; e = e.parentElement) {
            const colour = getComputedStyle(e).backgroundColor;
            if (!/rgba\(.*, 0\)|transparent/.test(colour)) { return colour; }
        }
        return "rgb(255, 255, 255)";
    }

    const numbers = (colour) => (colour.match(/[\d.]+/g) ?? [0, 0, 0]).map(Number);
    const hex = (colour) => {
        const [r, g, b, a = 1] = numbers(colour);
        return a === 0 ? "" : "#" + [r, g, b, ...(a < 1 ? [a * 255] : [])].map((n) => Math.round(n).toString(16).padStart(2, "0")).join("");
    };
    /// The contrast of two colours as WCAG counts it, times ten.
    function contrast(one, other) {
        const light = (colour) => {
            const [r, g, b] = numbers(colour).map((n) => (n / 255 <= 0.04045 ? n / 255 / 12.92 : ((n / 255 + 0.055) / 1.055) ** 2.4));
            return 0.2126 * r + 0.7152 * g + 0.0722 * b;
        };
        const [low, high] = [light(one), light(other)].sort((a, b) => a - b);
        return Math.floor(((high + 0.05) / (low + 0.05)) * 10);
    }

    let editing = null;
    function editText(name, instance) {
        const element = named(name)[Number(instance)] ?? named(name)[0];
        if (!element) { return; }
        const before = element.textContent;
        element.contentEditable = "plaintext-only";
        element.style.outline = "none";
        element.focus();
        getSelection().selectAllChildren(element);
        editing = { element, name };
        const end = (keep) => {
            if (!editing) { return; }
            editing = null;
            element.removeEventListener("keydown", key);
            element.removeEventListener("blur", blur);
            element.contentEditable = "false";
            const text = element.textContent.replace(/\u00a0/g, " ");
            if (!keep || text === before) { element.textContent = before; }
            tell("text", name, keep && text !== before ? 1 : 0, text);
        };
        const key = (e) => {
            e.stopPropagation();
            if (e.key === "Escape") { end(false); }
            if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); end(true); }
        };
        const blur = () => end(true);
        element.addEventListener("keydown", key);
        element.addEventListener("blur", blur);
    }

    const commands = {
        style(property, value, ...names) {
            for (const name of names) { for (const e of named(name)) { e.style.setProperty(NAMES[property] ?? property, value); } }
            soon();
        },
        token(name, value) { value ? root.style.setProperty(`--lf-${name}`, value) : root.style.removeProperty(`--lf-${name}`); soon(); },
        clear() { for (const e of document.querySelectorAll("[data-n][style], [data-use][style]")) { e.removeAttribute("style"); } soon(); },
        read(name, instance) {
            const element = named(name)[Number(instance)] ?? named(name)[0];
            if (!element) { return; }
            const style = getComputedStyle(element);
            const back = behind(element);
            tell("values", name, hex(back), contrast(style.color, back), READ.length, ...READ.flatMap((p) => [p, p.endsWith("color") ? hex(style.getPropertyValue(p)) : style.getPropertyValue(p)]));
        },
        edit: editText,
        done() { editing?.element.blur(); },
    };
    addEventListener("message", (e) => {
        if (e.origin !== editor || e.source !== parent || !Object.hasOwn(commands, e.data?.command)) { return; }
        commands[e.data.command](...e.data.parts);
    });

    // The canvas edits the page, it does not use it.
    addEventListener("click", (e) => { if (!editing) { e.preventDefault(); e.stopPropagation(); } }, true);
    addEventListener("submit", (e) => e.preventDefault(), true);
    addEventListener("keydown", (e) => { if (!editing) { tell("key", e.key); } });

    addEventListener("load", () => {
        report();
        new MutationObserver(soon).observe(document.body, { childList: true, subtree: true, characterData: true, attributes: true });
        new ResizeObserver(soon).observe(document.body);
        document.addEventListener("load", soon, true);
        document.fonts?.ready.then(soon);
        requestAnimationFrame(() => tell("ready"));
    });
    addEventListener("error", (e) => tell("error", e.message || "error"));
    const loud = console.error;
    console.error = (...a) => { loud(...a); tell("error", a.map(String).join(" ")); };
})();
