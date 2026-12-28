// The search of the site, without a server. web/site.js loads this file at the first "/", Cmd+K or click on Search, and it
// loads the index of the page's language (tools/search.mjs). The first half finds: it touches no page, and Node can ask it
// questions (tools/ask.mjs). The second half moves the panel that shell/frame.fletx drew.

// ---- Finding

const LETTER = /[\p{L}\p{N}_]/u;
/** Chinese, Japanese: words follow each other without a space. */
const JOINED = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}]/u;

/** Small letters without accents. A text keeps its length, so that a place found here is the same place in the text. */
const fold = (text) => text.toLowerCase().normalize("NFD").replace(/[\u0300-\u036f\u064b-\u065f\u0670]/g, "").normalize("NFC");

/** The words of a question: "print()" and "file?" lose the signs around them; a sign alone, "?." or "->", is a word. */
function split(question) {
    return question.trim().split(/\s+/).filter(Boolean).map((word) => {
        const bare = word.replace(/^[^\p{L}\p{N}_@.#-]+|[^\p{L}\p{N}_+#]+$/gu, "");
        return /[\p{L}\p{N}]/u.test(bare) ? bare : word;
    });
}

/** What to look for in a text for each word of a question: its parts, and for an English or French word its root. idle are the
 *  words that say nothing of the subject, "how", "the": they are left out when others are there. */
function termsOf(question, { language, idle }) {
    const parts = split(question).flatMap((word) => {
        if (JOINED.test(word) && word.length > 2 && Intl.Segmenter) return [...new Intl.Segmenter(language, { granularity: "word" }).segment(word)].filter((one) => one.isWordLike).map((one) => one.segment);
        const inside = word.split(/[^\p{L}\p{N}_+#]+/u).filter(Boolean);
        return inside.length > 0 ? inside : [word];
    });
    const all = [...new Set(parts.map(fold))];
    const telling = all.filter((word) => !idle.has(word));
    return (telling.length > 0 ? telling : all).map((word) => {
        const forms = [word];
        const root = /^[a-z]{4,}$/.test(word) && (/ies$/.test(word) ? word.slice(0, -3) + "y" : /(ss|us|is)$/.test(word) ? "" : /[sx]$/.test(word) ? word.slice(0, -1)
            : /^[a-z]{3,}ing$/.test(word) ? word.slice(0, -3) : /^[a-z]{3,}ed$/.test(word) ? word.slice(0, -2) : "");
        if (root) forms.push(root);
        return { word, forms };
    });
}

/** How a word is in a text that fold() has read: 3 as a word of its own, 2 at the start of one, 1 inside one, 0 not at all. */
function fit(text, forms) {
    let best = 0;
    for (const [rank, form] of forms.entries()) {
        for (let at = text.indexOf(form); at >= 0 && best < 3; at = text.indexOf(form, at + 1)) {
            const starts = at === 0 || !LETTER.test(text[at - 1]) || !LETTER.test(form[0]) || JOINED.test(form);
            const ends = at + form.length === text.length || !LETTER.test(text[at + form.length]) || !LETTER.test(form.at(-1)) || JOINED.test(form);
            // "loop" is in "loops", and "looping" too: a root counts as the start of a word. "c" is a word, never a start.
            best = Math.max(best, starts ? (ends && rank === 0 ? 3 : form.length > 2 || JOINED.test(form) ? 2 : 0) : form.length > 3 ? 1 : 0);
        }
        if (best > 1) break;
    }
    return best;
}

// Pages that are read for something else than a first answer come after the others, unless they answer much better.
const WEIGHTS = [[/^reference\/diagnostics\//, 0.45], [/^(internals|selfhost|history|changelog|backends)\//, 0.6], [/(^|\/)index$/, 0.6], [/^glossary$/, 0.7],
    [/^tools\/frogpkg\//, 0.75], [/^book\/(foreword|introduction|appendix)/, 0.8], [/^(notes|std)\//, 1.1]];
const weightOf = (id) => WEIGHTS.find(([pages]) => pages.test(id))?.[1] ?? 1;
// A type is defined in the reference, a function in the library; elsewhere a table only mentions them.
const HOMES = [/^reference\/types\//, /^(std|canon)\//, /^(tools|web|shaders)\//, /^reference\//];
const homeOf = (id) => (HOMES.findIndex((pages) => pages.test(id)) + 5) % 5;

/** The index as it is asked: { index, texts } of tools/search.mjs, the texts being [] until they have come. */
export function prepare(index, texts = [], language = "en") {
    const pages = index.pages.map(([id, title, part, english = ""]) => ({ id, title, part: index.parts[part], fold: fold(`${title}\n${english}`), weight: weightOf(id) }));
    const sections = index.sections.map(([page, id = "", title = ""], at) => ({ page: pages[page], id, title, fold: fold(title), text: texts[at] ?? "", textFold: fold(texts[at] ?? "") }));
    // The member of "List.pop" is pop; "frog.lock" is a file, and one word.
    const file = /\.(a|c|cpp|dll|dylib|flet|fletproj|fletx|h|hpp|json|lib|lock|log|md|moss|pad|rules|so|toml|tracy|txt)$/;
    const names = index.names.map(([name, page, id, note = ""]) => ({ name, page: pages[page], id, note, fold: fold(name), member: file.test(name) ? name : name.split(".").at(-1) }));
    const words = index.words.map(([say, ...places]) => ({ say: fold(say).split("|"), places: places.map(([page, id = ""]) => ({ page: pages[page], id })) }));
    const idle = new Set((index.idle ?? []).map(fold));
    return { pages, sections, names, words, language, idle, complete: texts.length > 0 || index.sections.length === 0, at: new Map(sections.map((section) => [`${section.page.id}#${section.id}`, section])) };
}

/** The sentence of a text that has the most of the words, as [[text, whether it is one of the words], …]. */
function sentenceOf(text, terms, most = 190) {
    const sentences = text.split(/(?<=[.!?\u3002\u061f])\s+|\n+/).filter(Boolean);
    if (sentences.length === 0) return [];
    // Without any of the words, the text is told from its beginning.
    let best = text.replace(/\n+/g, " ").replaceAll(" \u00b7 ", ", ");
    let top = 0;
    for (const sentence of sentences) {
        const read = fold(sentence);
        // A line of a table (extract.mjs) says less than a sentence.
        const score = terms.reduce((sum, term) => sum + (fit(read, term.forms) >= 2 ? term.rare ?? 1 : 0), 0) * (sentence.includes(" \u00b7 ") ? 0.6 : 1);
        if (score > top) [best, top] = [sentence.replaceAll(" \u00b7 ", ", "), score];
    }
    // The places of the words in it, then as much of the sentence as one line or two can hold around the first.
    const read = fold(best);
    const places = [];
    for (const { forms } of terms) {
        for (const form of forms) {
            for (let at = read.indexOf(form); at >= 0; at = read.indexOf(form, at + form.length)) {
                const starts = at === 0 || !LETTER.test(read[at - 1]) || !LETTER.test(form[0]);
                const whole = form.length > 2 || at + form.length === read.length || !LETTER.test(read[at + form.length]);
                if ((starts && whole) || JOINED.test(form)) places.push([at, at + form.length]);
            }
        }
    }
    places.sort((a, b) => a[0] - b[0] || b[1] - a[1]);
    let from = 0;
    let to = best.length;
    if (best.length > most) {
        const first = places[0]?.[0] ?? 0;
        from = first < most * 0.6 ? 0 : best.lastIndexOf(" ", first - 40) + 1;
        to = from + most >= best.length ? best.length : Math.max(from + 1, best.lastIndexOf(" ", from + most));
    }
    const parts = from > 0 ? [["… ", false]] : [];
    let at = from;
    for (const [start, end] of places) {
        if (start < at || end > to) continue;
        if (start > at) parts.push([best.slice(at, start), false]);
        parts.push([best.slice(start, end), true]);
        at = end;
    }
    if (at < to) parts.push([best.slice(at, to), false]);
    if (to < best.length) parts.push(["…", false]);
    return parts;
}

/** How alike two words are, from 0 to 1: the pairs of letters they share. */
function alike(a, b) {
    const pairs = (word) => { const all = new Map(); for (let at = 0; at < word.length + 1; at++) { const pair = ` ${word} `.slice(at, at + 2); all.set(pair, (all.get(pair) ?? 0) + 1); } return all; };
    const [one, other] = [pairs(a), pairs(b)];
    let shared = 0;
    for (const [pair, count] of one) shared += Math.min(count, other.get(pair) ?? 0);
    return (2 * shared) / (a.length + b.length + 2);
}

/** Whether one word becomes the other with this many letters added, taken away, changed or swapped, or fewer. */
function near(a, b, most) {
    if (Math.abs(a.length - b.length) > most) return false;
    let before = [];
    let last = Array.from({ length: b.length + 1 }, (_, at) => at);
    for (let i = 1; i <= a.length; i++) {
        const row = [i];
        for (let j = 1; j <= b.length; j++) {
            row[j] = Math.min(last[j] + 1, row[j - 1] + 1, last[j - 1] + (a[i - 1] === b[j - 1] ? 0 : 1));
            if (i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1]) row[j] = Math.min(row[j], before[j - 2] + 1);
        }
        if (Math.min(...row) > most) return false;
        [before, last] = [last, row];
    }
    return last[b.length] <= most;
}

/**
 * Answers a question: { hits, found, instead }. A hit is { id, section, part, page, title, text, here }: here is true when
 * the question used the word of another language. found is false when nothing answers it: the hits are then the closest,
 * and instead is the question that was understood, when a word had a letter wrong.
 */
export function find(state, question, most = 20) {
    const { sections, names, words, at } = state;
    const asked = fold(question.trim()).replace(/\s+/g, " ");
    if (!asked) return { hits: [], found: true };
    const terms = termsOf(question, state);
    const hits = [];
    const seen = new Set();
    const add = (page, id, title, text, here = false) => {
        const key = `${page.id}#${id}`;
        if (seen.has(key)) return;
        seen.add(key);
        hits.push({ id: page.id, section: id, part: page.part, page: page.title, title: title || page.title, text, here });
    };
    const show = (page, id, here) => {
        const section = at.get(`${page.id}#${id}`);
        const name = section ? null : names.find((one) => one.page === page && one.id === id);
        add(page, id, section?.title ?? name?.name ?? "", name?.note ? [[name.note, false]] : sentenceOf(section?.text ?? "", terms), here);
    };

    // How rare each word is: it counts for more when few sections have it.
    const total = sections.length || 1;
    for (const term of terms) {
        term.fits = sections.map((section) => Math.max(fit(section.fold, term.forms), fit(section.page.fold, term.forms), fit(section.textFold, term.forms)));
        term.rare = Math.log(1 + total / (0.5 + term.fits.filter((one) => one >= 2).length));
    }

    // An error code goes to its place: "FLET1216", "flet 1216" or the number alone; "FLET12" lists the codes it starts.
    const code = /^([a-z]*) ?(\d{2,4})$/.exec(asked);
    if (code) {
        const wanted = `${code[1] || "flet"}${code[2]}`;
        const found = sections.filter((section) => section.id && fold(section.id).startsWith(wanted) && /\d$/.test(section.id)).slice(0, 12);
        for (const section of found) add(section.page, section.id, section.title, sentenceOf(section.text, terms));
    }

    // The words that other languages have for it: the whole question, else those that are in it.
    const single = split(asked);
    const inside = ` ${single.join(" ")} `;
    const telling = (say) => say.split(" ").some((word) => !state.idle.has(word));
    const known = words.map((row) => ({ row, size: Math.max(...row.say.map((say) => (say === asked ? 100 : inside.includes(` ${say} `) && say.length > 2 && telling(say) ? say.split(" ").length : 0))) }))
        .filter(({ size }) => size > 0).sort((a, b) => b.size - a.size);
    // "call a C library" is about C libraries, not about calls: the longest words that are known win.
    const best = known.filter(({ size }) => size === known[0].size);
    const others = (each) => { for (const { row } of best.slice(0, 3)) for (const { page, id } of row.places.slice(0, each)) show(page, id, true); };
    const exact = known[0]?.size === 100;
    if (exact) others(3);

    // A name goes to its place too: "List.map", "map", "print()", "--target". "xs.pop" is pop, of whatever xs is.
    if (single.length <= 2) {
        const name = single.join(".").replace(/\(.*$/, "");
        const [member] = name.split(".").slice(-1);
        const owner = name.includes(".") ? name.split(".").slice(0, -1).join(".") : "";
        const rank = (one) => {
            if (one.fold === name) return 4;
            const last = fold(one.member);
            // A member has a small letter: "List.map" is no way to the type Map.
            if (owner && last === member) return !/^[a-z]/.test(one.member) ? 0 : one.page.fold.includes(owner) ? 3 : 2;
            if (single.length === 1 && !owner && last === member) return 3;
            return single.length === 1 && name.length > 2 && (one.fold.startsWith(name) || last.startsWith(name)) ? 1 : 0;
        };
        // Two words, "list pop", are a name only when the name is just that.
        const least = single.length === 2 ? 3 : 1;
        const found = names.map((one) => ({ one, rank: rank(one) })).filter((entry) => entry.rank >= least)
            .sort((a, b) => b.rank - a.rank || homeOf(a.one.page.id) - homeOf(b.one.page.id) || a.one.name.length - b.one.name.length);
        // The start of a name is a guess: a few are enough, and none when the name itself is there.
        const sure = found.filter((entry) => entry.rank > 1);
        for (const { one } of sure.length > 0 ? sure.slice(0, 6) : found.slice(0, 4)) add(one.page, one.id, one.name, sentenceOf(one.note || (at.get(`${one.page.id}#${one.id}`)?.text ?? ""), terms));
    }
    if (!exact) others(2);

    // Then the texts, where a title counts for more than a sentence.
    const all = terms.reduce((sum, term) => sum + term.rare, 0) || 1;
    const phrase = terms.length > 1 ? asked : "";
    const scored = sections.map((section, index) => {
        let score = 0;
        let covered = 0;
        for (const term of terms) {
            if (term.fits[index] === 0) continue;
            const title = [0, 1, 3.5, 5][fit(section.fold, term.forms)];
            const page = [0, 1, 4, 6][fit(section.page.fold, term.forms)] * (section.id ? 0.4 : 1);
            const text = [0, 0.15, 0.7, 1][fit(section.textFold, term.forms)];
            score += term.rare * (Math.max(title, page) + text);
            covered += term.fits[index] >= 2 ? term.rare : term.rare * 0.4;
        }
        covered /= all;
        if (phrase && section.textFold.includes(phrase)) score *= 1.4;
        if (section.fold === asked || (!section.id && section.page.fold.split("\n").includes(asked))) score *= 2;
        return { section, covered, score: score * covered ** 2 * section.page.weight };
    }).filter(({ score }) => score > 0).sort((a, b) => b.score - a.score);
    const answered = hits.length > 0 || (scored[0]?.covered ?? 0) >= 0.62;
    if (answered || !state.complete) {
        const of = new Map();
        for (const { section, covered } of scored) {
            if (hits.length >= most) break;
            // Something that has only the common words of the question is no answer.
            if (covered < 0.5 && hits.length >= 5) continue;
            const count = of.get(section.page) ?? 0;
            if (count >= 2) continue;
            of.set(section.page, count + 1);
            add(section.page, section.id, section.title, sentenceOf(section.text, terms));
        }
        return { hits, found: hits.length > 0 || !state.complete };
    }

    // Nothing: a letter may be wrong. The words of the site that look like the ones nobody wrote, then the closest titles.
    if (!state.vocabulary) {
        state.vocabulary = new Set(words.flatMap((row) => row.say.flatMap((say) => say.split(/[ /.]/))));
        for (const { fold } of names) for (const word of fold.split(/[^\p{L}\p{N}_]+/u)) state.vocabulary.add(word);
        for (const { textFold, fold } of sections) for (const word of `${fold} ${textFold}`.split(/[^\p{L}\p{N}_]+/u)) if (word.length > 3) state.vocabulary.add(word);
    }
    let changed = false;
    const instead = split(asked).map((word) => {
        const term = terms.find((one) => one.word === word);
        if (!term || term.fits.some((one) => one >= 2) || word.length < 4) return word;
        const wrong = word.length < 7 ? 1 : 2;
        const [better] = [...state.vocabulary].filter((other) => near(word, other, wrong)).map((other) => [other, alike(word, other)]).sort((a, b) => b[1] - a[1])[0] ?? [];
        changed ||= Boolean(better);
        return better ?? word;
    }).join(" ");
    if (changed) {
        const again = find(state, instead, 8);
        if (again.found && again.hits.length > 0) return { hits: again.hits, found: false, instead };
    }
    const titles = [...sections.map((section) => ({ page: section.page, id: section.id, title: section.title, fold: section.id ? section.fold : section.page.fold.split("\n")[0] })), ...names.map((one) => ({ page: one.page, id: one.id, title: one.name, fold: one.fold }))];
    const closest = titles.map((one) => ({ one, score: alike(asked, one.fold) * one.page.weight })).sort((a, b) => b.score - a.score);
    for (const { section } of scored.slice(0, 2)) add(section.page, section.id, section.title, sentenceOf(section.text, terms));
    for (const { one, score } of closest) if (hits.length < 5 && score > 0.2) show(one.page, one.id, false);
    return { hits, found: false };
}

// ---- The panel

let asked = null;
/** The index of the page's language, then its texts: { state, texts }, each a promise. */
function load(address) {
    if (asked) return asked;
    const get = async (url) => {
        const answer = await fetch(url);
        if (!answer.ok) throw new Error(`${url}: ${answer.status}`);
        return answer.json();
    };
    const index = get(address);
    const language = document.documentElement.lang;
    asked = {
        state: index.then((index) => prepare(index, [], language)),
        texts: index.then(async (index) => prepare(index, await get(new URL(index.texts, address)), language)),
    };
    asked.texts.catch(() => { asked = null; });
    asked.state.catch(() => {});
    return asked;
}

/** Makes a panel answer. index is the address of the index, root the way to the folder of the languages; closed is called
 *  when a result of this very page is chosen. */
function wire(panel, { index, root }, closed) {
    const field = panel.querySelector('[role="combobox"]');
    const list = panel.querySelector('[role="listbox"]');
    const model = list.querySelector("[data-search-model]");
    const says = panel.querySelector("[data-search-says]");
    const tries = panel.querySelector("[data-search-tries]");
    let state = null;
    let failed = false;
    let current = -1;
    let typing = 0;
    const links = () => [...list.children].filter((one) => one !== model);

    const choose = (at, scroll = true) => {
        const all = links();
        current = all.length === 0 ? -1 : (at + all.length) % all.length;
        all.forEach((one, place) => {
            one.setAttribute("aria-selected", String(place === current));
            one.className = place === current ? model.dataset.current : model.className;
        });
        if (current >= 0) {
            field.setAttribute("aria-activedescendant", all[current].id);
            if (scroll) all[current].scrollIntoView({ block: "nearest" });
        } else field.removeAttribute("aria-activedescendant");
    };
    // quiet: a sentence that only a screen reader needs, since one sees the results.
    const tell = (text, quiet = false) => {
        says.textContent = text;
        says.toggleAttribute("data-quiet", quiet);
    };
    const draw = () => {
        const question = field.value.trim();
        const { hits, found, instead } = state && question ? find(state, question) : { hits: [], found: true };
        list.replaceChildren(model, ...hits.map((hit, at) => {
            const link = model.cloneNode(true);
            link.hidden = false;
            for (const mark of ["data-search-model", "data-current"]) link.removeAttribute(mark);
            link.id = `search-hit-${at}`;
            link.href = new URL(`${root}${document.documentElement.lang}/${hit.id}.html${hit.section ? "#" + encodeURIComponent(hit.section) : ""}`, document.baseURI).href;
            const [where, title, text] = link.children;
            where.textContent = `${hit.here ? panel.dataset.here + " " : ""}${hit.part}${hit.title !== hit.page ? ` \u203a ${hit.page}` : ""}`;
            title.textContent = hit.title;
            text.append(...hit.text.map(([words, marked]) => {
                if (!marked) return words;
                const mark = document.createElement("mark");
                mark.textContent = words;
                return mark;
            }));
            for (const line of [where, title, text]) line.dir = "auto";
            return link;
        }));
        field.setAttribute("aria-expanded", String(hits.length > 0));
        // Before a question, and when nothing at all looks like it, examples of what one can ask.
        tries.hidden = question !== "" && (hits.length > 0 || !state?.complete);
        list.scrollTop = 0;
        choose(0, false);
        if (failed) tell(panel.dataset.failed);
        else if (!question) tell("");
        else if (!state || (hits.length === 0 && !state.complete)) tell(panel.dataset.loading);
        else if (found) tell(panel.dataset.count.replace("{count}", hits.length), true);
        else tell([panel.dataset.none.replace("{words}", question), instead ? panel.dataset.instead.replace("{words}", instead) : hits.length > 0 ? panel.dataset.closest : ""].filter(Boolean).join(" "));
    };
    /** The question stays in the address: one can go back to it, keep it or send it. */
    const keep = () => {
        const here = new URL(location.href);
        const question = panel.isConnected && (!panel.closest("dialog") || panel.closest("dialog").open) ? field.value.trim() : "";
        if (question) here.searchParams.set("q", question);
        else here.searchParams.delete("q");
        if (here.href !== location.href) history.replaceState(history.state, "", here);
    };
    const start = () => {
        const { state: first, texts } = load(index);
        failed = false;
        const ready = (now) => {
            state = now;
            draw();
        };
        first.then((now) => { if (!state) ready(now); }).catch(() => {});
        texts.then(ready).catch((problem) => {
            console.error("The search has no index.", problem);
            failed = true;
            draw();
        });
    };

    field.addEventListener("input", () => {
        if (failed || !asked) start();
        draw();
        clearTimeout(typing);
        typing = setTimeout(keep, 300);
    });
    field.addEventListener("keydown", (event) => {
        // The Enter and the arrows that a Chinese, Japanese or Korean keyboard uses to choose its letters are its own.
        if (event.isComposing) return;
        if (event.key === "ArrowDown" || event.key === "ArrowUp") {
            event.preventDefault();
            choose(current + (event.key === "ArrowDown" ? 1 : -1));
        } else if (event.key === "Enter" && current >= 0) {
            event.preventDefault();
            keep();
            const link = links()[current];
            if (event.metaKey || event.ctrlKey) window.open(link.href, "_blank");
            else link.click();
        }
    });
    list.addEventListener("pointermove", (event) => {
        const at = links().indexOf(event.target.closest('[role="option"]'));
        if (at >= 0 && at !== current) choose(at, false);
    });
    list.addEventListener("click", (event) => {
        const link = event.target.closest("a");
        if (!link || event.metaKey || event.ctrlKey || event.shiftKey) return;
        const to = new URL(link.href);
        if (to.pathname !== location.pathname) return;
        // The place is on this page: go there without loading it again.
        event.preventDefault();
        closed();
        const here = new URL(location.href);
        here.searchParams.delete("q");
        here.hash = "";
        history.replaceState(history.state, "", here);
        location.hash = to.hash;
    });
    for (const button of tries.querySelectorAll("button")) {
        button.addEventListener("click", () => ask(button.textContent));
    }
    const ask = (question) => {
        field.value = question;
        field.focus();
        draw();
        keep();
    };
    return { field, start, draw, keep, ask };
}

let wired = null;
/** Opens the window of the search over the page, on the question of the address when there is one. */
export function open(places) {
    const dialog = document.querySelector("[data-search-window]");
    if (!wired) {
        wired = wire(dialog.querySelector("[data-search]"), places, () => dialog.close());
        dialog.querySelector("[data-search-close]").addEventListener("click", () => dialog.close());
        // A click beside the window, on the page behind it.
        dialog.addEventListener("click", (event) => { if (event.target === dialog) dialog.close(); });
        // Escape closes it, and the browser gives the keyboard back to what had it.
        dialog.addEventListener("close", wired.keep);
    }
    if (!dialog.open) dialog.showModal();
    const question = new URL(location.href).searchParams.get("q");
    if (question) wired.field.value = question;
    wired.start();
    wired.draw();
    wired.field.focus();
    wired.field.select();
}

/** Makes the panel that is in the text of a page answer: the page of the search, and the error page. */
export function inPage(panel, places, question, focus) {
    const { field, start, draw } = wire(panel, places, () => {});
    field.value = question;
    start();
    draw();
    if (focus) field.focus();
}

/** Loads the index before it is asked for: the reader is pointing at Search. */
export const ready = ({ index }) => { load(index).texts.catch(() => {}); };
