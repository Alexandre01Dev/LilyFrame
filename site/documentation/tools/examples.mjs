// The examples of the site: examples/<page>/<name>/, a program and what it prints. They are read here, and --check runs
// them. Until `frog examples check` is on main, --check is a stopgap, not a second runner, and goes away with it.
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fenced } from "./code-language.mjs";

/** What is no text: a program can hold it, and a page does not show its lines. */
const BINARY = /\.(avif|bmp|gif|icns|ico|jpe?g|lfb|mp[34]|otf|png|ttf|wasm|webm|webp|woff2?)$/i;

/** An application may be there twice: the same one in Froglet, which comes first, and in HTML and JavaScript. Each has its folder in
 *  that of the example, froglet/notes/ and html/notes/, and a page shows them as two tabs. */
const SIDES = ["froglet", "html"];
const placeOf = (site, id) => path.join(site, "examples", ...id.split("/"));
/** What example.json says; { wrong } when it cannot be read, null when there is none. */
function aboutOf(site, id) {
    const file = path.join(placeOf(site, id), "example.json");
    if (!fs.existsSync(file)) return null;
    try { return JSON.parse(fs.readFileSync(file, "utf8")); } catch (error) { return { wrong: `examples/${id}/example.json cannot be read: ${error.message}` }; }
}
const sidesOf = (site, id, meta) => (meta?.folder ? SIDES.filter((side) => fs.existsSync(path.join(placeOf(site, id), side, meta.folder))) : []);

/**
 * An example's folder: { id, folder, meta (example.json), files, expected }, or { problems }. One that is an application has a
 * folder of its own inside, which example.json names ("folder": "notes"): the page shows that one, and what the application gave
 * when it was run stays beside it. "after" names the example it comes from: before are the files of that one. An id may end with
 * "@" and a language: the files of its folder that have words are then those of a second folder ("notes.fr", spokenIn). It may
 * end with "#" and a word, the form in which the same example is shown there (<Folder>), or with the piece of it that is shown
 * (pieceOf). When it is there in Froglet and in HTML, sides are both, and the rest is the first one's. compile(example) makes what
 * the window of a program in Froglet shows, { files, others }, or says why it cannot, { why }.
 */
