// The project's flows in the editor: what declares them, their runs, and what is published to run them elsewhere.
//
// A flow is a Froglet function of src/flows/<name>.flet with the file's own name. When it runs is declared beside the
// services, in lily.connector.toml; without a section it only runs by hand:
//
//   [flow.order]
//   when = "page"              # the page sends "order"; or "every 10m", "at 07:30", "hand"
//   secrets = ["STRIPE_KEY"]   # names only: the values are in the computer's keychain

import { createHash, randomBytes } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { fail } from "./files.mjs";
import { Steps, runFlow, until } from "./flow-host.mjs";
import { addressesOf } from "./services.mjs";

const NAME = /^[a-z][A-Za-z0-9]{0,40}$/;
const VARIABLE = /^[A-Za-z_][A-Za-z0-9_]{0,63}$/;
const beside = (name) => fileURLToPath(new URL(name, import.meta.url));
const MOST_SEEN = 5000;

/// What stands between a page and its flows: `send("order", …)` runs the flow `order`, whose answer comes back to
/// `onMessage` under the same name, or under `order-failed`.
export const TRANSPORT = `(() => {
    const at = new URL("flows/", document.currentScript.src);
    const page = globalThis.froglet = globalThis.froglet ?? {};
    page.send = async (channel, payload) => {
        if (!/^[a-z][A-Za-z0-9]{0,40}$/.test(channel)) { return; }
        let name = channel, text;
        try {
            const answer = await fetch(new URL(channel, at), { method: "POST", headers: { "Content-Type": "text/plain" }, body: payload });
            text = await answer.text();
            if (!answer.ok) { name += "-failed"; }
        } catch (e) { name += "-failed"; text = String(e.message); }
        page.message?.(name, text);
    };
})();
`;

/// On the canvas a page is drawn, not used: what it sends is not done.
export const SILENT = "globalThis.froglet = { send() {} };\n";

export class Flows {
    constructor({ files, compiler, services, keychain, folder = join(homedir(), process.platform === "darwin" ? "Library/Application Support" : ".config", "LilyFrame Studio", "flows") }) {
        Object.assign(this, { files, compiler, services, keychain });
        this.store = join(folder, `${basename(files.root)}-${createHash("sha256").update(files.root).digest("hex").slice(0, 12)}.json`);
        this.runs = new Map();
        this.ready = new Map();
    }

    kit() {
        return { steps: readFileSync(beside("steps.flet"), "utf8"), data: readFileSync(beside("data.flet"), "utf8") };
    }

    names() {
        const { sources } = this.compiler.folders();
        const from = `${sources}/flows/`;
        return this.files.list().map((f) => f.path).filter((p) => p.startsWith(from) && p.endsWith(".flet")).map((p) => p.slice(from.length, -5))
            .filter((n) => NAME.test(n) && n !== "steps" && n !== "data");
    }

    source(name) { return this.files.read(`${this.compiler.folders().sources}/flows/${name}.flet`).text; }

    async state() {
        const { flows } = this.services.read();
        return { flows: await Promise.all(flows.map(async (f) => ({
            name: f.name, when: String(f.when ?? "hand"),
            secrets: await Promise.all([].concat(f.secrets ?? []).map(String).filter((n) => VARIABLE.test(n)).map(async (n) => ({ name: n, set: await this.keychain.has(this.secretName(n)) }))),
        }))) };
    }

    secretName(name) { return `${basename(this.files.root)}/flows/${name}`; }

    async setSecret(name, secret) {
        if (!this.services.read().flows.some((f) => [].concat(f.secrets ?? []).includes(name)) || !VARIABLE.test(name)) { fail(400, "no-secret", String(name)); }
        await this.keychain.set(this.secretName(name), secret);
        return { set: true };
    }

    steps() {
        const { services, backends } = this.services.read();
        return new Steps({
            addresses: () => Object.assign({}, ...services.map(addressesOf)),
            programs: () => Object.fromEntries(backends.filter((b) => b.port).map((b) => [b.name, `http://127.0.0.1:${b.port}`])),
            secret: (name) => this.keychain.get(this.secretName(name)),
            store: this.store,
            say: (text) => this.services.say("flow", text),
        });
    }

    /// The module of a flow, built once for the same sources.
    async module(name, texts, removed) {
        if (!NAME.test(name)) { fail(400, "bad-name", String(name)); }
        const from = createHash("sha256").update(JSON.stringify([name, texts, removed, this.files.sources().map((f) => [f.path, f.revision])])).digest("hex");
        const kept = this.ready.get(name);
        if (kept?.from === from) { return kept; }
        const made = await this.compiler.program(`flows/${name}.flet`, texts, removed);
        if (made.out) {
            if (kept) { rmSync(kept.out, { recursive: true, force: true }); }
            const ready = { from, ...made, module: `file://${join(made.out, `${name}.js`)}` };
            this.ready.set(name, ready);
            return ready;
        }
        return made;
    }

    /// What the compiler says of a flow as the editor holds it.
    async check({ name, texts, removed }) {
        const built = await this.module(name, texts, removed ?? []);
        return { problems: built.out ? [] : built.problems };
    }

