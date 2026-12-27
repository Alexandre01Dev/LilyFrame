// What stands between the files of a reader and the page that they draw: Froglet's compiler for the programs, a look at the
// HTML and the CSS (check.js), then the page itself (page.js). It gives the two functions that ribbit-ide.js takes.
//
//   import { maker } from "./maker.js";
//   const { compile, runner } = maker({ froglet: "/shared/froglet/", locale: "fr" });
//   ouvre({ files, compile, runner });
//
//   froglet   the folder of froglet-page.js. Nothing of it is loaded before a file is a program of Froglet; without it,
//             a folder of HTML, CSS and JavaScript still works
//   locale    "fr" or "en", for what is said of HTML and CSS. The compiler speaks English
//   page, others, ahead, css        those of pageOf (page.js)
//
// compile(files) answers what froglet-page.js answers, { ok, module, problems, cancelled }: a newer call takes the place of an
// older one, which answers cancelled. runner(answer, files) gives the page, { html, bare, sheets, title }.
import { check } from "./check.js";
import { isProgram, pageOf, programsOf } from "./page.js";

/** The compiler of a folder, and what waits for it: it answers one request at a time, whoever asks in the page. */
const compilers = new Map();
function bring(froglet) {
    const from = new URL(froglet, document.baseURI).href;
    if (!compilers.has(from)) compilers.set(from, { turn: Promise.resolve(), ready: null });
    const one = compilers.get(from);
    one.ready ??= Promise.all([import(from + "froglet-page.js"), fetch(from + "froglet-run.js").then((answer) => { if (!answer.ok) throw new Error(`${answer.status} ${answer.url}`); return answer.text(); })])
        .then(async ([program, runtime]) => { await program.charge(); one.runtime = runtime; return program; });
    // Without a network, the next change tries again.
    one.ready.catch(() => { one.ready = null; });
    return one;
}

export function maker({ froglet = "", locale = document.documentElement.lang || "en", page, others, ahead, css } = {}) {
    let turn = 0;
    const cancelled = { ok: false, cancelled: true, module: null, problems: [] };

    async function programs(files, mine) {
        const one = bring(froglet), { compile } = await one.ready, module = [], problems = [];
        const work = one.turn.then(async () => {
            for (const entry of programsOf(files, page)) {
                let answer;
                // The page may ask the same compiler for another thing, on its own.
                do {
                    if (mine !== turn) return cancelled;
                    answer = await compile(files, { entry });
                    if (answer.cancelled) await new Promise((later) => setTimeout(later, 60));
                } while (answer.cancelled);
                problems.push(...answer.problems);
                if (!answer.ok) return { ok: false, module: null, problems };
                module.push({ entry, module: answer.module });
            }
            return { ok: true, module, problems };
        });
        one.turn = work.catch(() => {});
        return work;
    }

    async function compile(files) {
        const mine = ++turn, plain = check(files, { locale });
        const made = Object.keys(files).some(isProgram) ? await programs(files, mine) : { ok: true, module: [], problems: [] };
        if (made.cancelled || mine !== turn) return cancelled;
        const problems = [...made.problems, ...plain], ok = made.ok && !plain.some(({ severity }) => severity === "error");
        return { ok, module: ok ? made.module : null, problems };
    }

    function runner({ module }, files) {
        const runtime = module?.length > 0 ? bring(froglet).runtime : "";
        return pageOf(files, { page: runner.page ?? page, others, ahead, css, made: module ?? [], runtime });
    }

    return { compile, runner, /** Loads the compiler before it is needed. */ warm: async (files) => { if (Object.keys(files).some(isProgram)) await bring(froglet).ready; } };
}
