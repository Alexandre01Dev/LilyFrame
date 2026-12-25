// Serves a built site on this machine, to look at it:
//
//   node Site/tools/serve.mjs <folder> [port]
//
// It answers as a host should: compressed with Brotli, a shared file (its name holds a hash of its content) kept by the
// browser for ever, any other sent again only when it changed. look.mjs uses it too.
import { createHash } from "node:crypto";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";
import zlib from "node:zlib";

const TYPES = {
    ".html": "text/html; charset=utf-8", ".css": "text/css; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".json": "application/json",
    ".txt": "text/plain; charset=utf-8", ".svg": "image/svg+xml", ".xml": "application/xml", ".md": "text/markdown; charset=utf-8",
    ".wasm": "application/wasm", ".woff2": "font/woff2", ".png": "image/png", ".ico": "image/x-icon",
};
const PACKED = new Set([".woff2", ".png", ".ico"]);

const known = new Map();
/** A file as it is sent: { bytes, sent, packed, tag }, sent being the bytes compressed as well as Brotli can. */
export function packed(file) {
    const { mtimeMs, size } = fs.statSync(file);
    const key = `${file} ${mtimeMs} ${size}`;
    if (!known.has(key)) {
        // The compiler and frog for a page are megabytes: at the best quality, the first reader would wait for a minute.
        const bytes = fs.readFileSync(file);
        const pack = !PACKED.has(path.extname(file));
        known.set(key, { bytes, packed: pack, tag: `"${createHash("sha256").update(bytes).digest("hex").slice(0, 16)}"`, sent: pack ? zlib.brotliCompressSync(bytes, { params: { [zlib.constants.BROTLI_PARAM_SIZE_HINT]: size, ...(size > 400_000 ? { [zlib.constants.BROTLI_PARAM_QUALITY]: 4 } : {}) } }) : bytes });
    }
    return known.get(key);
}

/** Starts the server; the promise gives { address, file(url), close() }. port 0 takes a free one. */
export function serve(folder, port = 0) {
    const root = path.resolve(folder);
    const place = (url) => {
        const name = decodeURIComponent(new URL(url, "http://localhost").pathname);
        const file = path.join(root, name.endsWith("/") ? name + "index.html" : name);
        return file.startsWith(root + path.sep) && fs.existsSync(file) && fs.statSync(file).isFile() ? file : null;
    };
    const server = http.createServer((request, response) => {
        const file = place(request.url);
        if (!file) {
            response.writeHead(404, { "content-type": "text/plain" }).end("There is no such file.\n");
            return;
        }
        const { bytes, sent, packed: pack, tag } = packed(file);
        const headers = {
            "content-type": TYPES[path.extname(file)] ?? "application/octet-stream",
            "cache-control": /\.[0-9a-f]{8}\.\w+$/.test(file) ? "public, max-age=31536000, immutable" : "no-cache",
            etag: tag,
        };
        if (request.headers["if-none-match"] === tag) {
            response.writeHead(304, headers).end();
            return;
        }
        const brotli = pack && /\bbr\b/.test(request.headers["accept-encoding"] ?? "");
        response.writeHead(200, brotli ? { ...headers, "content-encoding": "br", vary: "accept-encoding" } : headers).end(brotli ? sent : bytes);
    });
    return new Promise((ready, fail) => {
        server.on("error", fail);
        server.listen(port, "127.0.0.1", () => ready({ address: `http://127.0.0.1:${server.address().port}`, file: place, close: () => server.close() }));
    });
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
    const [folder, port = "8080"] = process.argv.slice(2);
    if (!folder || !fs.existsSync(folder)) {
        console.error("usage: node Site/tools/serve.mjs <folder of a built site> [port]");
        process.exit(1);
    }
    const { address } = await serve(folder, Number(port));
    const first = fs.readdirSync(folder, { withFileTypes: true }).find((entry) => entry.isDirectory() && fs.existsSync(path.join(folder, entry.name, "index.html")));
    console.log(`${address}/${first ? first.name + "/index.html" : ""}`);
}
