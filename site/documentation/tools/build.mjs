// Builds the documentation site:
//
//   node Site/tools/build.mjs [--frog <frog>] [--out <folder>] [--lang en,fr] [--ribbit <clone>] [--lilyframe <clone>] [--check] [page ...]
//
// Each page is a Froglet program (content/en/<page>.fletx, and content/<language>/<page>.fletx for a translation). frog
// compiles it, Node runs it once on a small document (document.mjs) and what it draws is the text of the page (draw.mjs),
// kept until the page changes (cache.mjs). Two more programs are compiled once for all pages: shell/frame.fletx draws what
// surrounds the text, in the language of the reader (locales.mjs), and shell/bloc.fletx draws the blocks of code. finish.mjs
// puts the three together, and shared.mjs writes the few files all pages share.
//
// So a page is whole in its HTML, a page that changed is the only one compiled again, and a change of the frame writes
// every page again without compiling one. With no page named, the whole site is built in every language, with what machines
// read of it (machines.mjs), and coverage/check.mjs is run too. The settings of the site are in settings.json.
//
// Options:
//   --frog <frog>       the frog to compile with (else FROG, else "frog")
//   --out <folder>      where the site is written (default: site-out beside the repository's Site/)
//   --lang <languages>  "en", "en,fr,ar" or "all" (default: en for the pages that are named, all for the whole site)
//   --jobs <n>          how many pages frog compiles at once (default: 1)
//   --check             also runs every example of the pages, and compares what it prints with what its folder says
//   --phrases <what>    "refuse" the pages that hold a phrase of data/jamais.json, or "list" them (default: settings.json)
//   --ribbit <folder>   a Git clone of Ribbit, elsewhere than where project.pad says (or FROGLET_RIBBIT)
//   --lilyframe <folder>  a Git clone of LilyFrame, elsewhere than beside Ribbit's (or FROGLET_LILYFRAME)
//   --page <folder>     Froglet for a page, made by design/page-compiler/build.sh: a reader can change and run the code of
//                       the pages, and each example that is wrong on purpose shows what frog says of it (or FROGLET_PAGE)
//   --desk <folder>     Ribbit over a page, made by design/ribbit-overlay/build.sh (or FROGLET_DESK)
//   --cache <folder>    where a build keeps what the next one can use again (default: Site/.cache, which Git ignores)
//   --fresh             uses nothing an earlier build kept
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { Cache, Made, hash, writeFile } from "./cache.mjs";
import { draw } from "./draw.mjs";
import { escapeAttribute, escapeText, parse, serialize } from "./document.mjs";
import { codeBlock, exampleBlock, filesOf, readExample, runExample, spokenIn } from "./examples.mjs";
import { extract } from "./extract.mjs";
import { finish } from "./finish.mjs";
import { Locales, fromLine, pageHash } from "./locales.mjs";
import { addressOf, headLinks, llms, robots, sitemap } from "./machines.mjs";
import { markdown, markdownExample } from "./markdown.mjs";
import { Pages } from "./pages.mjs";
import { InPage } from "./inpage.mjs";
import { installCommands, leftFromBefore, phraseFinder } from "./phrases.mjs";
import { Stage, addModules, load, neededBy } from "./programs.mjs";
import { checkWords, readWords, searchIndex } from "./search.mjs";
import { readSettings } from "./settings.mjs";
import { Shared } from "./shared.mjs";

const started = performance.now();
const tools = path.dirname(fileURLToPath(import.meta.url));
const site = path.resolve(tools, "..");
const say = (line) => process.stdout.write(line + "\n");
const stop = (message) => {
    process.stderr.write(message + "\n");
    process.exit(1);
};
/** What a file of Site/ says is wrong with itself stops the build in its own words. */
const orStop = (work) => { try { return work(); } catch (error) { return stop(error.message); } };

const settings = orStop(() => readSettings(site));
const args = process.argv.slice(2);
const option = (name, fallback) => {
    const at = args.indexOf(name);
    return at < 0 ? fallback : args.splice(at, 2)[1] ?? stop(`${name} needs a value`);
};
const flag = (name) => args.includes(name) && Boolean(args.splice(args.indexOf(name), 1));
const frogGiven = option("--frog", process.env.FROG ?? "frog");
const frog = /[\\/]/.test(frogGiven) ? path.resolve(frogGiven) : frogGiven;
const out = path.resolve(option("--out", path.join(site, "..", "site-out")));
const langGiven = option("--lang", "");
const jobs = Number(option("--jobs", "1"));
const phrases = option("--phrases", settings.phrases);
const pageGiven = option("--page", process.env.FROGLET_PAGE ?? "");
const deskGiven = option("--desk", process.env.FROGLET_DESK ?? "");
const ribbitGiven = option("--ribbit", process.env.FROGLET_RIBBIT ?? "");
const lilyGiven = option("--lilyframe", process.env.FROGLET_LILYFRAME ?? "");
const cacheFolder = path.resolve(option("--cache", path.join(site, ".cache")));
const check = flag("--check");
const fresh = flag("--fresh");
const unknown = args.find((word) => word.startsWith("--"));
if (unknown) stop(`${unknown} is not an option of this build: the first lines of Site/tools/build.mjs list them`);
if (!["list", "refuse"].includes(phrases)) stop('--phrases is "list" or "refuse"');
const whole = args.length === 0;
const source = settings.languages[0];
const languages = langGiven === "all" || (!langGiven && whole) ? settings.languages : (langGiven || source).split(",");
for (const language of languages) if (!settings.languages.includes(language)) stop(`${language} is not a language of the site: Site/tools/settings.json lists them`);
const everyLanguage = settings.languages.every((language) => languages.includes(language));

// ---- The frog, and the sources it needs beside its own

