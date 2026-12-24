// What no text of the site may hold: the phrases of data/jamais.json (data/check.mjs finds them), and an install command
// written by hand. The page and the line are named each time.
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

// The day Froglet can be installed, one setting says how, in every page at once (tools/settings.json). A command that a
// page writes by itself would be false before that day, and out of date after it.
const TOOLS = String.raw`(?:frog|froglet|lilyframe|create-lilyframe|froglet-lsp|frogengine\.froglet-language)`;
const COMMANDS = [
    /\b(?:curl|wget)\b[^\n]*\|\s*(?:sudo\s+)?(?:ba|z)?sh\b/i,                                       // curl … | sh
    /\b(?:curl|wget|irm|iwr|Invoke-(?:RestMethod|WebRequest))\b[^\n]*\binstall\.(?:sh|ps1)\b/i,       // curl … install.sh
    /\b(?:irm|iwr|Invoke-(?:RestMethod|WebRequest))\b[^\n]*\|\s*(?:iex|Invoke-Expression)\b/i,        // irm … | iex
    new RegExp(String.raw`\bnpm\s+(?:create|init|i|install|add)\s+(?:-\S+\s+)*(?:@[\w-]+\/)?${TOOLS}(?![\w.-])`, "i"),
    new RegExp(String.raw`\b(?:npx|bunx|pnpm\s+dlx|yarn\s+dlx)\s+(?:-\S+\s+)*${TOOLS}(?![\w-])`, "i"),
    new RegExp(String.raw`\b(?:brew|port|scoop|choco|winget|apt|apt-get|dnf|pacman|cargo|pip|pipx|uv)\s+(?:\w+\s+)?(?:install|add|-S)\s+(?:-\S+\s+)*(?:[\w-]+\/){0,2}${TOOLS}(?![\w-])`, "i"),
    new RegExp(String.raw`\bdotnet\s+tool\s+install\b[^\n]*${TOOLS}`, "i"),
    /<release>\S*/i,
    new RegExp(String.raw`https?:\/\/github\.com\/[\w-]+\/${TOOLS}\/releases\S*`, "i"),
];

const lineAt = (text, at) => text.slice(0, at).split("\n").length;

/** The install commands of a file, as [{ line, words }]. In a page, code is a string: \n is the end of a line there. */
export function installCommands(text) {
    const found = new Map();
    // Same length, so that the places stay right.
    const read = text.replace(/\\n/g, " \n").replace(/\\(["$])/g, " $1");
    for (const command of COMMANDS) {
        for (const match of read.matchAll(new RegExp(command, command.flags + "g"))) {
            const line = text.slice(0, match.index).split("\n").length;
            if (!found.has(line)) found.set(line, match[0].trim());
        }
    }
    return [...found].sort(([a], [b]) => a - b).map(([line, words]) => ({ line, words }));
}

/** The sentence of <Install/> written by hand, once Froglet can be installed: [{ line }]. */
export function leftFromBefore(text, sentences) {
    const flat = text.replace(/\s/g, " ");
    return sentences.flatMap((sentence) => {
        const at = flat.replace(/ +/g, " ").indexOf(sentence);
        if (at < 0) return [];
        // The place in the file: the same sentence, with any blanks between its words.
        const place = new RegExp(sentence.split(" ").map((word) => word.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("\\s+")).exec(text);
        return [{ line: lineAt(text, place?.index ?? 0) }];
    });
}

/** The forbidden phrases of a file, as data/check.mjs finds them: [{ line, words, why, instead }]. */
export async function phraseFinder(site) {
    const file = path.join(site, "data", "check.mjs");
    if (!fs.existsSync(file)) return () => [];
    const { forbiddenIn } = await import(pathToFileURL(file).href);
    return (name) => forbiddenIn(name).map(({ line, words, rule }) => ({ line, words: words.replace(/\s+/g, " "), why: rule.why, instead: rule.instead }));
}
