// What the project runs on this computer: its services (databases, caches, test mail) in containers, and its backends,
// ordinary programs. Both are declared in the project's lily.connector.toml:
//
//   [local.postgres]
//   image = "postgres:16-alpine"
//   port = "45432:5432"                      # this computer's port : the container's; only on 127.0.0.1
//   env = ["POSTGRES_HOST_AUTH_METHOD=trust"]
//   donnees = "data/orders.sql"              # the test data, played again by "reset"
//   compte = "select count(*) from orders"   # what a reset counts afterwards (Postgres)
//
//   [backend.api]
//   command = "node server.mjs"
//   folder = "backend"
//   port = 8080
//   env = ["LOG_LEVEL=info"]
//   secrets = ["STRIPE_KEY"]                 # names only: the values are in the computer's keychain
//
//   [flow.order]
//   when = "page"                            # see flows.mjs
//
// The file format is the one studio/tools/lily-services.mjs already reads, with [backend.*] added. Nothing is
// downloaded without being asked: starting a service whose image is not on this computer answers what would be
// downloaded, from where and how large, and waits for `download: true`.

import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import http from "node:http";
import net from "node:net";
import { basename, join } from "node:path";
import { run } from "./compile.mjs";
import { fail } from "./files.mjs";

export const DECLARED_IN = "lily.connector.toml";
const NAME = /^[a-z][a-z0-9-]{0,30}$/;
const FLOW = /^[a-z][A-Za-z0-9]{0,40}$/;
const IMAGE = /^[a-z0-9]+(?:[._/:-][a-z0-9._-]+)*(?::[A-Za-z0-9._-]+)?(?:@sha256:[a-f0-9]{64})?$/;
const VARIABLE = /^[A-Za-z_][A-Za-z0-9_]{0,63}$/;
const MOST_LINES = 2000;

/// What the Studio offers to add. Any other image can be written by hand in the file.
export const CATALOGUE = [
    { kind: "postgres", name: "postgres", image: "postgres:16-alpine", inside: 5432, port: 45432, env: ["POSTGRES_HOST_AUTH_METHOD=trust"] },
    { kind: "redis", name: "redis", image: "redis:7-alpine", inside: 6379, port: 46379, env: [] },
    { kind: "mail", name: "mail", image: "axllent/mailpit:latest", inside: 8025, port: 48025, also: [[41025, 1025]], env: [] },
];

function value(text) {
    if (text.startsWith("[")) { return [...text.matchAll(/"((?:[^"\\]|\\.)*)"/g)].map((m) => unquoted(m[1])); }
    const quoted = /^"((?:[^"\\]|\\.)*)"/.exec(text);
    if (quoted) { return unquoted(quoted[1]); }
    const bare = text.replace(/\s*#.*$/, "");
    if (bare === "true" || bare === "false") { return bare === "true"; }
    return bare !== "" && !Number.isNaN(Number(bare)) ? Number(bare) : bare;
}