const version = spawnSync(frog, ["--version"], { encoding: "utf8" });
if (version.status !== 0) stop(`${frog} does not answer --version: name a frog with --frog.\n${version.error?.message ?? version.stderr}`);
/** The number beside the name, in the top bar: the one of settings.json, else what this frog says of itself. */
settings.version ??= /\d+\.\d+\.\d+/.exec(version.stdout)?.[0] ?? stop(`${frog} --version gives no number: ${version.stdout.trim()}`);
// The frog written in Froglet runs an example as a native program, its only engine: --check needs what frog doctor asks for.
const selfHosted = version.stdout.includes("native Froglet") || version.stdout.includes("selfhost");
if (check && selfHosted) {
    const doctor = spawnSync(frog, ["doctor"], { encoding: "utf8" });
    if (!doctor.stdout.includes("Status: OK")) stop(`--check runs the examples, which this frog cannot do here:\n${doctor.stdout}${doctor.stderr}`);
}
const frogFile = [frog, ...(process.env.PATH ?? "").split(path.delimiter).map((folder) => path.join(folder, frog))].find((file) => fs.existsSync(file));
const frogHash = hash(frogFile ? fs.readFileSync(frogFile) : version.stdout);

// Two projects that the site is made with, each at this commit whatever its clone has checked out. To take a newer one,
// change its commit here. Ribbit's tokenizer gives the code of every page its colours; LilyFrame's lily.app.strings makes
// functions of the texts of the interface.
const ribbitCommit = "ab53860920bed39eed0d923643c813ee92faef58";
const lilyCommit = "3fb791291564888c5c6ff2e99b77b0ef117f653a";
/** A clone that has a commit: the folder that is given, else the one beside this repository, and in a worktree beside the
 *  main checkout too. */
function clone(name, commit, given, optionName) {
    const git = (folder, ...words) => spawnSync("git", ["-C", folder, ...words], { encoding: "utf8" });
    const named = /frogengine\.ribbit \{ path = "([^"]+)" \}/.exec(fs.readFileSync(path.join(site, "project.pad"), "utf8"))?.[1];
    if (!named) stop("project.pad does not name Ribbit's folder: frogengine.ribbit { path = \"…\" }");
    const beside = name === "Ribbit" ? named : path.join(path.dirname(named), name.toLowerCase());
    const [common, prefix] = String(git(site, "rev-parse", "--path-format=absolute", "--git-common-dir", "--show-prefix").stdout ?? "").split("\n");
    const folders = given ? [path.resolve(given)] : [...new Set([path.resolve(site, beside), ...(common ? [path.resolve(path.dirname(common), prefix, beside)] : [])])];
    return folders.find((folder) => git(folder, "cat-file", "-e", commit + "^{commit}").status === 0)
        ?? stop(`no clone of ${name} has the commit ${commit}, looked for in ${folders.join(" and ")}: clone or fetch it there, or pass ${optionName} <folder>`);
}

// ---- The pages to build

const locales = orStop(() => new Locales(site, settings.languages));
/** The site in each language that is built, and in English, which the others show where they have no translation. */
const sites = new Map([...new Set([source, ...languages])].map((language) => [language, orStop(() => new Pages(site, locales, language))]));
const english = sites.get(source);
const wanted = whole ? english.list.map((page) => page.id).filter((id) => english.written(id)) : [...new Set(args)];
for (const id of wanted) {
    if (!english.byId.has(id)) stop(`${id} is not a page of the site: coverage/pages.tsv lists them`);
    if (!english.written(id)) stop(`${id} is planned, not written: there is no ${path.relative(process.cwd(), english.source(id))}`);
}
/** A page's name in what the build says: "std/json", or "fr/std/json" for what concerns another language alone. */
const nameOf = (language, id) => (language === source ? id : `${language}/${id}`);
/** What went wrong, by page: a page with a problem is not written, and the build fails. */
const refused = new Map();
const refuse = (name, found, problems = refused) => {
    if (found.length === 0) return;
    if (!problems.has(name)) problems.set(name, []);
    problems.get(name).push(...found);
    for (const problem of found) process.stderr.write(`\n${name}: ${problem}\n`);
};

// ---- The programs, each kept until something it is made of changes

const cache = new Cache(cacheFolder, frogHash);
const shell = path.join(site, "shell");
const read = (...parts) => fs.readFileSync(path.join(...parts), "utf8");
const seconds = (from) => `${((performance.now() - from) / 1000).toFixed(1)} s`;
let stageMade = null;
const stage = () => (stageMade ??= new Stage(site, frog));
/** A style sheet's names without its values: a program holds the first, unless it reads the tokens. */
const outline = (moss) => moss.replace(/\/\/.*$/gm, "").replace(/[^{};\n]*(?=[;}\n])/g, "").replace(/\s+/g, " ");
function sourcesOf(text, folder) {
    const files = [...neededBy(shell, text, folder)];
    const readsTokens = [text, ...files.map(([, source]) => source)].some((source) => /\btokens\(\)/.test(source));
    return files.map(([file, source]) => [path.relative(shell, file), file.endsWith(".moss") && !readsTokens ? outline(source) : source]);
}
/** Puts what frog wrote in the cache, in place of what an older source gave: a folder is named <program>-<key>. */
function keep(from, to, key) {
    const name = path.basename(to).slice(0, -key.length);
    fs.mkdirSync(path.dirname(to), { recursive: true });
    for (const old of fs.readdirSync(path.dirname(to))) if (old.slice(0, -key.length) === name) fs.rmSync(path.join(path.dirname(to), old), { recursive: true, force: true });
    fs.cpSync(from, to, { recursive: true });
}

/**
 * The texts of the interface as a module of the shell, strings.fletx, with the plural rules it calls. lily.app.strings
 * writes it, once for each change of Site/locales/, and refuses a text that is missing or that cannot be read.
 */
async function stringsModule() {
    const data = JSON.stringify(locales.files());
    const key = hash(frogHash, lilyCommit, read(tools, "programs.mjs"), read(tools, "texts.flet"), data);
    const folder = path.join(cache.folder, "programs", `strings-${key}`);
    if (fresh || !fs.existsSync(path.join(folder, "strings.fletx"))) {
        const at = performance.now();
        addModules(stage(), clone("LilyFrame", lilyCommit, lilyGiven, "--lilyframe"), lilyCommit, { "packages/lily.app/app": "lily/app" });
        stage().write("shell/texts.flet", read(tools, "texts.flet"));
        const made = await stage().shell("texts", ["writeStrings"]);
        if (made.why) stop(`tools/texts.flet does not compile:\n${made.why}`);
        const { said, module } = JSON.parse(await (await load(path.join(made.folder, "main"))).call("writeStrings", data));
        // A language without a translation yet lacks its own plurals: that is said when somebody translates it.
        const about = (one) => /'([a-z]\w*(?:\.\w+)+)'/.exec(one.message)?.[1];
        const heard = said.filter((one) => one.severity === "error" || (about(one) && locales.state(/locales\/([\w-]+)\.json/.exec(one.file)?.[1] ?? source, about(one)) !== "todo"));
        for (const one of heard) process.stderr.write(`${one.file}: ${one.code}: ${one.message}. ${one.help}\n`);
        if (heard.some((one) => one.severity === "error")) stop("The texts of the interface are not right, above.");
        const files = stage().file("out/strings");
        fs.mkdirSync(files, { recursive: true });
        fs.writeFileSync(path.join(files, "strings.fletx"), module);
        fs.cpSync(stage().file("shell/lily/app/plural.flet"), path.join(files, "plural.flet"));
        keep(files, folder, key);
        say(`wrote the texts of ${locales.codes.length} languages in ${seconds(at)}`);
    }
    return { folder, key };
}
let stringsMade = null;

