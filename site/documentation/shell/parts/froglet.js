// What frog build --target web makes of an application, made in the page when its reader has changed a line. The compiler is
// Froglet's own, the one that froglet.run gives its readers (tools/build.mjs, --page): it comes the first time a reader puts the
// hand on a file that it has to read, and works in a thread of its own. The files that come out are those that frog writes, but
// for the runtime, which is the whole one: a change may ask for more than the first program did.
const TAG = /<script\b[^>]*\btype=["']application\/froglet["'][^>]*>\s*<\/script>/gi;

let frog = null;
/** The compiler, brought once. from is the folder it is in. */
export function bring(from) {
    frog ??= Promise.all([import(`${from}froglet-page.js`), fetch(`${from}froglet-run.js`).then((answer) => answer.text())])
        .then(async ([program, runtime]) => {
            await program.charge();
            return { compile: program.compile, runtime };
        });
    // Without a network, the next change tries again.
    frog.catch(() => { frog = null; });
    return frog;
}

/** The script of a page: the program that the compiler gave, and what a page lends it. What stops it later goes to the block of
 *  the lesson, with its place in the reader's files (edit.js). */
const script = ({ program, lines }) => `import { froglet } from "./froglet-vm.js";
const files = ${JSON.stringify(lines?.files ?? [])}, places = ${JSON.stringify(lines?.at ?? [])};
const at = (ip, from) => {
let a = 0, b = places.length / 4;
while (a < b) { const m = (a + b) >> 1; if (places[m * 4] <= ip) a = m + 1; else b = m; }
return a > 0 && places[a * 4 - 4] >= from ? places.slice(a * 4 - 3, a * 4) : null;
};
const fail = (stopped, message, code) => {
const [file, line, column] = stopped?.at ?? [];
console.error(\`froglet: \${code}: \${message}\`);
parent.postMessage({ lesson: true, stopped: { file: files[file]?.replace(/^\\//, "") ?? "", line, column, code, message } }, "*");
};
export const { call } = froglet({ limit: 2000, beat: (work) => setTimeout(work, 0), at, fail, document, window, console, history, location, setTimeout, setInterval, clearTimeout, clearInterval, queueMicrotask, requestAnimationFrame, cancelAnimationFrame, IntersectionObserver, ResizeObserver, MutationObserver })(${JSON.stringify(program)});
`;

/** The programs that a page names in its tags. Without one, the program is main, which has its own page or includes one. */
const programsOf = (texts, page) => {
    const named = [...(texts[page] ?? "").matchAll(TAG)].map(([tag]) => /\bsrc=["'](?:\.\/)?([^"']+)["']/.exec(tag)?.[1] ?? "");
    return { named, all: named.length > 0 ? named : ["main.fletx", "main.flet"].filter((name) => name in texts).slice(0, 1) };
};

/** What the compiler has against the files, for Ribbit over the page: the answer of compile, of the first program that it refuses. */
export async function check({ from, texts, page }) {
    const { compile } = await bring(from);
    let answer = { problems: [] };
    for (const entry of programsOf(texts, page).all) {
        answer = await compile(texts, { entry });
        if (answer.cancelled || answer.problems.length > 0) break;
    }
    return answer;
}

/**
 * An application, as frog writes it. from is the folder of the compiler, texts are its files, { name: text }, and page the one that
 * its window shows. It gives { files }, [{ name, text }]; { problems } when the compiler refuses it; or null when a newer change
 * has taken the place of this one.
 */
export async function make({ from, texts, page }) {
    const { compile, runtime } = await bring(from);
    const { named, all } = programsOf(texts, page);
    const out = Object.fromEntries(Object.entries(texts).filter(([name]) => !/\.(?:fletx?|moss|pad)$/.test(name)));
    let templates = "", css = "";
    for (const entry of all) {
        const { module, problems, cancelled } = await compile(texts, { entry });
        if (cancelled) return null;
        const wrong = problems.filter(({ severity }) => severity === "error");
        if (!module || wrong.length > 0) return { problems: wrong };
        out[entry.replace(/\.fletx?$/, ".js")] = script(module);
        for (const [id, html] of Object.entries(module.templates ?? {})) templates += `<template id="${id}">${html}</template>\n`;
        css += module.css ?? "";
    }
    out["froglet-vm.js"] = runtime;
    if (css) for (const name of ["main.moss", ...Object.keys(texts).filter((one) => one.endsWith(".moss"))]) out[name.replace(/\.moss$/, ".css")] = css;
    const scripts = (name) => `<script type="module" src="${name.replace(/\.fletx?$/, ".js")}"></script>`;
    if (named.length > 0) {
        out[page] = out[page].replace(TAG, () => scripts(named.shift()));
        out[page] = out[page].replace('<script type="module"', (tag) => templates + tag);
    } else if (out[page]) out[page] = out[page].replace(/(?=<\/body>)|$/i, () => `${templates}${scripts("main.flet")}\n`);
    else out[page] = `<!doctype html>\n<html>\n<head>\n<meta charset="utf-8">\n<meta name="viewport" content="width=device-width, initial-scale=1">\n<title>main</title>\n${css && '<link rel="stylesheet" href="main.css">\n'}</head>\n<body>\n${templates}${scripts("main.fletx")}\n</body>\n</html>\n`;
    return { files: Object.entries(out).map(([name, text]) => ({ name, text })) };
}
