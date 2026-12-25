// The files pages share, in <out>/shared/, each under a name that holds a hash of its content: a browser may keep them for
// ever, and a page always gets the ones it was written with. A page that is read loads site.css, site.js and the fonts and
// drawings it shows. What makes the code of a page live comes when a reader asks for it (shell/web/bloc.js): the folder
// froglet-<hash>, with the compiler, the runtime and the command line; painter.js, which gives a changed text its colours;
// codes.json, the page of each error code; the folder ribbit-<hash>. A program that a page holds (<Live>) comes when it is
// about to be seen (shell/web/live.js), search.js and the index of the page's language at the first search (web/site.js).
import fs from "node:fs";
import path from "node:path";
import { hash, writeFile } from "./cache.mjs";
import { bothWays, namedFonts, read, withoutUnread, write } from "./sheets.mjs";

const text = (...parts) => fs.readFileSync(path.join(...parts), "utf8");
/** A script without its comments: no line of code starts with // or /** here. */
const bare = (script) => script.replace(/^\s*\/\*\*[\s\S]*?\*\/\s*$/gm, "").replace(/^\s*\/\/.*$/gm, "").replace(/\n{2,}/g, "\n").trim() + "\n";

/**
 * A program frog wrote for a page (<name>.js and froglet-vm.js, its templates in an HTML page), as one module: the
 * templates its markup clones, which our pages do not hold, then the runtime, which so knows the types of this program
 * alone. It exports call(name, …); with shown, it does not put its App in the page but exports it, as root.
 */
