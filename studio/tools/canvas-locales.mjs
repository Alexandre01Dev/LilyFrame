// The Orders design has a text catalogue of its own. No layout or application source is rewritten.
import fs from "node:fs";
import path from "node:path";
import { createHash } from "node:crypto";
import { fileURLToPath } from "node:url";

const keys = [
    "pageOrders", "thisWeek", "kpiNew", "kpiToShip", "kpiReturns", "kpiRevenue", "search", "export",
    "client", "status", "total", "paid", "toShip", "returned", "order", "preparing", "shipping",
    "mug", "teapot", "prepare", "exporting"
];
const builtins = {};
for (const lang of ["fr", "en"]) {
    const labels = JSON.parse(fs.readFileSync(new URL("../locales/" + lang + ".json", import.meta.url), "utf8"));
    labels["design.export"] = lang === "fr" ? "Exporter" : "Export";
    labels["design.total"] = "Total";
    builtins[lang] = Object.fromEntries(keys.map(key => {
        const value = labels["design." + key];
        if (!value) throw new Error("Missing design label " + key);
        return [key, value];
    }));
}

function localeName(candidate) {
    if (typeof candidate !== "string" || !/^[a-z]{2,3}(-[a-z]{4})?(-[a-z]{2}|-\d{3})?$/i.test(candidate))
        throw new Error("locale");
    try { return Intl.getCanonicalLocales(candidate)[0]; } catch { throw new Error("locale"); }
}

function inspect(file, directory = false) {
    const stat = fs.lstatSync(file, { throwIfNoEntry: false });
    if (!stat) return false;
    if (directory ? !stat.isDirectory() : !stat.isFile() || stat.nlink !== 1 || stat.size > 65536)
        throw new Error("file");
    return true;
}

function read(file, lang) {
    if (!inspect(file)) return builtins[lang] ?? {};
    const values = JSON.parse(fs.readFileSync(file, "utf8"));
    if (!values || Array.isArray(values) || typeof values !== "object" ||
        Object.entries(values).some(([key, text]) => !keys.includes(key) || typeof text !== "string"))
        throw new Error("file");
    return values;
}

export function canvasLocale(project, request) {
    const root = fs.realpathSync(project);
    const design = path.join(root, "design");
    const dir = path.join(design, "locales");
    const exists = inspect(design, true) && inspect(dir, true);
    const languages = new Set(["fr", "en"]);
    if (exists) for (const file of fs.readdirSync(dir).sort()) {
        const match = /^commandes\.([a-z0-9-]+)\.json$/i.exec(file);
        if (match && localeName(match[1]) === match[1]) languages.add(match[1]);
    }
    const lang = localeName(request.lang);
    const adding = request.action === "add";
    if (adding && languages.has(lang)) throw new Error("duplicate");
    if (!adding && !languages.has(lang)) throw new Error("locale");
    const file = path.join(dir, "commandes." + lang + ".json");
    const values = read(file, lang);
    const source = read(path.join(dir, "commandes.fr.json"), "fr");
    const revision = () => createHash("sha256").update(JSON.stringify([root, lang, values])).digest("hex");
    const projectId = createHash("sha256").update(root).digest("hex");
    if (adding || request.action === "save") {
        if (request.projectId !== projectId) throw new Error("conflict");
        if (adding) {
            for (const key of keys) values[key] = "";
        } else {
            if (request.revision !== revision()) throw new Error("conflict");
            if (!keys.includes(request.key) || typeof request.text !== "string" || request.text.length > 500)
                throw new Error("text");
            values[request.key] = request.text.trim();
        }
        const data = JSON.stringify(values, null, 2) + "\n";
        if (Buffer.byteLength(data) > 65536) throw new Error("file");
        if (!exists) fs.mkdirSync(dir, { recursive: true });
        fs.writeFileSync(file, data, { flag: adding || !inspect(file) ? "wx" : "w" });
        languages.add(lang);
    } else if (request.action !== "read") throw new Error("action");
    const entries = keys.map(key => ({
        key, text: values[key] || "", source: source[key] || builtins.fr[key]
    }));
    return { lang, languages: [...languages], projectId, revision: revision(), entries,
        missing: entries.filter(entry => !entry.text.trim()).map(entry => entry.key) };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
    const [, , command, root, lang] = process.argv;
    if (command !== "check" || !root || !lang) throw new Error("Usage: canvas-locales.mjs check PROJECT LOCALE");
    const { missing } = canvasLocale(root, { action: "read", lang });
    console.log(JSON.stringify({ lang, missing, count: missing.length }));
    if (missing.length) process.exitCode = 1;
}