export function readExample(site, wanted, compile = null) {
    const [, given, language = "", form = ""] = /^([^#@]*)(?:@([\w-]+))?#?([^]*)$/.exec(wanted);
    // What an example gave is named by its file: the example is the folder above that has an example.json.
    let id = given;
    while (form.startsWith("answer\n") && id.includes("/") && !fs.existsSync(path.join(site, "examples", ...id.split("/"), "example.json"))) id = path.posix.dirname(id);
    const meta = aboutOf(site, id);
    if (!meta || meta.wrong) return { problems: [meta?.wrong ?? `the example ${id} has no examples/${id}/example.json`] };
    const there = sidesOf(site, id, meta);
    const sides = (there.length ? there : [""]).map((side) => readSide(site, { id, meta, side, language, form, compile }));
    const problems = sides.flatMap((side) => side.problems);
    if (meta.id !== id) problems.push(`examples/${id}/example.json: its id is ${meta.id}`);
    const all = { ...sides[0], problems };
    if (all.files) all.piece = pieceOf({ form, meta, files: sides.flatMap((side) => side.files), problems }, path.join(site, "examples", ...given.split("/")), given);
    // A window alone shows the first; the others show both, each with the name of the other beside its own.
    if (sides.length > 1 && !form.startsWith("window") && !all.piece) all.sides = sides.map((side) => ({ ...side, problems, piece: "", twin: true }));
    return all;
}

/** The files of the lesson before, on the same side; when it has none there, of the one that it comes from itself. */
function filesBefore(site, id, side, language, problems) {
    for (let one = id; one; one = aboutOf(site, one).after) {
        const meta = aboutOf(site, one);
        if (!meta || meta.wrong) {
            problems.push(`after: ${meta?.wrong ?? `the example ${one} has no examples/${one}/example.json`}`);
            return null;
        }
        const there = sidesOf(site, one, meta);
        if (there.length && !there.includes(side)) continue;
        const found = readSide(site, { id: one, meta, side: there.length ? side : "", language, form: "", compile: null, alone: true });
        if (!found.files) problems.push(`after: ${found.problems.join("; ")}`);
        return found.files ?? null;
    }
    return null;
}

/** One side of an example, or the whole of one that has no sides: "". */
function readSide(site, { id, meta, side, language, form, compile, alone = false }) {
    const own = path.join(placeOf(site, id), side);
    const problems = [];
    const folder = path.join(own, meta.folder ?? "");
    if (!fs.existsSync(folder)) return { problems: [`examples/${id}/example.json: there is no folder ${meta.folder}`] };
    // Files of subfolders too (nested modules), named by their path from the example's folder.
    const walk = (dir, prefix) => fs.readdirSync(dir, { withFileTypes: true }).flatMap((entry) => (entry.isDirectory()
        ? walk(path.join(dir, entry.name), prefix + entry.name + "/") : [prefix + entry.name]));
    // The page of an example of a screen first, then its program, then the rest.
    const order = meta.order ?? ["main.fletx", "main.flet", "index.html"];
    const first = (name) => (order.includes(name) ? order.indexOf(name) : order.length);
    const names = walk(folder, "").filter((name) => name !== "example.json" && name !== "expected.txt" && !name.endsWith(".DS_Store"))
        .sort((a, b) => first(a) - first(b) || a.localeCompare(b));
    if (!meta.folder && !names.includes("main.flet")) problems.push(`examples/${id}: no main.flet`);
    const printed = path.join(placeOf(site, id), "expected.txt");
    const lines = (text) => text.replace(/\r\n?/g, "\n");
    const expected = lines(meta.expected ?? (fs.existsSync(printed) ? fs.readFileSync(printed, "utf8") : ""));
    // In another language, only the files that have words are there: the same lines, so that the page can name them by their number.
    const translated = language && meta.folder ? `${folder}.${language}` : "", there = translated && fs.existsSync(translated) ? walk(translated, "").filter((name) => !name.endsWith(".DS_Store")) : [];
    const readFile = (dir, name) => lines(fs.readFileSync(path.join(dir, name), "utf8"));
    const where = `examples/${id}${side && `/${side}`}`;
    for (const name of there) {
        if (!names.includes(name)) problems.push(`${where}: ${meta.folder}.${language}/${name} is not in ${meta.folder}/`);
        else if (!BINARY.test(name) && readFile(translated, name).split("\n").length !== readFile(folder, name).split("\n").length) problems.push(`${where}: ${name} has not as many lines in ${meta.folder}.${language}/ as in ${meta.folder}/`);
    }
    const from = (name) => (there.includes(name) ? translated : folder);
    const files = names.filter((name) => !BINARY.test(name)).map((name) => ({ name, text: readFile(from(name), name) }));
    const others = names.filter((name) => BINARY.test(name)).map((name) => ({ name, data: fs.readFileSync(path.join(from(name), name)).toString("base64") }));
    if (alone) return { files, problems };
    // What its window shows, when it is not the sources: the folder that a compiler made of them. The build makes the one of a
    // program in Froglet; another one is kept beside the sources ("from": "out", or "out.fr").
    let built = null;
    if (meta.window?.from) {
        const made = [`${meta.window.from}.${language}`, meta.window.from].map((name) => path.join(own, name)).find((one) => fs.existsSync(one));
        if (!made) problems.push(`${where}, window: there is no folder ${meta.window.from}`);
        built = made ? { folder: meta.window.from, ...filesOf(made) } : null;
    } else if (meta.window && compile && names.some((name) => name.endsWith(".fletx") || name.endsWith(".flet"))) {
        // Built for the machine (--lib), a program cannot run in a browser: its window is built for the web from the same files, without
        // project.pad, which would make frog look for a main.flet. What a browser has not is in a file beside, files.web.flet.
        const line = commandsOf(meta, side).find((line) => line.startsWith("frog build ")), machine = / --lib\b/.test(line ?? "");
        const made = compile({ id, side, language, name: meta.folder, files: machine ? files.filter(({ name }) => name !== "project.pad") : files, others, command: machine ? undefined : line });
        if (made.why) problems.push(`${where}: ${made.why}`);
        else built = made;
    }
    const before = meta.after ? filesBefore(site, meta.after, side || "html", language, problems) : null;
    return { id, side, form, folder, meta, expected, problems, files, others, built, before };
}

/** What one types to run an application, on one of its sides: "run" in example.json, a text or one for each side. */
export const commandsOf = (meta, side) => (typeof meta.run === "object" ? meta.run[side || "html"] : meta.run)?.split("\n") ?? [];

/** What is in a folder: { files, others }, the texts, and what is no text in base64. */
export function filesOf(folder, prefix = "") {
    const all = { files: [], others: [] };
    for (const entry of fs.readdirSync(path.join(folder, prefix), { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name))) {
        const name = prefix + entry.name;
        if (entry.name === ".DS_Store") continue;
        if (entry.isDirectory()) {
            const inside = filesOf(folder, `${name}/`);
            all.files.push(...inside.files);
            all.others.push(...inside.others);
        } else if (BINARY.test(name)) all.others.push({ name, data: fs.readFileSync(path.join(folder, name)).toString("base64") });
        else all.files.push({ name, text: fs.readFileSync(path.join(folder, name), "utf8").replace(/\r\n?/g, "\n") });
    }
    return all;
}

/** Whether an example has words in a language beside its own: its folder is "notes", and "notes.fr" is there too. */
export function spokenIn(site, id, language) {
    const meta = aboutOf(site, id);
    return Boolean(meta?.folder) && ["", ...SIDES].some((side) => fs.existsSync(path.join(placeOf(site, id), side, `${meta.folder}.${language}`)));
}

/**
 * A piece of an example, as code that is only shown (fenced), or "": it is read from the example, so that a page shows what was
 * run. "#lines notes.js 3-12 mark=5 fold=8" is some lines of one of its files (<Excerpt>); "#answer", then what one types on the
 * next lines, a command and the file that keeps what it gave (<Run output="…">).
 */
function pieceOf({ form, meta, files, problems }, file, name) {
    if (form.startsWith("answer\n")) {
        if (!fs.existsSync(file)) problems.push(`there is no examples/${name}, the answer of a command`);
        else return `~~~sh${form.slice(6)}\n${fs.readFileSync(file, "utf8").replace(/\r\n?/g, "\n").trimEnd()}`;
    }
    const [, wanted, from, to, says] = /^lines (\S+)(?: (\d+)(?:-(\d+))?)?((?: \w+=\S+)*)$/.exec(form) ?? [];
    if (!wanted) return "";
    const text = files.find((one) => one.name === wanted)?.text;
    const lines = text?.replace(/\n$/, "").split("\n") ?? [];
    if (text === undefined) problems.push(`examples/${name} has no file ${wanted}`);
    else if (Number(to ?? from ?? 1) > lines.length) problems.push(`examples/${name}: ${wanted} has ${lines.length} lines, and the page asks for ${from}-${to ?? from}`);
    return `~~~${path.extname(wanted).slice(1) || "txt"} ${meta.folder ? `${meta.folder}/` : ""}${wanted} from=${from ?? 1}${says}\n${lines.slice(Number(from ?? 1) - 1, from ? Number(to ?? from) : undefined).join("\n")}`;
}

/** The lines of a text that another one does not have, by their numbers (1 is the first): what a lesson adds to a file. */
export function newLines(before, now) {
    const [a, b] = [before, now].map((text) => text.replace(/\n$/, "").split("\n"));
    // The longest run of lines that both have, in their order; what is left of the second text is new.
    const most = Array.from({ length: a.length + 1 }, () => new Uint16Array(b.length + 1));
    for (let i = a.length - 1; i >= 0; i--) for (let j = b.length - 1; j >= 0; j--) most[i][j] = a[i] === b[j] ? most[i + 1][j + 1] + 1 : Math.max(most[i + 1][j], most[i][j + 1]);
    const found = [];
    for (let i = 0, j = 0; j < b.length;) {
        if (i < a.length && a[i] === b[j]) [i, j] = [i + 1, j + 1];
        else if (i < a.length && most[i + 1][j] >= most[i][j + 1]) i++;
        else found.push(++j);
    }
    return found;
}

/** "3-5,9", as a block says which of its lines are marked. */
const runs = (numbers) => numbers.reduce((all, one) => (all.at(-1)?.[1] === one - 1 ? [...all.slice(0, -1), [all.at(-1)[0], one]] : [...all, [one, one]]), []).map(([from, to]) => (from === to ? `${from}` : `${from}-${to}`)).join(",");

/** What the block of an application has more: its folder, what each file has that the lesson before had not, the commands that run
 *  it, its window. A file is fixed when its window shows something that a compiler made of it, and the page has no such compiler
 *  (built.live): a sheet, which goes there as it is, can still be changed by the reader. */
function application({ form, meta, files, others, built, before, side, twin }) {
    if (!meta.folder) return {};
    const known = new Map((before ?? []).map((file) => [file.name, file.text]));
    const kept = built && new Map(built.files.map((file) => [file.name, file.text]));
    const run = commandsOf(meta, side);
    // The page that its window shows is the one that the command opens.
    const page = meta.window && { ...meta.window, page: meta.window.page ?? /^froglight .*--page (\S+)/m.exec(run.join("\n"))?.[1] ?? "index.html" };
    return {
        form, folder: meta.folder, others, built, window: page || null, written: twin ? side : null,
        run: form || run.length === 0 ? null : run, where: meta.run?.on ?? "", made: built?.live ? built.folder : null,
        files: files.map((file) => {
            const old = known.get(file.name);
            return {
                ...file, state: !before ? "" : old === undefined ? "new" : old === file.text ? "same" : "changed", marks: before && old !== undefined ? runs(newLines(old, file.text)) : "",
                fixed: Boolean(built) && !built.live && !(file.name.endsWith(".css") && kept.get(file.name) === file.text),
            };
        }),
    };
}

/** Why the page only shows an example, as a sentence (example.json, reason), or "". A name of code keeps its small letter. */
const reasonOf = ({ reason }) => (reason ? `${/^\w+\.\w/.test(reason) ? reason : reason[0].toUpperCase() + reason.slice(1)}${/[.!?]$/.test(reason) ? "" : "."}` : "");

/** All these sentences, once each: a page says them in its language (locales.mjs, the keys reason/…). */
export function reasons(site) {
    const folder = path.join(site, "examples");
    const found = fs.readdirSync(folder, { recursive: true }).filter((name) => path.basename(name) === "example.json").sort()
        .map((name) => fs.readFileSync(path.join(folder, name), "utf8")).filter((text) => text.includes('"reason"')).map((text) => reasonOf(JSON.parse(text)));
    return [...new Set(found)].filter(Boolean);
}

/**
 * What shell/bloc.fletx draws for an example (its record Block). answer is what the example does in a page (inpage.mjs),
 * null when the site is built without its runtime. address(code) is the way to the page of an error code, "" without one.
 */
export function exampleBlock(example, answer, address) {
    if (example.piece) return codeBlock(example.piece);
    if (example.sides) return { id: example.id, files: example.files, sides: example.sides.map((side) => exampleBlock({ ...side, sides: null }, answer, address)) };
    const { meta } = example;
    const way = answer?.way ?? "";
    return {
        id: example.id, files: example.files,
        // What an example that is wrong is told is shown beside its code, in the place of what a terminal would print.
        expected: answer?.wrong ? "" : answer?.printed ?? example.expected, stdin: meta.stdin ?? "", way,
        reason: way ? "" : reasonOf(meta),
        // The same words at the same line are said once: an emoji is two halves for the lexer, and each is unexpected.
        wrong: (answer?.wrong ?? []).map((one) => ({ ...one, message: one.message.toWellFormed() })).filter((one, at, all) => all.findIndex((other) => ["file", "line", "code", "message"].every((name) => other[name] === one[name])) === at).map(({ file, line, column, length, code, message }) => ({ file, line, column: column ?? 0, length: length ?? 0, code, message, address: address(code) })), ends: answer?.ends ?? "",
        // An exercise: what is added to the reader's program, and what it must then print (example.json, exercise).
        check: meta.exercise?.add ?? "", answer: meta.exercise?.prints ?? "", ...application(example),
    };
}

/** The same for code that is shown and not run: <Code text={"…"}/>. kind, name and says are what its first line says of it. */
export function codeBlock(text) {
    const { type, name, says, code } = fenced(text);
    return { id: "", files: [{ name: `code.${type}`, text: code }], expected: "", stdin: "", way: "", reason: "", wrong: [], ends: "", check: "", answer: "", kind: type, name, ...says };
}

const trimmed = (text) => text.replace(/\r\n?/g, "\n").split("\n").map((line) => line.trimEnd()).join("\n").trimEnd();

/**
 * Runs an example with frog and gives what differs from what its folder says, [] when all is as it says. The code runner's
 * limits: 10 million instructions of the virtual machine unless the example sets its budget, and a minute. The frog
 * written in Froglet runs a native program, which has no such budget: an endless one would outlive the frog stopped for
 * it, hence the minute of processor. It runs in a copy: a program that writes a file leaves nothing in Site/.
 */
export async function runExample(frog, selfHosted, example) {
    const { meta } = example;
    const tier = (meta.tiers ?? ["vm"])[0];
    const flags = selfHosted ? [] : tier === "il" ? ["--il"] : tier === "native" ? ["--native"] : ["--max-instructions", String(meta.budget ?? 10_000_000)];
    const minute = process.platform === "win32" ? [] : ["sh", "-c", 'ulimit -t 60; exec "$@"', "sh"];
    const [command, ...words] = [...minute, frog, "run", ...flags, "main.flet"];
    // The copy is in the same project as the original: examples/project.pad, unless the example has its own.
    const place = fs.mkdtempSync(path.join(os.tmpdir(), "site-example-"));
    const cwd = path.join(place, ...example.id.split("/"));
    const project = path.join(example.folder, ...example.id.split("/").map(() => ".."), "project.pad");
    fs.cpSync(example.folder, cwd, { recursive: true });
    if (fs.existsSync(project)) fs.copyFileSync(project, path.join(place, "project.pad"));
    const run = await new Promise((done) => {
        const child = spawn(command, words, { cwd, timeout: 60_000 });
        const said = { stdout: "", stderr: "" };
        for (const name of ["stdout", "stderr"]) child[name].on("data", (text) => { said[name] += text; });
        child.on("error", (error) => done({ ...said, error }));
        child.on("close", (status, signal) => done({ ...said, status, signal }));
        child.stdin.on("error", () => {});
        child.stdin.end(meta.stdin ?? "");
    });
    fs.rmSync(place, { recursive: true, force: true, maxRetries: 3 });
    const name = `example ${example.id}`;
    if (run.error) return [`${name}: ${run.error.message}`];
    const problems = [];
    const exit = meta.expectExit ?? 0;
    if (run.status !== exit) problems.push(`${name}: ${run.signal ? `stopped by ${run.signal}` : `exit ${run.status}`}, expected ${exit}\n${run.stdout}${run.stderr}`);
    for (const code of meta.expectCodes ?? []) {
        if (!(run.stdout + run.stderr).includes(code)) problems.push(`${name}: ${code} was not reported`);
    }
    if (exit === 0 && trimmed(run.stdout) !== trimmed(example.expected)) problems.push(`${name}: printed\n${run.stdout}\nexpected\n${example.expected}`);
    return problems;
}