const unquoted = (s) => s.replace(/\\(["\\])/g, "$1");

/// The sections [local.<name>], [backend.<name>] and [flow.<name>] of the file.
export function declared(text) {
    const services = [], backends = [], flows = [];
    let current = null;
    text.split(/\r?\n/).forEach((raw, i) => {
        const line = raw.trim();
        const section = /^\[([^\]]+)\]/.exec(line);
        if (section) {
            const [, group, name] = /^(local|backend|flow)\.(.+)$/.exec(section[1].trim()) ?? [];
            current = group && (group === "flow" ? FLOW : NAME).test(name) ? { name, line: i + 1 } : null;
            if (current) { ({ local: services, backend: backends, flow: flows })[group].push(current); }
            return;
        }
        const pair = /^([A-Za-z_][\w-]*)\s*=\s*(.+)$/.exec(line);
        if (pair && current && pair[1] !== "name" && pair[1] !== "line") { current[pair[1]] = value(pair[2]); }
    });
    return {
        services: services.filter((s) => typeof s.image === "string" && IMAGE.test(s.image)),
        backends: backends.filter((b) => typeof b.command === "string" && b.command.trim() !== ""),
        flows,
    };
}

export function kindOf(image) {
    const i = image.toLowerCase();
    return i.includes("postgres") ? "postgres" : i.includes("redis") || i.includes("valkey") ? "redis" : i.includes("mailpit") ? "mail" : "other";
}

const list = (v) => (v === undefined ? [] : [].concat(v).map(String));

/// The ports of a service: [{ here, inside }].
export function portsOf(service) {
    return list(service.port).map((p) => /^(\d{2,5}):(\d{2,5})$/.exec(p)).filter(Boolean)
        .map((m) => ({ here: Number(m[1]), inside: Number(m[2]) })).filter((p) => p.here < 65536 && p.inside < 65536);
}

/// The variables a running service gives to the project's backends.
export function addressesOf(service) {
    const at = (inside) => portsOf(service).find((p) => p.inside === inside)?.here;
    const kind = kindOf(service.image);
    if (kind === "postgres" && at(5432)) { return { DATABASE_URL: `postgres://postgres@127.0.0.1:${at(5432)}/postgres` }; }
    if (kind === "redis" && at(6379)) { return { REDIS_URL: `redis://127.0.0.1:${at(6379)}` }; }
    if (kind === "mail" && at(1025)) { return { SMTP_URL: `smtp://127.0.0.1:${at(1025)}` }; }
    return {};
}

/// Splits a command into its words, quotes read; there is no shell.
export function words(command) {
    return [...command.matchAll(/"([^"]*)"|'([^']*)'|(\S+)/g)].map((m) => m[1] ?? m[2] ?? m[3]);
}

const pause = (ms) => new Promise((r) => setTimeout(r, ms));

export function answers(port) {
    return new Promise((done) => {
        const socket = net.connect({ host: "127.0.0.1", port, timeout: 600 });
        socket.on("connect", () => { socket.destroy(); done(true); });
        for (const e of ["error", "timeout"]) { socket.on(e, () => { socket.destroy(); done(false); }); }
    });
}

function request(method, port, path) {
    return new Promise((done) => {
        const r = http.request({ host: "127.0.0.1", port, path, method, timeout: 3000 }, (res) => { res.resume(); res.on("end", () => done(res.statusCode)); });
        r.on("error", () => done(0));
        r.on("timeout", () => { r.destroy(); done(0); });
        r.end();
    });
}

const firstError = (text) => {
    const lines = text.split(/\r?\n/).map((l) => l.trim()).filter(Boolean);
    return lines.find((l) => /error|denied|not found|unable|cannot/i.test(l)) || lines[0] || "";
};

export class Services {
    constructor(files, { engine = "docker", keychain = null, exec = run } = {}) {
        this.files = files;
        this.engine = engine;
        this.keychain = keychain;
        this.exec = exec;
        this.programs = new Map();
        this.busy = new Set();
        this.lines = [];
        this.count = 0;
    }

    /// What the project declares: as it is saved, or as the editor holds it.
    read(text = null) {
        return text !== null ? declared(text) : declared(existsSync(join(this.files.root, DECLARED_IN)) ? this.files.read(DECLARED_IN).text : "");
    }

    say(source, text, level = "") {
        for (const line of String(text).split(/\r?\n/)) {
            if (line === "") { continue; }
            this.lines.push({ n: ++this.count, at: Date.now(), source, text: line.slice(0, 2000), level });
        }
        if (this.lines.length > MOST_LINES) { this.lines.splice(0, this.lines.length - MOST_LINES); }
    }

    log(since = 0, source = "") {
        return this.lines.filter((l) => l.n > since && (source === "" || l.source === source));
    }

    container(name) {
        return `lily-${basename(this.files.root)}-${name}`.toLowerCase().replace(/[^a-z0-9_.-]/g, "-");
    }

    one(group, name) {
        const found = this.read()[group].find((s) => s.name === name);
        return found ?? fail(404, "no-service", name);
    }

    /// `ready`, `stopped` (installed, not running) or `missing`.
    async engineState() {
        const r = await this.exec(this.engine, ["version", "--format", "{{.Server.Version}}"], { wait: 8000 });
        return r.code === 0 ? "ready" : /ENOENT/.test(r.err) ? "missing" : "stopped";
    }

    async state() {
        const { services, backends } = this.read();
        const engine = await this.engineState();
        let alive = new Set();
        if (engine === "ready" && services.length > 0) {
            const r = await this.exec(this.engine, ["ps", "--filter", `name=${this.container("")}`, "--format", "{{.Names}}"], { wait: 8000 });
            alive = new Set(r.out.split(/\r?\n/).map((l) => l.trim()).filter(Boolean));
        }
        return {
            file: DECLARED_IN,
            engine,
            services: services.map((s) => ({
                name: s.name, image: s.image, kind: kindOf(s.image), ports: portsOf(s), line: s.line,
                env: list(s.env), data: s.donnees ?? "", gives: addressesOf(s),
                state: this.busy.has(`local.${s.name}`) ? "starting" : alive.has(this.container(s.name)) ? "running" : "stopped",
            })),
            backends: await Promise.all(backends.map(async (b) => {
                const program = this.programs.get(b.name);
                const running = program && program.exit === null;
                const secrets = list(b.secrets).filter((n) => VARIABLE.test(n));
                return {
                    name: b.name, command: b.command, folder: b.folder ?? "", port: Number(b.port) || 0, line: b.line, env: list(b.env),
                    secrets: await Promise.all(secrets.map(async (n) => ({ name: n, set: await this.hasSecret(b.name, n) }))),
                    state: running ? (b.port && !(await answers(Number(b.port))) ? "starting" : "running") : program?.exit ? "failed" : "stopped",
                    exit: program?.exit ?? null,
                };
            })),
            catalogue: CATALOGUE.filter((c) => !services.some((s) => kindOf(s.image) === c.kind)),
        };
    }

    // ==== Services in containers ====

    async start(name, { download = false } = {}) {
        const s = this.one("services", name);
        const state = await this.engineState();
        if (state !== "ready") { fail(409, `engine-${state}`, this.engine); }
        if (this.busy.has(`local.${name}`)) { return { started: false }; }
        this.busy.add(`local.${name}`);
        try {
            const container = this.container(name);
            const running = await this.exec(this.engine, ["ps", "-q", "--filter", `name=^${container}$`], { wait: 8000 });
            if (running.out.trim() !== "") { return { started: true }; }
            const image = await this.exec(this.engine, ["image", "inspect", s.image], { wait: 15000 });
            if (image.code !== 0) {
                if (!download) { return { started: false, download: { image: s.image, from: registryOf(s.image), size: await this.sizeOf(s.image) } }; }
                this.say(name, `${this.engine} pull ${s.image}`);
                const pulled = await this.exec(this.engine, ["pull", "--quiet", s.image], { wait: 900000 });
                if (pulled.code !== 0) { fail(502, "not-downloaded", firstError(pulled.err)); }
            }
            const args = ["run", "-d", "--rm", "--name", container, "--label", `lily.project=${basename(this.files.root)}`];
            for (const p of portsOf(s)) { args.push("-p", `127.0.0.1:${p.here}:${p.inside}`); }
            for (const e of list(s.env)) { args.push("-e", e); }
            args.push(s.image);
            const made = await this.exec(this.engine, args, { wait: 60000 });
            if (made.code !== 0) {
                this.say(name, firstError(made.err), "error");
                fail(502, "not-started", firstError(made.err));
            }
            this.say(name, `${s.image} · ${portsOf(s).map((p) => `127.0.0.1:${p.here}`).join(", ")}`);
            if (!(await this.ready(s))) { fail(504, "no-answer", name); }
            if (s.donnees) { await this.reset(name); }
            return { started: true };
        } finally { this.busy.delete(`local.${name}`); }
    }

    /// The size a download would have, as the registry says it for this computer, in bytes; 0 when it does not say.
    async sizeOf(image) {
        const r = await this.exec(this.engine, ["manifest", "inspect", "-v", image], { wait: 20000 });
        if (r.code !== 0) { return 0; }
        try {
            const all = [].concat(JSON.parse(r.out));
            const cpu = process.arch === "x64" ? "amd64" : process.arch;
            const mine = all.find((m) => m.Descriptor?.platform?.os === "linux" && m.Descriptor.platform.architecture === cpu) ?? all[0];
            const layers = (mine.OCIManifest ?? mine.SchemaV2Manifest)?.layers ?? [];
            return layers.reduce((sum, l) => sum + (Number(l.size) || 0), 0);
        } catch { return 0; }
    }

    async stop(name) {
        this.one("services", name);
        const r = await this.exec(this.engine, ["stop", "-t", "2", this.container(name)], { wait: 30000 });
        if (r.code === 0) { this.say(name, "stopped"); }
        return { stopped: r.code === 0 };
    }

    async ready(s) {
        const container = this.container(s.name), kind = kindOf(s.image);
        for (let i = 0; i < 60; i++) {
            const inside = (...command) => this.exec(this.engine, ["exec", container, ...command], { wait: 5000 });
            const ok = kind === "postgres" ? (await inside("pg_isready", "-U", "postgres")).code === 0
                : kind === "redis" ? /PONG/.test((await inside("redis-cli", "ping")).out)
                : kind === "mail" ? (await request("GET", portsOf(s).find((p) => p.inside === 8025)?.here ?? 8025, "/api/v1/messages")) === 200
                : portsOf(s).length === 0 || (await answers(portsOf(s)[0].here));
            if (ok) { return true; }
            await pause(500);
        }
        this.say(s.name, "no answer after 30 s", "error");
        return false;
    }

    /// Brings a service back to its test data.
    async reset(name) {
        const s = this.one("services", name);
        const container = this.container(name), kind = kindOf(s.image);
        const data = s.donnees ? this.files.read(String(s.donnees)).text : "";
        if (kind === "postgres") {
            const r = await this.exec(this.engine, ["exec", "-i", container, "psql", "-U", "postgres", "-v", "ON_ERROR_STOP=1", "-q"], { input: data });
            if (r.code !== 0) {
                this.say(name, firstError(r.err), "error");
                fail(502, "bad-data", firstError(r.err));
            }
            if (!s.compte) { return { count: -1 }; }
            const c = await this.exec(this.engine, ["exec", container, "psql", "-U", "postgres", "-tA", "-c", String(s.compte)], { wait: 15000 });
            return { count: c.code === 0 ? Number(c.out.trim()) : -1 };
        }
        if (kind === "redis") {
            const r = await this.exec(this.engine, ["exec", "-i", container, "redis-cli"], { input: "FLUSHALL\n" + data });
            const c = await this.exec(this.engine, ["exec", container, "redis-cli", "DBSIZE"], { wait: 15000 });
            if (r.code !== 0) { fail(502, "bad-data", firstError(r.err)); }
            return { count: Number(/\d+/.exec(c.out)?.[0] ?? -1) };
        }
        if (kind === "mail") {
            const port = portsOf(s).find((p) => p.inside === 8025)?.here ?? 8025;
            if ((await request("DELETE", port, "/api/v1/messages")) !== 200) { fail(502, "bad-data", name); }
            return { count: 0 };
        }
        return fail(400, "no-reset", name);
    }

    /// The last lines a container wrote.
    async output(name) {
        this.one("services", name);
        const r = await this.exec(this.engine, ["logs", "--tail", "200", this.container(name)], { wait: 15000 });
        return { lines: (r.out + r.err).split(/\r?\n/).filter(Boolean).slice(-200) };
    }

    // ==== Backends ====

    secretName(backend, name) {
        return `${basename(this.files.root)}/${backend}/${name}`;
    }

    async hasSecret(backend, name) {
        return this.keychain ? this.keychain.has(this.secretName(backend, name)) : false;
    }

    async setSecret(backend, name, text) {
        const b = this.one("backends", backend);
        if (!this.keychain || !list(b.secrets).includes(name) || !VARIABLE.test(name)) { fail(400, "no-secret", name); }
        await this.keychain.set(this.secretName(backend, name), text);
        return { set: true };
    }

    async startBackend(name) {
        const b = this.one("backends", name);
        if (this.programs.get(name)?.exit === null) { return { started: true }; }
        const folder = b.folder ? this.files.place(String(b.folder)) : this.files.root;
        if (!existsSync(folder)) { fail(404, "no-folder", String(b.folder)); }
        if (b.port && (await answers(Number(b.port)))) { fail(409, "port-taken", String(b.port)); }
        const env = { ...process.env };
        delete env.ANTHROPIC_API_KEY;
        for (const s of this.read().services) { Object.assign(env, addressesOf(s)); }
        for (const e of list(b.env)) {
            const at = e.indexOf("=");
            if (at > 0 && VARIABLE.test(e.slice(0, at))) { env[e.slice(0, at)] = e.slice(at + 1); }
        }
        if (b.port) { env.PORT = String(b.port); }
        for (const s of list(b.secrets).filter((n) => VARIABLE.test(n))) {
            const kept = this.keychain ? await this.keychain.get(this.secretName(name, s)) : null;
            if (kept === null) { fail(409, "secret-missing", s); }
            env[s] = kept;
        }
        const [program, ...args] = words(b.command);
        const child = spawn(program, args, { cwd: folder, env, windowsHide: true, stdio: ["ignore", "pipe", "pipe"], detached: process.platform !== "win32" });
        const entry = { child, exit: null };
        this.programs.set(name, entry);
        this.say(name, `$ ${b.command}`);
        child.stdout.on("data", (t) => this.say(name, t));
        child.stderr.on("data", (t) => this.say(name, t, "error"));
        child.on("error", (e) => { entry.exit = -1; this.say(name, e.message, "error"); });
        child.on("close", (code) => { entry.exit = entry.asked ? 0 : (code ?? -1); this.say(name, `ended (${code ?? "stopped"})`, code && !entry.asked ? "error" : ""); });
        return { started: true };
    }

    async stopBackend(name) {
        const entry = this.programs.get(name);
        if (!entry || entry.exit !== null) { return { stopped: false }; }
        entry.asked = true;
        const kill = (signal) => { try { process.platform === "win32" ? entry.child.kill(signal) : process.kill(-entry.child.pid, signal); } catch {} };
        kill("SIGTERM");
        for (let i = 0; i < 20 && entry.exit === null; i++) { await pause(100); }
        if (entry.exit === null) { kill("SIGKILL"); }
        return { stopped: true };
    }

    // ==== Declaring ====

    /// The text of the file with a service of the catalogue added, on free ports.
    async added(kind) {
        const wanted = CATALOGUE.find((c) => c.kind === kind) ?? fail(400, "no-service", kind);
        const text = existsSync(join(this.files.root, DECLARED_IN)) ? this.files.read(DECLARED_IN).text : "";
        const taken = new Set(declared(text).services.flatMap(portsOf).map((p) => p.here));
        const names = new Set(declared(text).services.map((s) => s.name));
        const free = async (from) => {
            for (let p = from; p < from + 200; p++) { if (!taken.has(p) && !(await answers(p))) { taken.add(p); return p; } }
            return fail(409, "port-taken", String(from));
        };
        const ports = [];
        for (const [here, inside] of [[wanted.port, wanted.inside], ...(wanted.also ?? [])]) { ports.push(`"${await free(here)}:${inside}"`); }
        let name = wanted.name;
        for (let i = 2; names.has(name); i++) { name = `${wanted.name}-${i}`; }
        const lines = [`[local.${name}]`, `image = "${wanted.image}"`, `port = ${ports.length === 1 ? ports[0] : `[${ports.join(", ")}]`}`];
        if (wanted.env.length > 0) { lines.push(`env = [${wanted.env.map((e) => `"${e}"`).join(", ")}]`); }
        const before = text === "" ? "" : text.replace(/\s*$/, "\n\n");
        return { path: DECLARED_IN, text: before + lines.join("\n") + "\n", name };
    }

    /// Stops the programs the editor started. The containers stay: they are stopped by hand.
    async close() {
        await Promise.all([...this.programs.keys()].map((name) => this.stopBackend(name)));
    }
}

/// Where an image comes from: the host its name starts with, else Docker Hub.
export function registryOf(image) {
    const first = image.split("/")[0];
    return image.includes("/") && /[.:]|^localhost$/.test(first) ? first : "Docker Hub (hub.docker.com)";
}