    /// Starts a run by hand. `texts` are the sources as the editor holds them, the flow's own telling its steps.
    async start({ name, input, texts, removed }) {
        const built = await this.module(name, texts, removed ?? []);
        if (!built.out) { return { run: "", problems: built.problems }; }
        const id = randomBytes(12).toString("hex");
        const stop = new AbortController();
        const run = { seen: [], end: null, stop };
        // A run is shown on the screen: the secrets it reads are not.
        const hidden = new Set(), steps = this.steps(), read = steps.secret;
        steps.secret = async (n) => { const value = await read(n); if (value) { hidden.add(value); } return value; };
        const shown = (text) => { let out = text?.slice(0, 100000); for (const s of hidden) { out = out?.replaceAll(s, "•••"); } return out; };
        this.runs.set(id, run);
        for (const old of this.runs.keys()) { if (this.runs.size <= 20) { break; } this.runs.delete(old); }
        runFlow({
            module: built.module, name, input: input ?? null, steps, wait: 600000, signal: stop.signal,
            seen: (m) => { if (run.seen.length < MOST_SEEN) { run.seen.push({ ...m, text: shown(m.text), answer: shown(m.answer), trouble: shown(m.trouble) }); } },
        }).then((end) => { run.end = { ...end, answer: shown(end.answer), trouble: shown(end.trouble) }; });
        return { run: id, problems: [] };
    }

    seen(id, since) {
        const run = this.runs.get(id) ?? fail(404, "no-run", String(id));
        return { seen: run.seen.slice(since), end: run.end };
    }

    stop(id) {
        this.runs.get(id)?.stop.abort();
        return { stopped: true };
    }

    /// A page of the preview sent something: the flow of that name answers, when it is declared for pages.
    async answer(name, input, { texts, removed }) {
        const declared = this.services.read(texts["lily.connector.toml"]).flows.find((f) => f.name === name);
        if (!declared || declared.when !== "page") { fail(404, "no-flow", name); }
        const built = await this.module(name, texts, removed);
        if (!built.out) { fail(500, "flow-not-built", built.problems[0]?.message ?? name); }
        const end = await runFlow({ module: built.module, name, input, steps: this.steps(), wait: 60000 });
        this.services.say(name, end.trouble ? `${end.trouble} (${end.time} ms)` : `answered in ${end.time} ms`, end.trouble ? "error" : "");
        if (end.trouble) { fail(500, "flow-failed", end.trouble); }
        return end.answer;
    }

    /// Writes what runs the flows elsewhere beside the published site: the programs, this host and a small server.
    async prepare() {
        const flows = this.services.read().flows.filter((f) => this.names().includes(f.name) && (f.when === "page" || until(String(f.when ?? "")) !== null));
        const ready = new Map();
        // All of them compile, or none is written: half a server would answer some pages only.
        for (const f of flows) {
            const built = await this.module(f.name, {}, []);
            if (!built.out) { return { folder: "", files: [], needs: [], problems: built.problems }; }
            ready.set(f.name, built);
        }
        return { flows, ready, problems: [] };
    }

    async publish(folder, prepared = null) {
        const plan = prepared ?? await this.prepare();
        if (!plan.ready) { return plan; }
        const { flows, ready } = plan;
        if (flows.length === 0) { return { folder: "", files: [], needs: [], problems: [] }; }
        const to = `${folder}-server`, written = [], list = {};
        const put = (path, act) => { mkdirSync(dirname(join(to, path)), { recursive: true }); act(join(to, path)); written.push(`${basename(to)}/${path}`); };
        for (const f of flows) {
            const built = ready.get(f.name);
            for (const file of [`${f.name}.js`, "froglet-vm.js"]) { put(`flows/${f.name}/${file}`, (at) => copyFileSync(join(built.out, file), at)); }
            list[f.name] = { when: f.when, secrets: [].concat(f.secrets ?? []) };
        }
        put("flows.json", (at) => writeFileSync(at, JSON.stringify(list, null, 2) + "\n"));
        put("flow-host.mjs", (at) => copyFileSync(beside("flow-host.mjs"), at));
        put("serve.mjs", (at) => copyFileSync(beside("serve.mjs"), at));
        put("package.json", (at) => { if (!existsSync(at)) { writeFileSync(at, JSON.stringify({ private: true, type: "module", scripts: { start: "node serve.mjs" }, engines: { node: ">=22" } }, null, 2) + "\n"); } });
        // What has to be given to the server where it runs, by what its flows use.
        const code = flows.map((f) => this.source(f.name)).join("\n");
        const needs = [
            ...(/\bquery\(/.test(code) ? ["DATABASE_URL"] : []), ...(/\bmail\(/.test(code) ? ["SMTP_URL", "MAIL_FROM"] : []),
            ...[...code.matchAll(/\bprogram\("([^"\\]+)"/g)].map((m) => `PROGRAM_${m[1].toUpperCase().replaceAll("-", "_")}`),
            ...Object.values(list).flatMap((f) => f.secrets),
        ];
        return { folder: basename(to), files: written, needs: [...new Set(needs)], problems: [] };
    }

    close() {
        for (const run of this.runs.values()) { run.stop.abort(); }
    }
}
