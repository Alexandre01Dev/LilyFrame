// What the build does to a block of code before and after bloc.fletx draws it. ready(data) cuts its text into what is drawn: a
// command and its answer, a piece of a file, the files of an application. dress(block, data) then puts the colours, the numbers
// and the page of the window; it gives "" when all is right, else a sentence, and the page is refused. The modules it calls are
// those that the page itself loads when a reader changes a line (shell/parts): the first picture and the next ones are the same.
import { Element, parse } from "../tools/document.mjs";
import { inLines, typeOf } from "./parts/paint.js";
import { Folder, whole } from "./parts/window.js";

const count = (text) => text.split("\n").length - (text.endsWith("\n") ? 1 : 0);

/**
 * What one types and what answers. "$ " starts what one types, and a line that ends with "\" goes on in the next one. A first line
 * "# …" says where the command runs, when it does not run everywhere. All the rest is the answer.
 */
function typed(text) {
    const found = { typed: [], said: [], where: "" };
    let goesOn = false;
    for (const line of text.split("\n")) {
        const words = goesOn || line.startsWith("$ ") ? line.replace(/^\$ /, "") : null;
        if (words === null) {
            if (found.typed.length === 0 && line.startsWith("# ")) found.where = line.slice(2);
            else found.said.push(line);
        } else if (goesOn) found.typed[found.typed.length - 1] += `\n${words}`;
        else found.typed.push(words);
        goesOn = words?.endsWith("\\") ?? false;
    }
    return { ...found, said: found.said.join("\n").trimEnd() };
}

export function ready(data) {
    const { kind, form, folder, files, fold } = data;
    // What a compiler made is for the window alone: dress() puts it there.
    if (folder) return { ...data, built: undefined, draw: form || "lesson", files: files.map((file) => ({ ...file, count: count(file.text) })) };
    let text = files[0].text.replace(/\s+$/, "");
    // A standalone shell excerpt has no "$ " prompt. It is editable as text
    // and must not be sent to the output formatter as a terminal response.
    if (kind === "sh" && !/^\$ /m.test(text)) return { ...data, draw: "excerpt", type: "sh", files: [{ name: "", text, count: count(text) }] };
    if (kind === "sh" || kind === "ask") return { ...data, draw: "typed", asks: kind === "ask", ...typed(text), files: [{ name: "", text, count: count(text) }] };
    // In a change, the first sign of a line, a blank, "-" or "+", goes in the place of its number. The file says the language.
    const signs = kind === "diff" ? text.split("\n").map((line) => line[0] ?? " ").join("") : undefined;
    if (signs) text = text.split("\n").map((line) => line.slice(1)).join("\n");
    const all = count(text), short = Number(fold) > 0 && all > Number(fold) + 6 ? fold : "";
    // An HTML diff can show just the inside of a script tag.
    const script = signs && typeOf(data.name) === "html" && /^\s*(const|let|var|function)\s/.test(text);
    return { ...data, draw: "excerpt", files: [{ name: "", text, count: all }], signs, short, type: script ? "js" : signs ? typeOf(data.name) : kind };
}

export function dress(block, data) {
    for (const pre of block.querySelectorAll("pre[data-type]")) {
        const code = pre.querySelector("code"), text = code.textContent;
        const says = (name) => { const value = pre.getAttribute(`data-${name}`) ?? ""; pre.removeAttribute(`data-${name}`); return value; };
        const type = says("type") || typeOf(pre.getAttribute("data-file") ?? "");
        const near = says("near");
        const options = { from: Number(says("from")) || 0, marks: says("marks"), signs: says("signs"), near: near === "" ? -1 : Number(near), answer: type === "answer" };
        code.replaceChildren(...parse(inLines(text, type, options)).childNodes);
        // What one sees, copies and changes is the file itself, whatever its colours.
        if (code.textContent !== text) return `${pre.getAttribute("data-file") || "a block"} is not shown as it is written`;
    }
    for (const place of block.querySelectorAll("[data-paint]")) {
        const text = place.textContent, type = place.getAttribute("data-paint");
        place.removeAttribute("data-paint");
        place.replaceChildren(...parse(inLines(text, type).replaceAll('<span class="l">', "").replace(/\n<\/span>/g, "\n").replace(/<\/span>$/, "")).childNodes);
        if (place.textContent !== text) return `the command ${text} is not shown as it is written`;
    }
    if (block.hasAttribute("data-short")) {
        block.setAttribute("style", `--short:${block.getAttribute("data-short")}`);
        block.removeAttribute("data-short");
    }
    const place = block.querySelector(".window-page");
    if (place) {
        const page = place.getAttribute("data-page"), frame = new Element(null, "iframe"), shown = data.built ?? data;
        if (!shown.files.some((file) => file.name === page)) return `its window shows ${page}, which is not one of its files`;
        const { html, title, light } = whole(new Folder(shown.folder, shown.files, shown.others, data.window), page);
        for (const [name, said] of Object.entries({ title, sandbox: "allow-scripts allow-forms allow-modals", loading: "lazy", srcdoc: html })) frame.setAttribute(name, said);
        // The second side of an application waits in a <template> until one opens it (web/bloc.js): a browser would load a frame that
        // is hidden at once.
        const later = data.written === "html" ? parse("<template></template>").firstElementChild : null;
        if (later) later.content.append(frame);
        place.append(later ?? frame);
        block.querySelector("[data-window-title]").textContent = title;
        block.querySelector("[data-window]").setAttribute("style", `--light:${light}${data.window.height ? `;--tall:${data.window.height}px` : ""}`);
    }
    return "";
}