/** A program of the shell, compiled once for every page: its folder, and the key it was made from. */
async function shellProgram(name, functions, ribbit = false) {
    const text = read(shell, `${name}.fletx`);
    const strings = /^\s*(?:include|import)\s+strings\b/m.test(text) ? await (stringsMade ??= stringsModule()) : null;
    const key = hash(frogHash, read(tools, "programs.mjs"), text, [...neededBy(shell, text).values()], functions, ribbit ? ribbitCommit : "", strings?.key ?? "");
    const folder = path.join(cache.folder, "programs", `${name}-${key}`);
    if (fresh || !fs.existsSync(path.join(folder, "main.js"))) {
        const at = performance.now();
        if (ribbit) addModules(stage(), clone("Ribbit", ribbitCommit, ribbitGiven, "--ribbit"), ribbitCommit, { ribbit: "frogengine/ribbit", styles: "frogengine/styles" });
        if (strings) {
            stage().write("shell/strings.fletx", read(strings.folder, "strings.fletx"));
            stage().write("shell/lily/app/plural.flet", read(strings.folder, "plural.flet"));
        }
        const made = await stage().shell(name, functions);
        if (made.why) stop(`shell/${name}.fletx does not compile:\n${made.why}`);
        keep(made.folder, folder, key);
        say(`compiled shell/${name}.fletx in ${seconds(at)}`);
    }
    // Loaded at its first call: a build where no block of code changed has no use for the program that draws them.
    let program;
    return { folder, key, call: async (...words) => (await (program ??= load(path.join(folder, "main")))).call(...words) };
}

// ---- 1. The text of each page, in the languages it has

const drawTools = ["document.mjs", "programs.mjs", "names.mjs", "draw.mjs"].map((name) => read(tools, name));
const sourceKey = (text, folder) => hash(frogHash, drawTools, text, sourcesOf(text, folder));

