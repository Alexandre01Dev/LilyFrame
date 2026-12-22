// What a Froglet page cannot do itself: ask the launcher, hold the previewed pages in frames, and remember a few
// preferences. Every message between here and Froglet is a run of strings, each written as its length, a colon and its
// text (src/core/wire.flet reads and writes the same form).
(() => {
    const pack = (parts) => parts.map((p) => { const t = String(p ?? ""); return `${t.length}:${t}`; }).join("");
    const list = (items, each = (i) => [i]) => [items.length, ...items.flatMap(each)];
    const flag = (b) => (b ? 1 : 0);
    class Reader {
        constructor(text) { this.text = text; this.at = 0; }
        next() {
            const colon = this.text.indexOf(":", this.at), length = Number(this.text.slice(this.at, colon));
            this.at = colon + 1 + length;
            return this.text.slice(colon + 1, this.at);
        }
        number() { return Number(this.next()); }
        many(each = () => this.next()) { return Array.from({ length: this.number() }, each); }
        rest() { const out = []; while (this.at < this.text.length) { out.push(this.next()); } return out; }
    }
    const tell = (kind, ...parts) => document.dispatchEvent(new CustomEvent("studio", { detail: pack([kind, ...parts]) }));

    // ==== The launcher ====

    // The token comes after the # of the address the launcher opened; it stays in this tab.
    const given = location.hash.slice(1);
    if (/^[\w-]{40,}$/.test(given)) {
        sessionStorage.setItem("token", given);
        history.replaceState(null, "", location.pathname);
    }
    const token = sessionStorage.getItem("token") ?? "";
    async function ask(method, path, body, raw = false) {
        let response;
        try {
            response = await fetch(`/api/${path}`, { method, headers: { authorization: `Bearer ${token}`, ...(body ? { "content-type": "application/json" } : {}) }, body: body ? JSON.stringify(body) : undefined });
        } catch { throw Object.assign(new Error("gone"), { code: "launcher-gone", detail: "" }); }
        if (response.headers.get("content-type")?.startsWith("image/")) { return raw ? response.blob() : URL.createObjectURL(await response.blob()); }
        const answer = await response.json();
        if (!response.ok) { throw Object.assign(new Error(answer.error), { code: answer.error, detail: answer.detail ?? "" }); }
        return answer;
    }

    /// The values a JSON text holds, each with the Froglet that reads it (studio/tools/editor/data.flet).
    function leaves(text) {
        const out = [];
        const walk = (value, code, depth) => {
            if (out.length >= 80) { return; }
            if (Array.isArray(value)) {
                out.push([`${code}.items()`, `(${value.length})`]);
                if (value.length > 0 && depth < 6) { walk(value[0], `${code}.at(0)`, depth + 1); }
            } else if (value && typeof value === "object") {
                if (depth < 6) { for (const [k, v] of Object.entries(value)) { walk(v, `${code}.get(${JSON.stringify(k).replaceAll("$", "\\$")})`, depth + 1); } }
            } else {
                const kind = typeof value === "number" ? (Number.isInteger(value) ? "int" : "float") : typeof value === "boolean" ? "bool" : "text";
                out.push([`${code}.${kind}`, String(value).slice(0, 80)]);
            }
        };
        let value;
        try { value = JSON.parse(text); } catch { return list([]); }
        if (value && typeof value === "object") { walk(value, "", 0); }
        return list(out, (x) => x);
    }

    let preview = "";
    const problems = (found) => list(found, (p) => [p.level, p.code, p.message, p.path, p.line, p.column, p.help]);
    const service = (s) => [s.name, s.image, s.kind, s.state, s.line, s.data, ...list(s.ports, (p) => [p.here, p.inside]), ...list(s.env), ...list(Object.entries(s.gives), (g) => g)];
    const backend = (b) => [b.name, b.command, b.folder, b.port, b.state, b.line, b.exit ?? "", ...list(b.env), ...list(b.secrets, (s) => [s.name, flag(s.set)])];
    const assistant = (a) => [a.provider, a.model, a.address, a.localModel, a.to, flag(a.hasKey), flag(a.lasting), ...list(a.models, (m) => [m.id, m.name])];
    const operation = (o) => [o.kind, o.node, ...list(o.nodes ?? []), o.parent, o.index ?? 0, o.name, flag(o.value !== undefined), o.value, o.sheet, o.style, ...list(o.path ?? []), o.theme, o.markup, o.moss];
    /// The assistant's operations in the editor's own words: an empty value takes the thing away.
    const own = (o) => {
        const out = { ...o, kind: o.kind === "sheet-style" ? "style" : o.kind };
        if (["attribute", "style", "sheet-style"].includes(o.kind) && o.value === "") { delete out.value; }
        return out;
    };

    const requests = {
        async open() {
            const p = await ask("GET", "project");
            preview = p.preview;
            tell("project", p.name, p.compiler, flag(p.engine), p.folders.sources, p.folders.site, ...list(p.files, (f) => [f.path, f.kind, f.size]), ...list(p.sources, (s) => [s.path, s.text, s.revision]));
        },
        async revisions() {
            const { revisions } = await ask("GET", "revisions");
            tell("revisions", ...list(Object.entries(revisions), (r) => r));
        },
        async save(r) {
            const changes = r.many(() => ({ path: r.next(), text: r.next() === "1" ? r.next() : (r.next(), null), revision: r.next() }));
            const { written } = await ask("POST", "save", { changes });
            tell("saved", ...list(written, (w) => [w.path, w.revision]));
        },
        async build(r) {
            const slot = r.next(), ticket = r.next();
            const texts = Object.fromEntries(r.many(() => [r.next(), r.next()]));
            const b = await ask("POST", "build", { slot, texts, removed: r.many() });
            if (!b.replaced) { tell("built", slot, ticket, b.id, b.time, ...problems(b.problems)); }
        },
        async publish() {
            const p = await ask("POST", "publish", {});
            tell("published", p.id, p.folder, ...problems(p.problems), ...list(p.files ?? [], (f) => [f.path, f.size]), ...list(p.others ?? []), p.server?.folder ?? "", ...list(p.server?.files ?? []), ...list(p.server?.needs ?? []));
        },
        async native(r) {
            const [frame, build, page, width, height, platform, form] = r.rest();
            tell("native", frame, await ask("POST", "native", { build, page, width: Number(width), height: Number(height), platform, form }));
        },
        async test() {
            const t = await ask("POST", "test", {});
            tell("tested", flag(t.passed), t.output);
        },
        async services() {
            const s = await ask("GET", "services");
            tell("services", s.file, s.engine, ...list(s.services, service), ...list(s.backends, backend), ...list(s.catalogue, (c) => [c.kind, c.image]));
        },
        async log(r) {
            const { lines } = await ask("GET", `log?since=${r.number()}`);
            if (lines.length > 0) { tell("log", ...list(lines, (l) => [l.n, new Date(l.at).toLocaleTimeString(), l.source, l.text, l.level])); }
        },
        async service(r) {
            const [action, name, more] = r.rest();
            const answer = await ask("POST", `services/${action}`, { name, kind: name, download: more === "download" });
            if (answer.download) { tell("download", name, answer.download.image, answer.download.from, answer.download.size); }
            else if (action === "add") { tell("declared", answer.path, answer.text, answer.name); }
            else if (action === "reset") { tell("reset", name, answer.count); }
            else if (action === "output") { tell("output", name, ...list(answer.lines)); }
            await requests.services();
        },
        async backend(r) {
            const [action, name] = r.rest();
            await ask("POST", `backend/${action}`, { name });
            await requests.services();
        },
        async flows() {
            const f = await ask("GET", "flows");
            const secrets = new Map(f.flows.flatMap((x) => x.secrets.map((s) => [s.name, s.set])));
            tell("flows", f.steps, f.data, ...list([...secrets], ([name, set]) => [name, flag(set)]));
        },
        async "flow-check"(r) {
            const ticket = r.next(), name = r.next();
            const texts = Object.fromEntries(r.many(() => [r.next(), r.next()]));
            const { problems: found } = await ask("POST", "flow/check", { name, texts, removed: r.many() });
            tell("checked", ticket, ...problems(found));
        },
        async "flow-run"(r) {
            const name = r.next(), input = r.next();
            const texts = Object.fromEntries(r.many(() => [r.next(), r.next()]));
            const { run, problems: found } = await ask("POST", "flow/run", { name, input, texts, removed: r.many() });
            tell("run", "started", run, ...problems(found), ...leaves(input));
            for (let since = 0; run;) {
                const { seen, end } = await ask("GET", `flow/seen?run=${run}&since=${since}`);
                since += seen.length;
                // `studio-saw` is a step's number, a blank, and what the step made.
                if (seen.length > 0) { tell("run", "seen", ...list(seen, (m) => [m.step, m.text, m.answer ?? "", m.trouble ?? "", m.time ?? 0, ...leaves(m.step === "studio-saw" ? m.text.slice(m.text.indexOf(" ") + 1) : "")])); }
                if (end) { tell("run", "end", end.answer, end.trouble, end.time); return; }
                await new Promise((done) => setTimeout(done, 200));
            }
        },
        async "flow-stop"(r) { const run = r.next(); if (run !== "building") { await ask("POST", "flow/stop", { run }); } },
        async "flow-secret"(r) {
            const [name, field] = r.rest();
            const input = document.getElementById(field), secret = input.value;
            input.value = "";
            await ask("POST", "flow/secret", { name, secret });
            await requests.flows();
        },
        // The value of a secret goes from its field to the launcher without passing through the page's state.
        async secret(r) {
            const [backendName, name, field] = r.rest();
            const input = document.getElementById(field), secret = input.value;
            input.value = "";
            if (backendName === "assistant") { await ask("POST", "assistant/key", { key: secret }); await requests.assistant(); }
            else { await ask("POST", "backend/secret", { backend: backendName, name, secret }); await requests.services(); }
        },
        async assistant() { tell("assistant", ...assistant(await ask("GET", "assistant"))); },
        async choices(r) {
            const [name, value] = r.rest();
            tell("assistant", ...assistant(await ask("POST", "assistant/choices", { [name]: value })));
        },
        async prepare(r) {
            const request = r.next(), depth = r.next();
            const parts = r.many(() => ({ title: r.next(), text: r.next() }));
            const refusal = r.next();
            if (refusal !== "") { parts.push({ title: "your previous answer", text: lastAnswer }, { title: "why it was refused", text: refusal }); }
            const p = await ask("POST", "assistant/prepare", { request, depth, parts, pictures });
            tell("prepared", p.id, p.to, p.model, p.size, p.text, p.instructions, ...list(p.pictures, (x) => [x.name, x.size]));
        },
        async send(r) {
            const id = r.next();
            const pulse = setInterval(async () => { try { tell("heard", (await ask("GET", `assistant/heard?id=${id}`)).heard); } catch {} }, 700);
            try {
                const a = await ask("POST", "assistant/send", { id });
                lastAnswer = JSON.stringify({ summary: a.summary, variants: a.variants, pieces: a.pieces });
                forgetPictures();
                tell("answer", a.usage.input, a.usage.output, pack([a.summary, a.model, flag(a.variants), ...list(a.pieces, (p) => [p.title, p.why, ...list(p.operations.map(own), operation)])]));
            } finally { clearInterval(pulse); }
        },
        async stop(r) { await ask("POST", "assistant/stop", { id: r.next() }); },
        async picture(r) {
            const purpose = r.next();
            const input = Object.assign(document.createElement("input"), { type: "file", accept: "image/png,image/jpeg,image/webp" });
            input.addEventListener("change", async () => {
                const file = input.files[0];
                if (!file) { return; }
                const data = await inBase64(file);
                if (purpose === "ask") {
                    pictures.push({ name: file.name, type: file.type, data });
                    tell("pictures", ...list(pictures.map((p) => p.name)));
                    return;
                }
                try { tell("picture", purpose, (await ask("POST", "picture", { name: file.name, data })).path); } catch (e) { tell("failed", "picture", e.code ?? "failed", e.detail ?? ""); }
            });
            input.click();
        },
        /// The page as the native engine draws it, attached to the next request: for what only a picture shows.
        async photograph(r) {
            const [build, page, width, height, platform, form] = r.rest();
            const bytes = await ask("POST", "native", { build, page, width: Number(width), height: Number(height), platform, form }, true);
            pictures.push({ name: page.replace(/\.html$/, "") + ".png", type: "image/png", data: await inBase64(bytes) });
            tell("pictures", ...list(pictures.map((p) => p.name)));
        },
        async "drop-pictures"() { forgetPictures(); },
    };
    const inBase64 = (blob) => new Promise((done, no) => { const f = new FileReader(); f.onload = () => done(f.result.split(",")[1]); f.onerror = () => no(f.error); f.readAsDataURL(blob); });
    const pictures = [];
    let lastAnswer = "";
    function forgetPictures() {
        pictures.length = 0;
        tell("pictures", 0);
    }

    // ==== The frames ====

    /// Each place of the page marked data-frame holds the previewed page. The next build loads behind the one shown
    /// and takes its place when it is drawn: nothing flashes.
    const frames = new Map();
    function show(id, build, page, width, height, platform, form, theme) {
        const place = document.querySelector(`[data-frame="${id}"]`);
        if (!place) { return; }
        const kept = frames.get(id) ?? { shown: null, next: null };
        if (kept.shown && !place.contains(kept.shown)) { kept.shown = null; }
        const address = `${preview}/${build}/${page}?canvas=${id}&platform=${platform}&form=${form}${theme ? `&theme=${theme}` : ""}`;
        const size = (f) => { f.style.width = `${width}px`; f.style.height = `${height}px`; };
        if (kept.shown?.src === address) { size(kept.shown); return; }
        kept.next?.remove();
        const next = document.createElement("iframe");
        next.setAttribute("sandbox", "allow-scripts allow-same-origin");
        next.title = page;
        next.tabIndex = -1;
        next.style.cssText = "position:absolute;left:0;top:0;border:0;visibility:hidden";
        size(next);
        next.src = address;
        kept.next = next;
        frames.set(id, kept);
        place.append(next);
    }
    function order(id, command, parts) {
        frames.get(id)?.shown?.contentWindow?.postMessage({ command, parts }, preview);
    }
    addEventListener("message", (e) => {
        if (e.origin !== preview || !e.data || typeof e.data.kind !== "string") { return; }
        const kept = frames.get(e.data.frame);
        const from = kept && [kept.next, kept.shown].find((f) => f?.contentWindow === e.source);
        if (!from) { return; }
        if (e.data.kind === "ready" && from === kept.next) {
            const old = kept.shown;
            from.style.visibility = "visible";
            kept.shown = from;
            kept.next = null;
            old?.remove();
            tell("frame-ready", e.data.frame);
            return;
        }
        if (e.data.kind === "layout" || from === kept.shown || e.data.kind === "error") { tell(`frame-${e.data.kind}`, e.data.frame, ...e.data.parts); }
    });

    /// An element that a change has just asked for is drawn some frames later.
    function drawn(id, act, tries = 20) {
        requestAnimationFrame(() => {
            const e = document.getElementById(id);
            if (e) { act(e); } else if (tries > 0) { drawn(id, act, tries - 1); }
        });
    }

    const now = {
        frame(r) { show(...r.rest()); },
        "frame-size"(r) {
            const [id, width, height] = r.rest(), kept = frames.get(id);
            for (const f of [kept?.shown, kept?.next]) { if (f) { f.style.width = `${width}px`; f.style.height = `${height}px`; } }
        },
        "frame-order"(r) { const [id, command, ...parts] = r.rest(); order(id, command, parts); },
        "all-frames"(r) { const [command, ...parts] = r.rest(); for (const id of frames.keys()) { order(id, command, parts); } },
        window(r) { const [build, page] = r.rest(); open(`${preview}/${build}/${page}`, "_blank", "noopener"); },
        remember(r) { const [name, value] = r.rest(); localStorage.setItem(`studio.${name}`, value); if (name === "theme") { theme(); } if (name === "language") { words(); } },
        copy(r) { navigator.clipboard.writeText(r.next()); },
        focus(r) { const [id, all] = r.rest(); drawn(id, (e) => { e.focus(); hold(e); if (all) { e.select?.(); } }); },
        reveal(r) { const [id] = r.rest(); drawn(id, (e) => e.scrollIntoView({ block: "nearest", inline: "nearest" })); },
        caret(r) {
            const [id, from, to] = r.rest(), area = document.getElementById(id);
            if (!area) { return; }
            area.setSelectionRange(Number(from), Number(to));
            const line = area.value.slice(0, Number(from)).split("\n").length;
            area.scrollTop = Math.max(0, (line - 6) * parseFloat(getComputedStyle(area).lineHeight));
        },
    };

    // ==== Preferences ====

    const kept = (name) => localStorage.getItem(`studio.${name}`) ?? "";
    function theme() {
        const chosen = kept("theme");
        if (chosen === "light" || chosen === "dark") { document.documentElement.dataset.theme = chosen; } else { delete document.documentElement.dataset.theme; }
    }
    async function words() {
        const language = kept("language") || (navigator.language.startsWith("fr") ? "fr" : "en");
        document.documentElement.lang = language;
        const [english, chosen] = await Promise.all(["en", language].map(async (l) => (await fetch(`/locales/${l}.json`)).json()));
        tell("words", language, kept("theme"), kept("frames"), ...list(Object.entries({ ...english, ...chosen }), (w) => w));
    }

    // ==== From Froglet ====

    globalThis.froglet = {
        send(channel, payload) {
            const r = new Reader(payload);
            if (Object.hasOwn(now, channel)) { now[channel](r); return; }
            requests[channel]?.(r).catch((e) => {
                if (!e.code) { console.error(e); }
                tell("failed", channel, e.code ?? "failed", e.detail ?? e.message);
            });
        },
    };

    // A change draws a panel again: the field that was held is then another element with the same name. It takes the
    // cursor and the words being typed, so that the keyboard goes on where it was.
    let held = null;
    const nameOf = (e) => e.id || e.getAttribute("aria-label") || e.textContent.trim().slice(0, 60);
    const twins = (e) => [...document.querySelectorAll(e.tagName)].filter((x) => nameOf(x) === nameOf(e));
    const dirty = (e) => "defaultValue" in e && e.type !== "password" && e.value !== held?.start;
    const hold = (e) => { held = nameOf(e) === "" ? null : { element: e, place: twins(e).indexOf(e), start: e.value }; };
    document.addEventListener("focusin", ({ target }) => hold(target));
    // What was given is no longer being typed, and Enter or Escape leaves a field: what stays there asks for it.
    document.addEventListener("change", ({ target }) => { if (target === held?.element) { held.start = target.value; } }, true);
    document.addEventListener("keydown", (e) => { if (e.target.tagName === "INPUT" && (e.key === "Enter" || e.key === "Escape")) { held = null; } }, true);
    // Taking an element away tells it before it goes: whether it was left or taken away is known just after.
    document.addEventListener("focusout", () => {
        const left = held;
        const forget = () => { if (held === left) { held = null; } };
        setTimeout(() => { if (left?.element.isConnected) { forget(); } else { setTimeout(forget, 600); } });
    });
    new MutationObserver(() => {
        if (!held || held.element.isConnected) { return; }
        const { element, place } = held, others = twins(element), next = others[place] ?? others.at(-1);
        if (!next || document.activeElement !== document.body) { return; }
        const words = dirty(element) ? element.value : null;
        next.focus({ preventScroll: true });
        if (words !== null) { next.value = words; }
        try { if (element.selectionStart != null) { next.setSelectionRange(element.selectionStart, element.selectionEnd); } } catch { /* a field with no cursor */ }
    }).observe(document.documentElement, { childList: true, subtree: true });

    // Where the cursor of the code is, for the node it stands in.
    document.addEventListener("selectionchange", () => {
        const area = document.activeElement;
        if (area?.id === "code") { tell("cursor", area.selectionStart); }
    });
    // A pinch on the canvas zooms it instead of the window.
    addEventListener("wheel", (e) => {
        if (!e.ctrlKey && !e.metaKey) { return; }
        e.preventDefault();
        if (e.target.closest?.("[data-well]")) { tell("zoom", e.deltaY < 0 ? 1 : -1); }
    }, { passive: false });
    // What was changed outside is seen when the window is looked at again, and now and then while it is.
    const look = () => { if (document.visibilityState === "visible") { tell("look"); } };
    addEventListener("focus", look);
    setInterval(look, 3000);
    addEventListener("resize", () => tell("resized"));

    theme();
    addEventListener("load", async () => {
        try {
            await words();
            await requests.open();
            await requests.assistant();
        } catch (e) { tell("failed", "open", e.code ?? "failed", e.detail ?? ""); }
    });
})();
