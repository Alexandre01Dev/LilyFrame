// Style sheets: read into rules, cut to what a page uses, written on as few bytes as they need.

/** The rules of a sheet: [{ head, rules }] for @layer and @media, [{ head, body }] for the others, [{ head }] for a statement. */
export function read(css) {
    let at = 0;
    const next = () => {
        // To the next ; { or } outside a string, a comment or parentheses.
        let text = "";
        for (let depth = 0; at < css.length; at++) {
            if (css.startsWith("/*", at)) {
                at = css.indexOf("*/", at) + 1;
                continue;
            }
            const letter = css[at];
            if (letter === '"' || letter === "'") {
                const end = css.indexOf(letter, at + 1);
                text += css.slice(at, end + 1);
                at = end;
                continue;
            }
            if (letter === "(") depth++;
            if (letter === ")") depth--;
            if (depth === 0 && ";{}".includes(letter)) return { text: text.replace(/\s+/g, " ").trim(), mark: css[at++] };
            text += letter;
        }
        return { text: text.trim(), mark: "" };
    };
    const rules = (inside) => {
        const found = [];
        for (;;) {
            const { text, mark } = next();
            if (mark === "{" && /^@(layer|media|supports|container)\b/.test(text)) found.push({ head: text, rules: rules(true) });
            else if (mark === "{" && text.startsWith("@keyframes")) found.push({ head: text, rules: rules(true) });
            else if (mark === "{") found.push({ head: text, body: declarations() });
            else if (text) found.push({ head: text });
            if (mark === "" || (mark === "}" && inside)) return found;
            if (mark === "}") throw new Error(`a } closes nothing, after "${css.slice(Math.max(0, at - 60), at)}"`);
        }
    };
    const declarations = () => {
        const found = [];
        for (;;) {
            const { text, mark } = next();
            if (text) found.push(text.replace(/^([-\w]+) ?: ?/, "$1:"));
            if (mark === "}" || mark === "") return found;
            if (mark === "{") throw new Error(`a rule inside a rule, at "${text}"`);
        }
    };
    return rules(false);
}

export const write = (rules) => rules.map(({ head, rules: inside, body }) =>
    (inside ? `${head}{${write(inside)}}` : body ? `${head}{${body.join(";")}}` : `${head};`)).join("");

/** What a selector list says, cut at its commas. */
const selectors = (head) => head.split(/,(?![^(]*\))/).map((selector) => selector.trim());

/** The sheet for elements that have no other class than these: the rules that ask for another one are left out. */
export function reduce(rules, classes) {
    const kept = rules.flatMap((rule) => {
        if (rule.rules) {
            const inside = reduce(rule.rules, classes);
            return inside.length > 0 ? [{ ...rule, rules: inside }] : [];
        }
        if (!rule.body || rule.head.startsWith("@")) return [rule];
        const head = selectors(rule.head).filter((selector) => [...selector.replace(/:not\((?:[^()]|\([^()]*\))*\)/g, "").matchAll(/\.([\w-]+)/g)].every(([, name]) => classes.has(name)));
        return head.length > 0 ? [{ ...rule, head: head.join(",") }] : [];
    });
    return kept;
}

/** The sheet without the custom properties of :root that nothing in it reads. */
export function withoutUnread(rules) {
    const text = write(rules);
    return rules.flatMap((rule) => {
        if (rule.head !== ":root" || !rule.body) return [rule];
        const body = rule.body.filter((line) => !line.startsWith("--") || text.includes(`var(${line.slice(0, line.indexOf(":"))}`));
        return body.length > 0 ? [{ ...rule, body }] : [];
    });
}

// ---- Both directions of writing with one sheet

/** The values of a declaration, cut at its spaces but not at those of calc(…); "!important" apart. */
function values(text) {
    const important = /\s*!important$/.exec(text)?.[0] ?? "";
    const found = [];
    let depth = 0;
    let value = "";
    for (const letter of text.slice(0, text.length - important.length)) {
        if (letter === "(") depth++;
        if (letter === ")") depth--;
        if (letter === " " && depth === 0) {
            if (value) found.push(value);
            value = "";
        } else value += letter;
    }
    return { found: value ? [...found, value] : found, important };
}
const SIDE = { left: "inline-start", right: "inline-end" };
const CORNERS = { "top-left": "start-start", "top-right": "start-end", "bottom-right": "end-end", "bottom-left": "end-start" };
function side(declaration) {
    const [, name, value] = /^([-\w]+):([\s\S]*)$/.exec(declaration) ?? [];
    if (!name || name.startsWith("--")) return [declaration];
    const one = /^(margin|padding|border)-(left|right)(-\w+)?$/.exec(name);
    if (one) return [`${one[1]}-${SIDE[one[2]]}${one[3] ?? ""}:${value}`];
    if (name === "left" || name === "right") return [`inset-${SIDE[name]}:${value}`];
    if (name === "text-align" || name === "float") return [`${name}:${value.replace(/^(left|right)\b/, (where) => (name === "float" ? SIDE[where] : where === "left" ? "start" : "end"))}`];
    const corner = /^border-(top-left|top-right|bottom-right|bottom-left)-radius$/.exec(name);
    if (corner) return [`border-${CORNERS[corner[1]]}-radius:${value}`];
    if (/^(margin|padding)$/.test(name)) {
        const { found: [top, right, bottom, left], important } = values(value);
        if (left !== undefined && left !== right) return [`${name}-block:${top} ${bottom}${important}`, `${name}-inline:${left} ${right}${important}`];
    }
    if (name === "border-radius" && !value.includes("/")) {
        const { found, important } = values(value);
        const [a, b = a, c = a, d = b] = found;
        if (a !== b || c !== d) return Object.values(CORNERS).map((place, at) => `border-${place}-radius:${[a, b, c, d][at]}${important}`);
    }
    return [declaration];
}
/** The same sheet, its left being where a line starts and its right where it ends: a page written from right to left is
 *  laid out the other way round, and the others do not change. */
export function bothWays(rules) {
    return rules.map((rule) => (rule.rules ? { ...rule, rules: bothWays(rule.rules) } : !rule.body || rule.head.startsWith("@") ? rule : { ...rule, body: rule.body.flatMap(side) }));
}

/** The lists of fonts that MOSS writes out in every rule, by the names they have in :root (--lf-textFont, …): a language that
 *  these fonts cannot draw changes the names (web/site.css), and text in the pages' own language takes them back. */
export function namedFonts(rules, source) {
    const names = rules.filter((rule) => rule.head === ":root" && rule.body).flatMap((rule) => rule.body).map((line) => /^(--[\w-]*Font):([\s\S]+)$/.exec(line)).filter(Boolean).map(([, name, fonts]) => [name, fonts]);
    const change = (all) => all.map((rule) => {
        if (rule.rules) return { ...rule, rules: change(rule.rules) };
        if (!rule.body || rule.head.startsWith("@")) return rule;
        return { ...rule, body: rule.body.map((line) => (line.startsWith("--") ? line : names.reduce((text, [name, fonts]) => text.replace(fonts, `var(${name})`), line))) };
    });
    if (names.length === 0) return rules;
    return [...change(rules), { head: `[lang="${source}"]`, body: names.map(([name, fonts]) => `${name}:${fonts}`) }];
}
