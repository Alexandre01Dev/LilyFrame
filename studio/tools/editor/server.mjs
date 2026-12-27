// The editor's local server. Two addresses of this computer, and nothing outside of it:
//
//   the editor   its own page and the operations on the project, each asking for the token the launcher put in the
//                address it opened (after the #, so it is in no request line and no log);
//   the preview  the built pages of the project, on another origin: a page of the project cannot reach the editor's
//                operations, only exchange messages with the frame that holds it.

import { createServer } from "node:http";
import { randomBytes, timingSafeEqual } from "node:crypto";
import { existsSync, readFileSync, statSync } from "node:fs";
import { basename, extname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { Compiler, drawsWidths, findFrog, linked, problems, run } from "./compile.mjs";
import { Flows, SILENT, TRANSPORT } from "./flows.mjs";
import { ProjectFiles, fail } from "./files.mjs";
import { Services } from "./services.mjs";
import { Keychain } from "./keychain.mjs";
import { Assistant } from "./assistant.mjs";
import { findEngine, nativePicture } from "./native.mjs";

const TYPES = {
    ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".mjs": "text/javascript; charset=utf-8", ".css": "text/css; charset=utf-8",
    ".json": "application/json; charset=utf-8", ".svg": "image/svg+xml", ".png": "image/png", ".jpg": "image/jpeg", ".jpeg": "image/jpeg", ".webp": "image/webp",
    ".gif": "image/gif", ".avif": "image/avif", ".ico": "image/x-icon", ".woff2": "font/woff2", ".woff": "font/woff", ".ttf": "font/ttf",
    ".wasm": "application/wasm", ".mp4": "video/mp4", ".webm": "video/webm", ".mp3": "audio/mpeg", ".txt": "text/plain; charset=utf-8", ".bmp": "image/bmp",
};
const LARGEST_REQUEST = 40 * 1024 * 1024;

class File { constructor(bytes, type) { this.bytes = bytes; this.type = type; } }

function listen(port, handler) {
    return new Promise((done, failed) => {
        const server = createServer(async (request, response) => {
            const set = (name, value) => response.setHeader(name, value);
            set("X-Content-Type-Options", "nosniff");
            set("Cache-Control", "no-store");
            set("Referrer-Policy", "no-referrer");
            set("Cross-Origin-Resource-Policy", "same-site");
            try {
                if (request.headers.host !== `127.0.0.1:${server.address().port}`) { fail(403, "bad-host"); }
                const answer = await handler(request, response, new URL(request.url, `http://${request.headers.host}`));
                if (answer === undefined) { fail(404, "not-found"); }
                if (answer instanceof File) {
                    set("Content-Type", answer.type);
                    response.end(answer.bytes);
                } else {
                    set("Content-Type", TYPES[".json"]);
                    response.end(JSON.stringify(answer));
                }
            } catch (e) {
                if (!e.status) { console.error(e); }
                response.statusCode = e.status && e.status !== 499 ? e.status : e.status === 499 ? 409 : 500;
                set("Content-Type", TYPES[".json"]);
                response.end(JSON.stringify({ error: e.code && e.status ? e.code : "failed", detail: e.status ? e.detail ?? "" : "" }));
            }
        });
        server.on("error", failed);
        server.listen(port, "127.0.0.1", () => done({ server, origin: `http://127.0.0.1:${server.address().port}` }));
    });
}

async function words(request) {
    const parts = [];
    let size = 0;
    for await (const part of request) {
        size += part.length;
        if (size > LARGEST_REQUEST) { fail(413, "too-large"); }
        parts.push(part);
    }
    return Buffer.concat(parts).toString("utf8");
}

async function body(request) {
    const text = await words(request);
    try { return JSON.parse(text); } catch { return fail(400, "bad-request"); }
}

/// Builds the editor's own page with the same compiler as the project's.
export async function buildEditor(frog, out) {
    const folder = fileURLToPath(new URL("../../editor", import.meta.url));
    const locales = fileURLToPath(new URL("../../locales", import.meta.url));
    const made = await run(frog, ["build", "--target", "web", "src", "-o", out], { cwd: folder });
    if (made.code !== 0 || !existsSync(join(out, "editor.html"))) { fail(500, "editor-not-built", (made.err || made.out).slice(0, 4000)); }
    return { out, locales };
}

export async function launch({ folder, frog: asked, engine: askedEngine, port = 0, keychain = new Keychain(), choices, containers, flowStore }) {
    const files = new ProjectFiles(folder);
    const { frog, version } = await findFrog(asked);
    const engine = findEngine(askedEngine);
    const compiler = new Compiler(files, frog);
    const { out, locales } = await buildEditor(frog, join(compiler.work, "editor"));
    const services = new Services(files, { keychain, engine: containers ?? "docker" });
    const widths = await drawsWidths(frog, join(compiler.work, "widths"));
    const assistant = new Assistant({ keychain, choices, widths, allowed: () => /^\s*feature lilyframe\.ai runtime\s*$/m.test(files.read("project.pad").text) });
    const flows = new Flows({ files, compiler, services, keychain, folder: flowStore });
    const token = randomBytes(32).toString("base64url");
    const heard = new Map();

    const preview = await listen(0, async (request, response, url) => {
        response.setHeader("Content-Security-Policy", `frame-ancestors ${editor.origin}`);
        // A page of the preview runs a flow. The build's name is a secret of this window, and only its own pages may ask.
        const [, of, flow] = /^\/([0-9a-f]{24})\/flows\/([a-zA-Z0-9]+)$/.exec(url.pathname) ?? [];
        if (flow && request.method === "POST") {
            if (request.headers.origin !== preview.origin || !compiler.sources.has(of)) { fail(403, "bad-origin"); }
            return new File(Buffer.from(await flows.answer(flow, await words(request), compiler.sources.get(of))), "text/plain; charset=utf-8");
        }
        if (request.method !== "GET") { fail(405, "read-only"); }
        if (/^\/[0-9a-f]{24}\/flows\.js$/.test(url.pathname)) { return new File(Buffer.from(TRANSPORT), TYPES[".js"]); }
        if (url.pathname === "/silent.js") { return new File(Buffer.from(SILENT), TYPES[".js"]); }
        if (url.pathname === "/bridge.js") { return new File(readFileSync(join(out, "bridge.js")), TYPES[".js"]); }
        const [, build, path] = /^\/([0-9a-f]{24})\/(.+)$/.exec(decodeURIComponent(url.pathname)) ?? [];
        const bytes = build ? compiler.file(build, path) : null;
        if (bytes === null) { return undefined; }
        const type = TYPES[extname(path).toLowerCase()] ?? "application/octet-stream";
        if (!path.endsWith(".html")) { return new File(bytes, type); }
        const page = bytes.toString("utf8");
        if (!url.searchParams.has("canvas")) { return new File(Buffer.from(linked(page, `/${build}/flows.js`)), type); }
        return new File(page.replace(/<head>/i, (head) => `${head}<script src="/silent.js"></script><script src="/bridge.js" data-editor="${editor.origin}"></script>`), type);
    });

    const operations = {
        "GET project": () => ({
            name: basename(files.root), files: files.list(), sources: files.sources(), folders: compiler.folders(),
            compiler: version, engine: engine !== "", preview: preview.origin,
        }),
        "GET revisions": () => ({ revisions: Object.fromEntries(files.sources().map((f) => [f.path, f.revision])) }),
        "GET file": (_, url) => files.read(url.searchParams.get("path") ?? ""),
        "POST save": ({ changes }) => ({ written: files.save(changes) }),
        "POST build": ({ slot, texts, removed }) => {
            if (!["canvas", "proposal", "preview"].includes(slot) || !texts || typeof texts !== "object" || !Array.isArray(removed ?? [])) { fail(400, "bad-request"); }
            if (!Object.values(texts).every((t) => typeof t === "string")) { fail(400, "bad-request"); }
            return compiler.build(slot, texts, removed ?? []);
        },
        "POST publish": async () => {
            const plan = await flows.prepare();
            if (!plan.ready) {
                return { folder: "", files: [], others: [], problems: plan.problems, server: { folder: "", files: [], needs: [] } };
            }
            const pages = plan.flows.some((f) => f.when === "page");
            const made = await compiler.publish(pages ? TRANSPORT : "");
            if (!made.folder) { return made; }
            const server = await flows.publish(made.folder, plan);
            return { ...made, problems: [...made.problems, ...server.problems], server: { folder: server.folder, files: server.files, needs: server.needs } };
        },
        "GET flows": async () => ({ ...flows.kit(), ...(await flows.state()) }),
        "POST flow/check": (wanted) => flows.check(wanted),
        "POST flow/run": (wanted) => flows.start(wanted),
        "GET flow/seen": (_, url) => flows.seen(url.searchParams.get("run"), Number(url.searchParams.get("since")) || 0),
        "POST flow/stop": ({ run: id }) => flows.stop(id),
        "POST flow/secret": ({ name, secret }) => flows.setSecret(name, secret),
        "POST picture": ({ name, data }) => {
            if (typeof name !== "string" || typeof data !== "string") { fail(400, "bad-request"); }
            return files.addPicture(`${compiler.folders().sources}/pictures`, name, Buffer.from(data, "base64"));
        },
        "POST native": async (wanted) => new File(await nativePicture(engine, compiler, wanted), TYPES[".png"]),
        "POST test": async () => {
            const r = await run(frog, ["test"], { cwd: files.root, wait: 120000 });
            const said = (r.out + "\n" + r.err).trim();
            return { passed: r.code === 0, output: said.slice(0, 200_000), problems: problems(said, files.root) };
        },
        "GET services": () => services.state(),
        "GET log": (_, url) => ({ lines: services.log(Number(url.searchParams.get("since")) || 0) }),
        "POST services/start": ({ name, download }) => services.start(name, { download: download === true }),
        "POST services/stop": ({ name }) => services.stop(name),
        "POST services/reset": ({ name }) => services.reset(name),
        "POST services/output": ({ name }) => services.output(name),
        "POST services/add": ({ kind }) => services.added(kind),
        "POST backend/start": ({ name }) => services.startBackend(name),
        "POST backend/stop": ({ name }) => services.stopBackend(name),
        "POST backend/secret": ({ backend, name, secret }) => services.setSecret(backend, name, secret),
        "GET assistant": () => assistant.state(),
        "POST assistant/choices": async (change) => { assistant.choices.write(change); return assistant.state(); },
        "POST assistant/key": ({ key }) => assistant.setKey(key),
        "POST assistant/prepare": (wanted) => assistant.prepare(wanted),
        "POST assistant/send": async ({ id }) => {
            heard.set(id, 0);
            try { return await assistant.send(id, (n) => heard.set(id, n)); } finally { heard.delete(id); }
        },
        "GET assistant/heard": (_, url) => ({ heard: heard.get(url.searchParams.get("id")) ?? 0 }),
        "POST assistant/stop": ({ id }) => assistant.stop(id),
    };

    const editor = await listen(port, async (request, response, url) => {
        response.setHeader("Content-Security-Policy",
            `default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob: ${preview.origin}; frame-src ${preview.origin}; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'`);
        if (url.pathname.startsWith("/api/")) {
            const given = Buffer.from(request.headers.authorization ?? "");
            const wanted = Buffer.from(`Bearer ${token}`);
            if (given.length !== wanted.length || !timingSafeEqual(given, wanted) || (request.headers.origin && request.headers.origin !== editor.origin)) { fail(403, "open-from-the-launcher"); }
            const operation = operations[`${request.method} ${url.pathname.slice(5)}`];
            if (!operation) { return undefined; }
            if (request.method === "GET") { return operation(null, url); }
            if (request.headers.origin !== editor.origin || !request.headers["content-type"]?.startsWith("application/json")) { fail(403, "bad-origin"); }
            return operation(await body(request), url);
        }
        if (request.method !== "GET") { fail(405, "read-only"); }
        const path = url.pathname === "/" ? "editor.html" : url.pathname.slice(1);
        if (path.split("/").some((p) => p === "" || p.startsWith("."))) { return undefined; }
        const locale = /^locales\/([a-z]{2})\.json$/.exec(path);
        const full = locale ? join(locales, `editor.${locale[1]}.json`) : join(out, path);
        if (!existsSync(full) || !statSync(full).isFile()) { return undefined; }
        return new File(readFileSync(full), TYPES[extname(full).toLowerCase()] ?? "application/octet-stream");
    });

    return {
        url: `${editor.origin}/#${token}`, token, editor: editor.origin, preview: preview.origin, version, files, compiler, services, assistant,
        async close() {
            flows.close();
            await services.close();
            for (const s of [editor.server, preview.server]) { s.closeAllConnections(); s.close(); }
            compiler.close();
        },
    };
}
