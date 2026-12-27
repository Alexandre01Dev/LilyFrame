// Serves a published site and runs its flows. Written by LilyFrame Studio; `node serve.mjs` starts it.
//
// Its settings are variables of the environment:
//   PORT (8080), HOST (127.0.0.1; 0.0.0.0 to be reached from elsewhere), SITE (the site's folder, beside this one)
//   DATABASE_URL, SMTP_URL, MAIL_FROM    what the steps "query" and "mail" use
//   PROGRAM_<NAME>                       the address of a program the flows ask, e.g. PROGRAM_API=http://127.0.0.1:9000
//   and each secret of flows.json, under its own name.

import { readFileSync, statSync } from "node:fs";
import http from "node:http";
import { basename, dirname, extname, join, sep } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { Steps, runFlow, until, atDeadline } from "./flow-host.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const site = process.env.SITE ?? join(dirname(here), basename(here).replace(/-server$/, ""));
const flows = JSON.parse(readFileSync(join(here, "flows.json"), "utf8"));
const TYPES = { ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".mjs": "text/javascript; charset=utf-8", ".css": "text/css; charset=utf-8", ".json": "application/json", ".svg": "image/svg+xml", ".png": "image/png", ".jpg": "image/jpeg", ".jpeg": "image/jpeg", ".webp": "image/webp", ".avif": "image/avif", ".gif": "image/gif", ".woff2": "font/woff2", ".ico": "image/x-icon", ".txt": "text/plain; charset=utf-8" };
const LARGEST = 1024 * 1024, MOST = 32;

const say = (text) => console.log(`${new Date().toISOString()} ${text}`);
const secrets = new Set(Object.values(flows).flatMap((f) => f.secrets ?? []));
for (const name of secrets) { if (!process.env[name]) { say(`the secret ${name} is not set`); } }

const steps = new Steps({
    programs: () => Object.fromEntries(Object.entries(process.env).filter(([k]) => k.startsWith("PROGRAM_")).map(([k, v]) => [k.slice(8).toLowerCase().replaceAll("_", "-"), v])),
    secret: async (name) => (secrets.has(name) ? process.env[name] ?? null : null),
    store: join(here, "data.json"), say,
});

let running = 0;
async function run(name, input) {
    running++;
    try {
        const end = await runFlow({ module: pathToFileURL(join(here, "flows", name, `${name}.js`)).href, name, input, steps });
        say(`${name}: ${end.trouble || "done"} (${end.time} ms)`);
        return end;
    } finally { running--; }
}

for (const [name, { when }] of Object.entries(flows)) {
    const again = () => { const ms = until(when); if (ms !== null) { atDeadline(ms, async () => { try { await run(name, null); } catch { say(name + " failed"); } finally { again(); } }); } };
    again();
}

const server = http.createServer(async (request, response) => {
    const end = (status, type, body) => {
        response.writeHead(status, { "Content-Type": type, "X-Content-Type-Options": "nosniff", "Referrer-Policy": "same-origin" });
        response.end(request.method === "HEAD" ? undefined : body);
    };
    const text = TYPES[".txt"];
    try {
        const path = decodeURIComponent(new URL(request.url, "http://site").pathname);
        const name = /^\/flows\/([a-z][A-Za-z0-9]{0,40})$/.exec(path)?.[1];
        if (name) {
            if (request.method !== "POST") { return end(405, text, "POST only"); }
            if (!Object.hasOwn(flows, name) || flows[name].when !== "page") { return end(404, text, "no such flow"); }
            // Only the site's own pages: a browser says where a request comes from.
            const from = request.headers.origin;
            if (from && new URL(from).host !== request.headers.host) { return end(403, text, "another site"); }
            if (running >= MOST) { return end(503, text, "busy"); }
            const parts = [];
            let size = 0;
            for await (const part of request) { size += part.length; if (size > LARGEST) { return end(413, text, "too large"); } parts.push(part); }
            const { answer, trouble } = await run(name, Buffer.concat(parts).toString("utf8"));
            return trouble ? end(500, text, "the flow stopped") : end(200, text, answer);
        }
        if (request.method !== "GET" && request.method !== "HEAD") { return end(405, text, "GET only"); }
        if (path.split("/").some((p) => p.startsWith(".")) || /[\\\0]/.test(path)) { return end(404, text, "not found"); }
        const tries = path.endsWith("/") ? [path + "index.html", path + "home.html"] : [path, path + ".html"];
        for (const t of tries) {
            const full = join(site, ...t.split("/"));
            if (!full.startsWith(site + sep)) { continue; }
            try { if (statSync(full).isFile()) { return end(200, TYPES[extname(full).toLowerCase()] ?? "application/octet-stream", readFileSync(full)); } } catch {}
        }
        return end(404, text, "not found");
    } catch (e) {
        if (!response.headersSent) { end(e instanceof URIError ? 400 : 500, text, "failed"); }
        if (!(e instanceof URIError)) { say(`${request.url}: ${e.message}`); }
    }
});
const port = Number(process.env.PORT ?? 8080), host = process.env.HOST ?? "127.0.0.1";
server.listen(port, host, () => say(`http://${host}:${server.address().port}/`));
