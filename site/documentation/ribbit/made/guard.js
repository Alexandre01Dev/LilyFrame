// A loop that never ends, in a script that is being written: `while (n > 0) {}` is one for as long as its block is empty. The
// page would stop answering, and take with it the pages that share its process. So each loop of the reader's scripts counts
// its time: `while (n > 0)` becomes `while (ribbit.turn(), n > 0)`, and page.js's keeper throws once a turn has lasted too
// long. Lines keep their numbers. A program of Froglet has its own guard.
//
//   import { guard } from "./guard.js";
//   guard("for (;;) work();");      // "for (;ribbit.turn(), true;) work();"

const TURN = "ribbit.turn(), ";
/** After these, a "/" begins an expression, not a division. */
const BEFORE = /(?:^|[({[,;=:?!&|+\-*%<>~^}]|\b(?:return|typeof|case|in|of|do|else|void|delete|throw|new|await|yield))\s*$/;

export function guard(text) {
    const puts = []; // [place, what to write there]
    const around = []; // the parentheses that one is in: { loop, first, second }, and those of the templates
    let at = 0, word = "", last = "";
    while (at < text.length) {
        const one = text[at];
        if (/\s/.test(one)) { at += 1; continue; }
        if (text.startsWith("//", at)) { at = end(text, "\n", at); continue; }
        if (text.startsWith("/*", at)) { at = end(text, "*/", at + 2); continue; }
        const [name] = /^[\p{L}_$#][\p{L}\p{N}_$]*/u.exec(text.slice(at, at + 60)) ?? [];
        if (name) {
            word = last === "." ? "" : name === "await" && word === "for" ? "for" : name;
            last = name;
            at += name.length;
            continue;
        }
        if (one === "'" || one === '"') at = string(text, at);
        else if (one === "`") at = template(text, at + 1, around);
        else if (one === "/" && BEFORE.test(text.slice(Math.max(0, at - 40), at))) at = expression(text, at);
        else {
            if (one === "(") around.push({ sign: ")", loop: word === "while" || word === "for" ? word : "", start: at + 1, parts: [] });
            else if (one === "[" || one === "{") around.push({ sign: one === "[" ? "]" : "}" });
            else if (one === ";" && around.at(-1)?.loop) around.at(-1).parts.push(at + 1);
            else if (one === around.at(-1)?.sign) {
                const { loop, start, parts, back } = around.pop();
                if (loop === "while" && text.slice(start, at).trim()) puts.push([start, TURN]);
                if (loop === "for" && parts.length === 2) puts.push([parts[0], TURN + (text.slice(parts[0], parts[1] - 1).trim() ? "" : "true")]);
                // The end of what a template holds: its text goes on.
                if (back) { at = template(text, at + 1, around); word = ""; last = "`"; continue; }
            }
            at += 1;
        }
        word = "";
        last = one;
    }
    let out = "", from = 0;
    for (const [place, what] of puts.sort((a, b) => a[0] - b[0])) {
        out += text.slice(from, place) + what;
        from = place;
    }
    return out + text.slice(from);
}

function end(text, sign, from) {
    const place = text.indexOf(sign, from);
    return place < 0 ? text.length : place + sign.length;
}

function string(text, from) {
    let at = from + 1;
    while (at < text.length && text[at] !== text[from] && text[at] !== "\n") at += text[at] === "\\" ? 2 : 1;
    return at + 1;
}

/** From inside a template to its end, or to the first thing that it holds. */
function template(text, from, around) {
    let at = from;
    while (at < text.length && text[at] !== "`") {
        if (text.startsWith("${", at)) { around.push({ sign: "}", back: true }); return at + 2; }
        at += text[at] === "\\" ? 2 : 1;
    }
    return at + 1;
}

/** A regular expression, to its end; or a "/" alone, when the line has no end for it. */
function expression(text, from) {
    let set = false;
    for (let at = from + 1; at < text.length && text[at] !== "\n"; at++) {
        if (text[at] === "\\") at += 1;
        else if (text[at] === "[") set = true;
        else if (text[at] === "]") set = false;
        else if (text[at] === "/" && !set) return at + 1;
    }
    return from + 1;
}