function bundle(folder, name, page, shown) {
    const swap = (from, to, what) => {
        if (!from.test(what)) throw new Error(`frog writes its modules in another way than Site/tools/shared.mjs expects: there is no ${from}`);
        return what.replace(from, to);
    };
    const runtime = swap(/^export function run\(/m, "function run(", text(folder, "froglet-vm.js"));
    let module = swap(/^import \{run\} from "[^"]*froglet-vm\.js";\n/m, "", text(folder, `${name}.js`));
    if (shown) module = swap(/^"globals":\d+,.*"app":\d+/m, (line) => line.replace(/"app":\d+/, '"app":-1'), module) + '\nexport const root = call("App");\n';
    const templates = /<!--fletx-templates-->([\s\S]*?)<!--\/fletx-templates-->/.exec(text(folder, page))?.[1].trim();
    return (templates ? `document.body.insertAdjacentHTML("beforeend", ${JSON.stringify(templates)});\n` : "") + runtime + "\n" + module;
}

/**
 * The colours of the dark theme as custom properties, for web/site.css: LilyFrame writes those of the light one, and gives
 * the dark ones to each rule of docs.moss itself. Only the names that the sheet reads.
 */
function darkTokens(moss, sheet) {
    const inside = /^tokens @dark \{([\s\S]*?)^\}/m.exec(moss)?.[1] ?? "";
    const body = [...inside.matchAll(/^\s*(\w+): (.+)$/gm)].filter(([, name]) => sheet.includes(`var(--lf-${name})`)).map(([, name, value]) => `--lf-${name}: ${value.trim()};`).join(" ");
    return body && `\n:root[data-theme="dark"] { ${body} }\n@media (prefers-color-scheme: dark) { :root:not([data-theme]) { ${body} } }\n`;
}

/**
 * The style sheet of the home page, made for a page that is nothing else: here each rule is about what is inside .home
 * alone. The fonts are the site's.
 */
function homeSheet(css) {
    const inside = (head) => head.split(/,(?![^(]*\))/).map((one) => one.trim()).map((one) => (/^(:root|body)$/.test(one) ? ".home" : `.home ${one}`.replace(/^\.home main\s*>/, ".home >"))).join(",");
    const change = (rules) => rules.filter(({ head }) => head !== "@font-face").map((rule) => (rule.rules ? { ...rule, rules: rule.head.startsWith("@keyframes") ? rule.rules : change(rule.rules) }
        : rule.body && !rule.head.startsWith("@") ? { ...rule, head: inside(rule.head) } : rule));
    // A piece of code in a sentence has a ground of its own in the site; in an editor of this page it has none.
    const plain = ".home pre code{padding:0;border-radius:0;background:none;color:inherit;font:inherit}";
    return plain + write(change(read(css))).replaceAll('"JB Mono"', '"JetBrains Mono"');
}

export class Shared {
    constructor(out) {
        this.out = out;
        /** The files of this build, by their way from <out>/. */
        this.written = new Set();
    }

    /** Writes a file under a name of its content, and gives its way from <out>/. */
    share(name, content) {
        const { dir, name: stem, ext } = path.posix.parse(name);
        const place = path.posix.join("shared", dir, `${stem}.${hash(content).slice(0, 8)}${ext}`);
        writeFile(path.join(this.out, place), content);
        this.written.add(place);
        return place;
    }

    /** The index of the search in one language (search.mjs): its texts, then what is loaded first, which names them. */
    index(language, { index, texts }) {
        const name = this.share("search/texts.json", JSON.stringify(texts));
        return this.share(`search/${language}.json`, JSON.stringify({ ...index, texts: path.posix.basename(name) }));
    }

    /** A drawing, without the notes of whoever drew it. */
    drawing(name, file) { return this.share(name, text(file).replace(/<!--[\s\S]*?-->/g, "").replace(/\n\s*/g, "\n").replace(/\n+/g, "\n").trim()); }

    /** A folder whose files find each other by their names: it is the folder that has a name of its content. only names those that
     *  are taken, all of them without it. Gives its way. */
    folder(name, from, only = null) {
        const files = fs.readdirSync(from, { recursive: true, withFileTypes: true }).filter((entry) => entry.isFile() && !/^\.|\.br$/.test(entry.name))
            .map((entry) => path.relative(from, path.join(entry.parentPath, entry.name)).split(path.sep).join("/")).filter((file) => !only || only.includes(file)).sort();
        const place = `shared/${name}-${hash(...files.map((file) => [file, fs.readFileSync(path.join(from, file)).toString("latin1")])).slice(0, 8)}/`;
        for (const file of files) {
            writeFile(path.join(this.out, place + file), fs.readFileSync(path.join(from, file)));
            this.written.add(place + file);
        }
        return place;
    }

    /** The script of a program that a page holds. */
    live(id, folder) { return this.share(`live/${id.replaceAll("/", "-")}.js`, bundle(folder, "app", "app.html", true)); }

    /**
     * What every page loads, by the names page.html gives them. codes is the page of each error code. page and desk are the
     * folders that make the code of the pages live, or "" when the site is built without them; needs names the files that this site
     * takes of the first one, null for all of them.
     */
    forPages({ shell, home, frame, bloc, codes, page, needs = null, desk, source }) {
        const names = {};
        const font = (all, name) => {
            names[`fonts/${name}`] = this.share(`fonts/${name}`, fs.readFileSync(path.join(shell, "fonts", name)));
            return `url("${path.posix.relative("shared", names[`fonts/${name}`])}")`;
        };
        // What a site has of its own beside these: the modules that its scripts ask for when they are needed (shell/parts), a home page.
        const parts = path.join(shell, "parts"), painter = fs.existsSync(path.join(parts, "paint.js"));
        const drawing = (all, name) => `url("${path.posix.relative("shared", (names[`drawings/${name}`] ??= this.drawing(`drawings/${name}`, path.join(shell, "drawings", name))))}")`;
        const site = [text(shell, "fonts", "fonts.css").replace(/url\("([^"]+)"\)/g, font), text(frame, "docs.css"), text(shell, "web", "site.css").replace(/url\("drawings\/([^"]+)"\)/g, drawing) + darkTokens(text(shell, "docs.moss"), text(shell, "web", "site.css"))];
        for (const name of fs.readdirSync(path.join(shell, "fonts")).filter((name) => name.endsWith("-OFL.txt"))) {
            writeFile(path.join(this.out, "shared", "fonts", name), text(shell, "fonts", name));
            this.written.add(`shared/fonts/${name}`);
        }
        Object.assign(names, {
            "site.css": this.share("site.css", write(withoutUnread(namedFonts(bothWays(site.flatMap(read)), source)))),
            "site.js": this.share("site.js", ["site.js", "bloc.js", "live.js"].map((name) => bare(text(shell, "web", name))).join("")),
            "search.js": this.share("search.js", bare(text(shell, "web", "search.js"))),
            "painter.js": painter ? "" : this.share("painter.js", bundle(bloc, "main", "index.html", false)),
            "parts/": fs.existsSync(parts) ? this.folder("parts", parts) : "",
            "codes.json": this.share("codes.json", JSON.stringify(Object.fromEntries(codes))),
            "home.css": fs.existsSync(home) ? this.share("home.css", homeSheet(text(home, "style.css"))) : "",
            "home/": fs.existsSync(home) ? this.folder("home", home) : "",
            "froglet/": page ? this.folder("froglet", page, needs) : "",
            "ribbit/": desk ? this.folder("ribbit", desk) : "",
        });
        return names;
    }

    /** Takes away the shared files that no page asks for any more: only after the whole site is built. */
    clean() {
        const walk = (folder) => {
            for (const entry of fs.readdirSync(path.join(this.out, folder), { withFileTypes: true })) {
                const name = path.posix.join(folder, entry.name);
                if (entry.isDirectory()) walk(name);
                else if (!this.written.has(name)) fs.rmSync(path.join(this.out, name));
            }
            // A folder that has nothing left goes too.
            if (folder !== "shared" && fs.readdirSync(path.join(this.out, folder)).length === 0) fs.rmdirSync(path.join(this.out, folder));
        };
        walk("shared");
    }
}