// Markup trims text as JSX does: a line break and the blanks around it vanish, and two lines of text are joined by one
// space. So "named\n<code>x</code>" reads "namedx". Gives the lines (1-based) where running text meets an inline element
// across a line break.
const inline = "code|strong|em|b|i|a|kbd|Term|Xref|Diag|Words";
function lostSpaces(source) {
    const lines = source.split(/\r?\n/).map((line) => line.trim());
    const startsInline = new RegExp(`^<(${inline})[\\s>/]`);
    // Text after the element on the same line ("</code>, the") begins a text node, whose lines are joined by a space.
    const endsInline = new RegExp(`(</(${inline})>|<(${inline})\\b[^<>]*/>)$`);
    const isText = (line) => line.length > 0 && !line.startsWith("<") && !line.startsWith("{") && !line.startsWith("//") && !/[;{}]$/.test(line);
    // A sentence may end its line with ";", and so does a line of the program: that one has no markup before it.
    const isProgram = (line) => /[{}]$/.test(line) || line.startsWith("//") || (line.endsWith(";") && (/^(import|include|return|const|var|fun|export)\b/.test(line) || line === ";" || /[)\]"]\s*;$/.test(line) || /^<\/\w+>;$/.test(line)));
    const endsText = (line) => line.length > 0 && !/>$/.test(line) && !isProgram(line);
    const found = [];
    for (let at = 1; at < lines.length; at++) {
        if (startsInline.test(lines[at]) && endsText(lines[at - 1])) found.push(at + 1);
        else if (endsInline.test(lines[at - 1]) && isText(lines[at])) found.push(at);
    }
    return found;
}

const phrasesOf = await phraseFinder(site);
const notYet = settings.languages.map((language) => locales.text(language, "install.notYet"));
/** The phrases that a build only lists: [{ name, line, words, instead }]. */
const listed = [];
/** What a file says that no text of the site may say: the problems that refuse it. name is what the build calls it. */
function wrongWords(name, file) {
    const text = fs.readFileSync(file, "utf8");
    const found = installCommands(text).map(({ line, words }) => `line ${line}: "${words}" is an install command written by hand: write <Install/>, which says what tools/settings.json says (release)`);
    if (settings.release) found.push(...leftFromBefore(text, notYet).map(({ line }) => `line ${line}: it says by hand that ${settings.name} cannot be installed, and it can (tools/settings.json, release): write <Install/>`));
    for (const { line, words, why, instead } of phrasesOf(file)) {
        if (phrases === "refuse") found.push(`line ${line}: "${words}". ${why} Say: ${instead}`);
        else listed.push({ name, line, words, instead });
    }
    return found;
}

/** What is drawn of each page, by nameOf(the language of its words, its id): { html, facts, key }. */
const texts = new Map();
let compiled = 0;
/** An application that also speaks the language of the page is shown in it: its id ends with "@fr" (examples.mjs). */
function inWords(drawn, language) {
    if (language === source) return drawn;
    const spoken = (id) => id.replace(/^[^#]+/, (own) => (spokenIn(site, own, language) ? `${own}@${language}` : own));
    return { html: drawn.html.replace(/(?<= data-example=")[^"]+/g, spoken), facts: { ...drawn.facts, examples: drawn.facts.examples.map(spoken) } };
}
/** Draws a page in a language it has: the English one, or its translation, which keeps the addresses of its sections. */
async function text(language, id) {
    const pages = sites.get(language);
    const name = nameOf(language, id);
    const file = path.join(language === source ? pages.content : pages.translations, id + ".fletx");
    const original = language === source ? null : texts.get(id) ?? drawnBefore(id);
    const page = fs.readFileSync(file, "utf8");
    const key = hash(sourceKey(page, path.dirname(file)), original?.facts.sections ?? "");
    const kept = fresh ? null : cache.read("pages", name, key);
    const wrong = wrongWords(name, file);
    if (kept) {
        texts.set(name, { ...inWords(kept, language), key });
        return refuse(name, wrong);
    }
    const found = [...wrong, ...lostSpaces(page).map((line) => `line ${line}: an inline element starts or ends a line of running text; markup drops the line break there, and the space with it: move the break between two words`)];
    for (const term of new Set([...page.matchAll(/<Term\s+id="([^"]+)"/g)].map((match) => match[1]))) {
        if (!pages.glossary.has(term)) found.push(`<Term id="${term}"> has no entry in coverage/glossary.tsv (add it: node Site/tools/glossary.mjs --add <file>)`);
    }
    if (found.length > 0) return refuse(name, found);
    const at = performance.now();
    const made = await stage().page(`content/${language}/${id}.fletx`, page);
    compiled++;
    if (made.why) return refuse(name, [`it does not compile\n${made.why}`]);
    let drawn;
    try {
        drawn = await draw(made.program, id, original);
    } catch (error) {
        return refuse(name, [`its program stopped while it drew the page: ${error.message}`]);
    }
    fs.rmSync(path.dirname(made.program), { recursive: true });
    if (drawn.problems.length > 0) return refuse(name, drawn.problems);
    const value = { html: drawn.html, facts: drawn.facts };
    cache.write("pages", name, key, value);
    texts.set(name, { ...inWords(value, language), key });
    say(`drew ${language}/${id} in ${seconds(at)}`);
}
/** An English page that this run does not draw, if an earlier one did and it has not changed since. */
const before = new Map();
function drawnBefore(id) {
    if (!before.has(id)) {
        const page = english.source(id);
        const key = hash(sourceKey(fs.readFileSync(page, "utf8"), path.dirname(page)), "");
        const kept = cache.read("pages", id, key);
        before.set(id, kept && { ...kept, key });
    }
    return before.get(id);
}
async function each(list, work) {
    const queue = [...list];
    await Promise.all(Array.from({ length: Math.max(1, jobs) }, async () => { for (let one = queue.shift(); one; one = queue.shift()) await work(one); }));
}
await each(wanted, (id) => text(source, id));
const toTranslate = languages.filter((language) => language !== source).flatMap((language) => wanted.filter((id) => sites.get(language).translated.has(id)).map((id) => [language, id]));
await each(toTranslate, ([language, id]) => text(language, id));
/** A translation says from which English text it was made: pages whose English has changed since, by language. */
const outdated = new Map();
for (const [language, id] of toTranslate) {
    const made = fromLine.exec(fs.readFileSync(path.join(sites.get(language).translations, id + ".fletx"), "utf8"))?.[1];
    if (made === pageHash(fs.readFileSync(english.source(id), "utf8"))) continue;
    outdated.set(language, [...(outdated.get(language) ?? []), id]);
}
for (const pages of sites.values()) for (const [id, { facts }] of texts) if (facts.wordless) pages.wordless.add(id);

// ---- 2. The blocks of code, and the files that all pages share

const frame = await shellProgram("frame", ["setSite", "drawFrame", "drawBookContents", "drawSearch", "drawInstall"]);
/** What a site does itself to a block, before and after it is drawn: shell/blocks.mjs, ready(data) and dress(block, data). Ribbit
 *  then colours nothing. */
const dresser = path.join(shell, "blocks.mjs");
const own = fs.existsSync(dresser) ? await import(pathToFileURL(dresser).href) : null;
const bloc = await shellProgram("bloc", own ? ["drawBlock"] : ["drawBlock", "colour"], !own);
/** The folders that make the code of the pages live. Without them it is read, and that is all. */
const folderOf = (given, file, name) => {
    if (!given) return "";
    return fs.existsSync(path.join(given, file)) ? path.resolve(given) : stop(`${name} ${given}: there is no ${file} in it`);
};
const page = folderOf(pageGiven, "froglet-page.js", "--page");
const desk = folderOf(deskGiven, "ribbit-ide.js", "--desk");
if (!page) say("Without --page, the code of the pages cannot be changed or run.");
const inPage = page && new InPage(page);
const pageKey = page && hash(read(tools, "inpage.mjs"), ...["compiler.js", "froglet-run.js", "frog.js"].map((name) => read(page, name)));
/** What each example does in a page, by its id (inpage.mjs). */
const answers = new Map();
async function answerOf(id) {
    // An application is not run for what it prints.
    if (!page || answers.has(id) || example(id).meta?.folder) return;
    const { files, expected, meta } = example(id);
    const key = hash(pageKey, files, expected, meta);
    let answer = fresh ? null : cache.read("answers", id, key);
    if (!answer) cache.write("answers", id, key, answer = await inPage.of(example(id)));
    answers.set(id, answer);
}
/**
 * What the window of an application in Froglet shows: frog makes it here, from the files that the page shows, with the command that
 * the page gives (example.json, run), in a folder that has no project above it, as at the reader's. Kept until one of them or the
 * frog changes.
 */
function windowOf({ id, side, language, name, files, others, command = `frog build --target web ${name} -o out` }) {
    const to = /\s(?:-o|--output)\s+([\w-]+)\s*(?=\s-|$)/.exec(command)?.[1];
    if (!to) return { why: `"${command}" does not say where frog writes: -o out, a folder beside ${name}` };
    const key = hash(frogHash, name, files, others, command);
    const kept = path.join(cache.folder, "windows", `${[id.replaceAll("/", "~"), side, language].filter(Boolean).join(".")}-${key}`);
    if (fresh || !fs.existsSync(kept)) {
        const at = performance.now(), place = fs.mkdtempSync(path.join(os.tmpdir(), "window-"));
        for (const [file, data, kind] of [...files.map((one) => [one.name, one.text, "utf8"]), ...others.map((one) => [one.name, one.data, "base64"])]) {
            fs.mkdirSync(path.dirname(path.join(place, name, file)), { recursive: true });
            fs.writeFileSync(path.join(place, name, file), data, kind);
        }
        const made = spawnSync(frog, command.split(/\s+/).slice(1), { cwd: place, encoding: "utf8", timeout: 60_000 });
        if (made.status === 0) keep(path.join(place, to), kept, key);
        fs.rmSync(place, { recursive: true, force: true });
        if (made.status !== 0) return { why: `${command}\n${`${made.stdout ?? ""}${made.stderr ?? ""}${made.error?.message ?? ""}`.replaceAll(`/private${place}/`, "").replaceAll(`${place}/`, "").trim()}` };
        say(`made the window of ${id}${language && ` (${language})`} in ${seconds(at)}`);
    }
    // With the compiler in the page, a reader can change such an application, and its window follows.
    return { folder: to, live: Boolean(page), ...filesOf(kept) };
}
const examples = new Map();
const example = (id) => {
    if (!examples.has(id)) examples.set(id, readExample(site, id, windowOf));
    return examples.get(id);
};
const shared = new Shared(out);

// The licence page and the downloadable texts describe this checkout, not a dependency's pinned version.
if (wanted.includes("licence")) {
    const documents = {
        scope: "LICENSE",
        copyleft: "LICENSES/AGPL-3.0-only.txt",
        community: "LICENSES/Community.md",
        "enterprise-terms": "LICENSES/Enterprise.md",
        exclusions: "LICENSES/EXCLUSIONS.md",
        contributor: "CLA.md",
        "corporate-contributor": "LICENSES/Corporate-CLA.md",
    };
    const local = path.resolve(site, "../..");
    const release = fs.existsSync(path.join(local, "LICENSE")) ? local : lilyGiven;
    for (const [key, source] of Object.entries(documents)) {
        const original = release && path.join(release, source);
        if (!original || !fs.existsSync(original)) stop(`Missing ${source} for the licence page. Build from the release checkout or pass --lilyframe <folder>.`);
        const target = "legal/" + path.basename(source).replace(/(\.md|\.txt)$/, "") + ".txt";
        settings.links[key] = target;
        writeFile(path.join(out, target), fs.readFileSync(original));
    }
}

/** A program that a page holds (<Live>): how it starts, and the address of its script. */
const screens = new Map();
async function screen(id) {
    const { problems: found, files, folder } = example(id);
    if (found.length > 0) return { why: found.join("; ") };
    if (!files.some((file) => file.name === "app.fletx")) return { why: `the example ${id} has no app.fletx: <Live> shows a screen, a file that exports App()` };
    const key = hash(frogHash, drawTools, files);
    const kept = path.join(cache.folder, "programs", `live-${id.replaceAll("/", "~")}-${key}`);
    if (fresh || !fs.existsSync(path.join(kept, "app.js"))) {
        const at = performance.now();
        const made = await stage().screen(id, files);
        if (made.why) return { why: `the example ${id} does not compile\n${made.why}` };
        keep(made.folder, kept, key);
        say(`compiled ${path.relative(site, folder)}/app.fletx in ${seconds(at)}`);
    }
    try {
        const { document } = await load(path.join(kept, "app"));
        return { html: document.body.childNodes.map((node) => serialize(node)).join(""), script: shared.live(id, kept) };
    } catch (error) {
        return { why: `the example ${id} stopped while it drew its first picture: ${error.message}` };
    }
}

const partsOf = path.join(shell, "parts");
const blockKey = hash(bloc.key, drawTools, own ? [read(dresser), ...fs.readdirSync(partsOf).sort().map((name) => read(partsOf, name))] : "");
/** The blocks of each page: { key: html }, and what is wrong with them. */
const blocks = new Map();
const dataOf = (name, code) => (name === null ? codeBlock(code) : exampleBlock(example(name), answers.get(name) ?? null, (error) => (english.codes.has(error) ? `diag:${error}` : "")));
async function drawBlocks(name, { facts }) {
    const kept = (fresh ? null : cache.read("blocks", name, blockKey)) ?? {};
    const now = {};
    const found = [];
    const wantedBlocks = [...facts.examples.map((id) => [id, null]), ...facts.codes.map((code) => [null, code])];
    for (const [id, code] of wantedBlocks) {
        if (id !== null && example(id).problems.length > 0) {
            found.push(...example(id).problems);
            continue;
        }
        if (id !== null) await answerOf(id);
        const data = dataOf(id, code);
        const key = hash(data);
        now[key] ??= kept[key];
        if (now[key]) continue;
        if (own) {
            // An application that is there in Froglet and in HTML is two blocks, one after the other: a page shows one of them.
            const sides = [];
            for (const side of data.sides ?? [data]) {
                const block = await bloc.call("drawBlock", JSON.stringify(own.ready(side)));
                const wrong = own.dress(block, side);
                if (wrong) found.push(`the block ${id ?? JSON.stringify(data.files[0].text.slice(0, 40))}: ${wrong}`);
                else sides.push(serialize(block));
            }
            if (sides.length === (data.sides ?? [data]).length) now[key] = sides.join("");
            continue;
        }
        const block = await bloc.call("drawBlock", JSON.stringify(data));
        now[key] = serialize(block);
        // What a reader sees, copies and edits is the file itself, whatever its colours.
        const shown = parse(now[key]).querySelectorAll("pre[data-file]").map((pre) => pre.textContent);
        if (data.files.some((file, at) => file.text !== shown[at])) found.push(`the block ${id ?? JSON.stringify(data.files[0].text.slice(0, 40))} does not show its code as it is written`);
    }
    if (Object.keys(now).join() !== Object.keys(kept).join()) cache.write("blocks", name, blockKey, now);
    for (const id of facts.live) {
        if (!screens.has(id)) screens.set(id, await screen(id));
        if (screens.get(id).why) found.push(screens.get(id).why);
    }
    blocks.set(name, now);
    refuse(name, found);
}
for (const [name, drawn] of texts) await drawBlocks(name, drawn);
// The commands of <Install/>, which are in no page's text.
await drawBlocks("install", { facts: { examples: [], codes: settings.release?.commands.map((command) => command.text) ?? [], live: [] } });
if (inPage) await inPage.close();

const names = shared.forPages({ shell, home: path.join(site, "home"), frame: frame.folder, bloc: bloc.folder, codes: english.codes, page, needs: settings.compiler, desk, source });
if (settings.icon) names.icon = shared.drawing("icon.svg", path.join(site, settings.icon));
if (settings.preview && fs.existsSync(path.join(site, settings.preview))) names.preview = shared.share("preview.png", fs.readFileSync(path.join(site, settings.preview)));

// ---- 3. What the search and the descriptions read of the pages

const extractKey = hash(read(tools, "extract.mjs"), read(tools, "document.mjs"));
const extracted = new Map();
/** What is known of a page in the language of its words: { facts, text }, null when nobody has drawn it here. */
function known(words, id) {
    const language = english.wordless.has(id) ? source : words;
    const name = nameOf(language, id);
    if (!extracted.has(name)) {
        const drawn = texts.get(name) ?? (language === source ? drawnBefore(id) : cache.read("pages", name, keyOfTranslation(language, id)));
        if (!drawn) extracted.set(name, null);
        else {
            const key = hash(extractKey, drawn.html);
            let text = fresh ? null : cache.read("texts", name, key);
            if (!text) cache.write("texts", name, key, text = extract(drawn.html));
            extracted.set(name, { facts: drawn.facts, text });
        }
    }
    return extracted.get(name);
}
function keyOfTranslation(language, id) {
    const file = path.join(sites.get(language).translations, id + ".fletx");
    return hash(sourceKey(fs.readFileSync(file, "utf8"), path.dirname(file)), drawnBefore(id)?.facts.sections ?? "");
}
/** The description of a page, in the language of its words. One without words of its own is described by its first text. */
function describe(language, id) {
    const page = known(language, id);
    if (!page) return "";
    if (page.text.description) return page.text.description;
    const first = /data-words="([^"]+)"/.exec((texts.get(id) ?? drawnBefore(id))?.html ?? "")?.[1];
    return first ? locales.say(language, first) : "";
}
const searchWords = orStop(() => readWords(site));
const indexes = new Map();
for (const language of languages) {
    const pages = sites.get(language);
    indexes.set(language, shared.index(language, searchIndex(pages, (id) => known(pages.wordsOf(id), id), searchWords)));
}
const words = checkWords(searchWords, english, (id) => known(source, id)?.facts.ids ?? null);

// ---- 4. Each page in each language: the frame, the links, the head, and the file

const template = read(shell, "page.html");
const up = (id) => "../".repeat(id.split("/").length);
const planned = new Map();
const made = new Made(cache, out);
const finishTools = ["document.mjs", "finish.mjs", "pages.mjs", "machines.mjs", "markdown.mjs", "locales.mjs", "french.mjs", "code-language.mjs"].map((name) => read(tools, name));
let written = 0;
let unchecked = 0;
let there = 0;
/** The sections a page has, "" being the page itself; null when nobody has drawn it here. */
const sectionsOf = (language, id) => known(language, id)?.facts.ids ?? null;

/** The languages that have words of their own for a page. */
const translatedIn = (id) => (language) => language === source || english.wordless.has(id) || (sites.get(language)?.translated.has(id) ?? fs.existsSync(path.join(site, "content", language, id + ".fletx")));
const drawnFor = (pages, id) => texts.get(nameOf(pages.wordless.has(id) ? source : pages.wordsOf(id), id));

/** The texts of the scripts of the home page: those of locales/ whose key starts with "home.", without that beginning. */
const homeWords = (language) => JSON.stringify(Object.fromEntries(Object.keys(locales.interface).filter((key) => key.startsWith("home.")).map((key) => [key.slice(5), locales.text(language, key)]))).replaceAll("<", "\\u003c");

/** A page like the home page may have a folder of its own, Site/<name>, which its element names: data-scripts="<name>". It holds
 *  a page.js and a style.css. */
const ownFolders = new Map();
const ownFolder = (html) => {
    const name = /^\s*<div[^>]*\sdata-scripts="([\w-]+)"/.exec(html)?.[1] ?? "";
    if (name && !ownFolders.has(name)) ownFolders.set(name, shared.folder(name, path.join(site, name)));
    return name && ownFolders.get(name);
};

/** A picture that a page shows, "picture:" and its way from Site/: its place in <out>/, and the size of a PNG. */
const pictures = new Map();
function picture(name) {
    if (!pictures.has(name)) {
        const from = path.join(site, ...name.split("/"));
        const bytes = fs.existsSync(from) ? fs.readFileSync(from) : null;
        const size = bytes?.toString("latin1", 1, 4) === "PNG" ? { width: bytes.readUInt32BE(16), height: bytes.readUInt32BE(20) } : {};
        pictures.set(name, bytes ? { place: shared.share(`pictures/${path.basename(name)}`, bytes), ...size } : { why: `there is no picture ${name}` });
    }
    return pictures.get(name);
}

/** Writes a page. at is its place in <out>/; root is set for one that is served at another address than its own. */
async function writePage(language, id, at = `${language}/${id}.html`, root = "") {
    const pages = sites.get(language);
    const name = nameOf(language, id);
    const file = path.join(out, at);
    const drawn = drawnFor(pages, id);
    const lang = pages.wordsOf(id);
    if (!drawn || refused.has(id) || refused.has(nameOf(lang, id))) {
        // A page that fails leaves no older copy of itself behind.
        fs.rmSync(file, { force: true });
        return;
    }
    there++;
    const mine = { ...blocks.get("install"), ...blocks.get(nameOf(pages.wordless.has(id) ? source : lang, id)) };
    const facts = { ...drawn.facts, outdated: lang === language && (outdated.get(language)?.includes(id) ?? false) };
    const exists = translatedIn(id);
    const title = pages.title(id, lang);
    const description = describe(lang, id);
    const way = (place) => place && (root ? root + place : up(id) + place);
    const own = lang === language && !facts.wordless;
    const lost = Boolean(root) && id === "404";
    const files = {
        icon: way(names.icon), preview: names.preview && `${settings.address}/${names.preview}`,
        markdown: facts.wordless ? "" : root ? `${root}${lang}/${id}.md` : `${up(id)}${lang}/${id}.md`,
    };
    const fill = {
        lang: language, dir: locales.direction(language), lost: lost ? " data-lost" : "",
        title: escapeText(id === "index" ? locales.text(lang, "home.title") : `${title} | ${settings.name}`), theme: settings.theme, description: escapeAttribute(description),
        links: headLinks({ settings, pages, id, title: id === "index" ? locales.text(lang, "home.title") : title, description, translatedIn: exists, files, hidden: facts.wordless }),
        // The first page of the site is the English one: whoever has chosen another language is taken to it.
        door: root && id === "index" ? ` const language = localStorage.getItem("language"); if (${JSON.stringify(settings.languages.slice(1))}.includes(language)) location.replace(${JSON.stringify(root)} + language + "/index.html" + location.search + location.hash);` : "",
        light: facts.home ? ' data-light data-theme="light"' : "",
        // The home page has a style sheet, texts and scripts of its own (Site/home).
        home: ownFolder(drawn.html) ? `<link rel="stylesheet" href="${way(ownFolder(drawn.html))}style.css">\n<script type="module" src="${way(ownFolder(drawn.html))}page.js"></script>\n` : facts.home ? `<link rel="stylesheet" href="${way(names["home.css"])}">\n<script type="application/json" data-home-words>${homeWords(lang)}</script>\n<script type="module" src="${way(names["home/"])}page.js"></script>\n` : "",
        index: way(indexes.get(language)), root: root || up(id),
        ...Object.fromEntries(Object.entries(names).map(([key, place]) => [key, way(place)])),
    };
    const programs = facts.live.map((one) => screens.get(one));
    // The pictures of the page, and the files of its own folder.
    const shows = [...drawn.html.matchAll(/"picture:([^"]+)"/g)].map(([, one]) => picture(one));
    const asked = (address) => {
        const [, kind, one] = /^(\w+):(.*)$/.exec(address);
        if (kind === "picture") return picture(one).why ? picture(one) : { ...picture(one), to: way(picture(one).place) };
        const folder = ownFolder(drawn.html);
        return folder && fs.existsSync(path.join(out, folder, one.replace(/[?#].*$/, ""))) ? { to: way(folder) + one } : { why: `there is no file ${one} in the folder that data-scripts names` };
    };
    const key = hash(finishTools, frame.key, siteKeys.get(language), template, fill, drawn.key, mine, programs.map((program) => program.script), JSON.stringify(pages.pageData(id, facts, exists)), root, settings.links, shows);
    let done = fresh ? null : made.same(at, file, key);
    if (!done) {
        const live = (one) => { const program = screens.get(one); return program.why ? null : { html: program.html, script: way(program.script) }; };
        const block = (figure) => mine[hash(dataOf(figure.getAttribute("data-example"), figure.getAttribute("data-code")))] ?? null;
        let whole;
        try {
            await speak(language);
            whole = await finish(id, { html: drawn.html, facts }, { pages, frame, block, live, translatedIn: exists, root, links: settings.links, file: asked });
        } catch (error) {
            fs.rmSync(file, { force: true });
            return refuse(name, [`the page could not be put together: ${error.message}`]);
        }
        // A link to a section: it must be there. Those of a page that this run did not draw are known when an earlier one did.
        const missing = new Set();
        let blind = 0;
        for (const { to, section } of whole.links) {
            const ids = sectionsOf(pages.wordsOf(to), to);
            if (!ids) blind++;
            else if (!ids.includes(section)) missing.add(`it links to ${to}#${section}, and that page has no such section`);
        }
        const wrong = [...whole.problems, ...missing];
        if (wrong.length > 0) {
            fs.rmSync(file, { force: true });
            return refuse(name, wrong);
        }
        const html = template.replace(/\{([\w./-]+)\}/g, (all, one) => (one === "page" ? whole.html : fill[one] ?? stop(`shell/page.html asks for ${all}, which the build does not have`)));
        if (writeFile(file, html)) written++;
        done = made.keep(at, file, blind > 0 ? null : key, { planned: whole.planned, blind });
    }
    unchecked += done.blind;
    if (language === lang || language === source) for (const target of done.planned) planned.set(target, [...(planned.get(target) ?? []), nameOf(lang, id)]);
    if (own && !root) {
        // Register downloads even on cache hits, so cleaning shared files keeps all the links valid.
        const download = (name, bytes) => way(shared.share(`examples/${name}`, bytes));
        const readable = new Map(facts.examples.map((one) => [one, markdownExample(example(one), download)]));
        const markdownKey = hash(finishTools, drawn.key, shows, [...readable], title, settings.address, settings.links, siteKeys.get(language));
        const place = at.replace(/\.html$/, ".md");
        if (fresh || !made.same(place, path.join(out, place), markdownKey)) {
            if (writeFile(path.join(out, place), markdown(id, drawn, { pages, example: (one) => readable.get(one), links: settings.links, address: addressOf(settings, language, id), file: asked }))) written++;
            made.keep(place, path.join(out, place), markdownKey, {});
        }
    }
}
/** What every page of a language depends on: its titles, its texts, which pages are written. */
const spoken = new Map(locales.files().map((file) => [file.locale, file.messages]));
const siteKeys = new Map(languages.map((language) => {
    const pages = sites.get(language);
    return [language, hash(pages.siteData(settings), [...pages.codes], [...pages.dropped], [...pages.wordless], locales.codes.map((code) => locales.ready(code)), spoken.get(language), spoken.get(source))];
}));
/** Gives the frame the site in a language, the first time a page of it is to be drawn. */
let speaking = null;
async function speak(language) {
    if (speaking === language) return;
    await frame.call("setSite", JSON.stringify(sites.get(language).siteData(settings)));
    speaking = language;
}
for (const language of languages) {
    for (const id of wanted) await writePage(language, id);
    if (language !== source) continue;
    // Two pages are served at other addresses than their own: the first of the site, and the one that a host shows in the
    // place of a page that does not exist. Their links start from the root of the host.
    if (wanted.includes("index")) await writePage(source, "index", "index.html", settings.root);
    if (wanted.includes("404")) await writePage(source, "404", "404.html", settings.root);
}
made.save();

// ---- 5. What machines read, once the whole site is there

const shown = [...texts].filter(([name]) => english.byId.has(name)).flatMap(([id, { facts }]) => facts.examples.map((name) => ({ page: id, example: example(name) }))).filter(({ example }) => example.files);
if (whole) {
    // The manifest of every example the site shows, which the code runner's `frog examples check` runs in CI.
    const programs = shown.filter(({ example }) => !example.meta.folder);
    if (programs.length > 0) writeFile(path.join(out, "coderun-examples.json"), JSON.stringify({ version: 1, examples: programs.map(({ page, example: { meta, files, expected } }) => ({ page, ...meta, files, expected })) }, null, 2));
    const listedPages = wanted.filter((id) => !english.wordless.has(id) && !refused.has(id)).map((id) => ({ id, languages: settings.languages.filter(translatedIn(id)) }));
    writeFile(path.join(out, "sitemap.xml"), sitemap(settings, source, listedPages));
    writeFile(path.join(out, "robots.txt"), robots(settings));
    // The one page an AI agent needs first: Site/llms.txt, with the list of the pages.
    if (fs.existsSync(path.join(site, "llms.txt"))) {
        const text = llms(settings, english, read(site, "llms.txt"), (id) => describe(source, id));
        refuse("llms.txt", wrongWords("llms.txt", path.join(site, "llms.txt")));
        if (!refused.has("llms.txt")) writeFile(path.join(out, "llms.txt"), text);
    }
    if (refused.size === 0 && everyLanguage) shared.clean();
}
for (const language of languages) refuse(`locales/${language}.json`, wrongWords(`locales/${language}.json`, path.join(site, "locales", `${language}.json`)));

// ---- 6. The examples

const unbounded = [];
/** The examples that do not do what their folder says, by page: the page is written, and the build fails all the same. */
const untrue = new Map();
let ran = 0;
if (check) {
    for (const { page, example: one } of new Map(shown.map((item) => [item.example.id, item])).values()) {
        // frog runs what is a program of its own: an application (folder) opens in a window, which somebody looks at.
        if (one.meta.run === false || one.meta.folder) continue;
        // The examples about the instruction budget: a native program has none.
        if (selfHosted && one.meta.expectCodes?.includes("FLET5001")) {
            unbounded.push(one.id);
            continue;
        }
        const key = hash(frogHash, one.meta, one.files, one.expected);
        if (!fresh && cache.read("checks", one.id, key)) continue;
        const found = await runExample(frog, selfHosted, one);
        ran++;
        if (found.length === 0) cache.write("checks", one.id, key, true);
        refuse(page, found, untrue);
    }
}
// The files of coverage/ against each other and against the pages: a build of the whole site is wrong when they are.
const coverage = path.join(site, "coverage", "check.mjs");
const covered = whole && fs.existsSync(coverage) ? spawnSync(process.execPath, [coverage], { encoding: "utf8" }) : { status: 0 };

// ---- What was done

const count = (n, thing) => `${n} ${thing}${n === 1 ? "" : "s"}`;
const some = (list, most = 4) => `${list.slice(0, most).join(", ")}${list.length > most ? ` and ${list.length - most} more` : ""}`;
if (planned.size > 0) {
    say("\nPlanned, not written yet (a link to one of these shows as plain text):");
    for (const [target, from] of [...planned].sort(([a], [b]) => a.localeCompare(b))) say(`  ${target}  from ${some(from)}`);
}
if (unchecked > 0) say(`\nNot checked: ${count(unchecked, "link")} to a section of a page that was never drawn here. A build of the whole site checks them all.`);
if (unbounded.length > 0) say(`\nNot run, a native program has no instruction budget: ${unbounded.join(", ")}`);
if (listed.length > 0) {
    say(`\nPhrases that the site may not use (data/jamais.json), ${listed.length}. They do not stop this build: --phrases refuse does.`);
    for (const { name, line, words, instead } of listed) say(`  ${name}, line ${line}: "${words}". Say: ${instead}`);
}
const descriptions = new Map();
for (const id of wanted) if (texts.has(id) && !english.wordless.has(id)) descriptions.set(describe(source, id), [...(descriptions.get(describe(source, id)) ?? []), id]);
const twins = [...descriptions].filter(([, ids]) => ids.length > 1);
if (twins.length > 0) say(`\nPages with the same first sentences, so the same description:\n${twins.map(([text, ids]) => `  ${some(ids)}: ${text.slice(0, 90)}`).join("\n")}`);
if (whole && words.waiting.length > 0) say(`\nWords of coverage/search-words.tsv whose page is not written yet: ${some(words.waiting, 12)}`);
const others = languages.filter((language) => language !== source);
if (others.length > 0) {
    say("\nTo translate:");
    for (const language of others) {
        const { todo, old } = locales.left(language);
        const pages = sites.get(language);
        const without = wanted.filter((id) => !pages.translated.has(id) && !pages.wordless.has(id));
        const parts = [count(todo.interface.length, "text") + " of the interface", count(todo.titles.length, "title"), `${count(without.length, "page")} of ${wanted.length}`];
        say(`  ${language}: ${parts.join(", ")}${todo.interface.length > 0 ? " (not in the menu until its interface is translated)" : ""}`);
        const stale = [...old.interface, ...old.titles];
        if (stale.length > 0) say(`    the English has changed since: ${some(stale, 8)}`);
        for (const id of outdated.get(language) ?? []) say(`    the English page has changed since: ${id}`);
        for (const id of wanted) if (texts.get(nameOf(language, id))?.facts.otherSections) say(`    its sections are not those of the English page: ${id}`);
    }
}
if (covered.status !== 0) process.stderr.write(`\nSite/coverage/check.mjs:\n${covered.stdout}${covered.stderr}`);
if (words.problems.length > 0) process.stderr.write(`\nSite/coverage/search-words.tsv:\n${words.problems.map((line) => `  ${line}`).join("\n")}\n`);
say(`\n${there} of ${count(wanted.length * languages.length + ["index", "404"].filter((id) => languages.includes(source) && wanted.includes(id)).length, "page")}${languages.length > 1 ? ` in ${languages.length} languages` : ""}, ${compiled} compiled, ${count(written, "file")} written, ${count(shown.length, "example")}${check ? `, ${ran} run` : ""}, in ${seconds(started)}: ${out}`);
const failures = (title, found) => (found.size === 0 ? "" : `\n${title}\n${[...found].map(([id, list]) => `  ${id}: ${count(list.length, "problem")}, above`).join("\n")}\n`);
const failed = failures("The build failed. Not written:", refused) + failures("The build failed. Written, but with examples that do not do what they say:", untrue)
    + (covered.status !== 0 ? "\nThe build failed: the files of coverage/ do not agree, above.\n" : "")
    + (words.problems.length > 0 ? "\nThe build failed: words of coverage/search-words.tsv lead nowhere, above.\n" : "");
if (failed) {
    process.stderr.write(failed);
    process.exitCode = 1;
}
