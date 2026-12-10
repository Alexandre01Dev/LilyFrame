// Le serveur des essais Edge : H:\lf-build en statique sur 127.0.0.2:8766 (une origine que lily-run admet).
// Pas `python -m http.server` : sa file d'attente garde 5 connexions, et au chargement à froid le Studio en ouvre
// une quinzaine d'un coup ; sous Windows les suivantes sont refusées (ERR_CONNECTION_REFUSED) et la page reste vide.
import http from "node:http";
import fs from "node:fs";
import path from "node:path";
const RACINE = process.env.RACINE || "H:/lf-build";
const TYPES = { ".html": "text/html; charset=utf-8", ".js": "text/javascript", ".mjs": "text/javascript", ".css": "text/css",
    ".json": "application/json", ".woff2": "font/woff2", ".svg": "image/svg+xml", ".png": "image/png", ".wasm": "application/wasm" };
http.createServer((req, res) => {
    const chemin = decodeURIComponent(new URL(req.url, "http://x").pathname);
    const f = path.join(RACINE, ...chemin.split("/").filter((x) => x && x !== ".."));
    if (!f.startsWith(path.normalize(RACINE))) { res.writeHead(403).end(); return; }
    fs.stat(f, (e, st) => {
        if (e || !st.isFile()) { res.writeHead(404).end(); return; }
        res.writeHead(200, { "content-type": TYPES[path.extname(f)] || "application/octet-stream", "cache-control": "no-store" });
        fs.createReadStream(f).pipe(res);
    });
}).listen({ port: 8766, host: "127.0.0.2", backlog: 511 }, () => console.log("serve-studio prêt"));
