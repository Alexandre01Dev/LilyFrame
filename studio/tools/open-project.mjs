import { delivery } from "./project-delivery.mjs";
import { createServer } from "node:http";
import { randomBytes } from "node:crypto";
import { existsSync, readFileSync, realpathSync, statSync } from "node:fs";
import { extname, join, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { openSources, compile, fail, applyArtwork } from "./project-source.mjs";
import { projectSpec } from "./project-spec.mjs";
import { backendSources } from "./project-backend.mjs";

const assets = fileURLToPath(new URL("../src/", import.meta.url));
const mime = {".js":"text/javascript",".css":"text/css",".woff2":"font/woff2",".svg":"image/svg+xml",
    ".ico":"image/x-icon",".png":"image/png",".html":"text/html",".json":"application/json"};
function asset(root, name) {
    if (!Object.hasOwn(mime,extname(name)) || name.split("/").some(part=>part.startsWith("."))) return null;
    const base = realpathSync(root);
    const path = resolve(base, "."+name);
    if (!existsSync(path) || !realpathSync(path).startsWith(base+sep) || !statSync(path).isFile()) return null;
    return readFileSync(path);
}
const listen = handler => new Promise((ok,no) => {
    const server = createServer(async (req,res) => {
        res.setHeader("X-Content-Type-Options","nosniff");
        res.setHeader("Cache-Control","no-store");
        res.setHeader("Referrer-Policy","no-referrer");
        res.setHeader("Content-Type","application/json; charset=utf-8");
        try {
            if (req.headers.host !== "127.0.0.1:"+server.address().port) fail(403,"Unexpected host");
            const url = new URL(req.url,"http://"+req.headers.host);
            const result = await handler(req,res,url);
            if (result === null) fail(404,"Not found");
            if (typeof result === "string" || Buffer.isBuffer(result)) {
                res.setHeader("Content-Type",mime[extname(url.pathname)] || "application/octet-stream");
                res.end(result);
            } else res.end(JSON.stringify(result));
        } catch (e) {
            res.statusCode = e.status || 500;
            res.end(JSON.stringify({error:e.status ? e.message : "Project operation failed"}));
        }
    });
    server.on("error",no);
    server.listen(0,"127.0.0.1",()=>ok({server,origin:"http://127.0.0.1:"+server.address().port}));
});

export async function launch({folder,studio,site,ribbit,frog,kassina,backend}) {
    const sources = openSources(folder);
    let serverFiles;
    if (backend) {
        try {
            serverFiles = backendSources(folder,backend);
        } catch {
            console.warn("Backend sources unavailable. Check design/backend.json and the project checkout. Opening the editor without the Server tab.");
        }
    }
    const specification = kassina && projectSpec(kassina);
    const token = randomBytes(32).toString("base64url");
    const entry = "/"+sources.project.entry;
    let active = site;
    let generation = 0;
    const page = asset(studio,"/src/studio.html")?.toString();
    if (!page || !asset(ribbit,"/index.html") || !asset(site,entry)) fail(422,"Build Studio, the project and Ribbit first.");
    function decorate(document) {
        const original = asset(site,entry).toString();
        const loader = original.match(/<!--lily-loading-->[\s\S]*?<!--\/lily-loading-->/)?.[0] || "";
        let body = document;
        if (loader && !document.includes("<!--lily-loading-->")) body = body.replace("<body>",()=>"<body>"+loader);
        const client = original.match(/<!--lily-client-->[\s\S]*?<!--\/lily-client-->/)?.[0];
        if (client && !document.includes("<!--lily-client-->")) body = body.replace("</body>",()=>client+"</body>");
        const scene = sources.design().fields.find(f=>f.property==="loading");
        return applyArtwork(body,scene);
    }
    const exports = delivery(sources,frog,site,decorate);
    const preview = await listen((req,res,url) => {
        res.setHeader("Content-Security-Policy","frame-ancestors "+editor.origin);
        if (req.method !== "GET") fail(405,"Read only");
        if (url.pathname.startsWith("/__release/")) return exports.preview(url.pathname);
        if (url.pathname === "/__canvas.js") return asset(assets,"/project-canvas.js");
        if (!url.pathname.startsWith("/src/") && url.pathname!=="/froglet-page.js") return null;
        const content = asset(active,url.pathname) ?? asset(site,url.pathname);
        if (url.pathname !== entry || !content) return content;
        let body = decorate(content.toString());
        if (url.searchParams.has("canvas")) {
            const options = JSON.stringify({origin:editor.origin,fields:sources.project.fields}).replaceAll("<","\\u003c");
            body = body.replace("</head>",()=>'<script type="application/json" id="project-schema">'+options+
                '</script><script defer src="/__canvas.js"></script></head>');
        }
        return body;
    });
    const previewURL = () => preview.origin+entry+"?canvas="+generation;
    const build = async (file,text) => {
        const compiled = await compile(sources.root,frog,file,text);
        if (!asset(compiled,entry)) fail(422,"Entry page missing from build");
        return () => {active = compiled; generation++;};
    };
    const design = () => ({...sources.design(),preview:previewURL()});
    const editor = await listen(async (req,res,url) => {
        res.setHeader("Content-Security-Policy","frame-ancestors 'self'");
        const path = url.pathname;
        if (path.startsWith("/__project/")) {
            if (req.headers.authorization !== "Bearer "+token || (req.headers.origin && req.headers.origin!==editor.origin)) {
                fail(403,"Open the project from the launcher");
            }
            if (req.method === "GET") {
                if (path==="/__project/backend" && serverFiles) return serverFiles(url.searchParams.get("id"));
                if (path==="/__project/delivery") return exports.details();
                if (path==="/__project/spec" && specification) return specification.start();
                if (path==="/__project/files") return {name:sources.project.name,files:sources.files(),preview:preview.origin+entry};
                if (path==="/__project/design") return design();
                if (path==="/__project/source") return sources.source(url.searchParams.get("file"));
            }
            if (req.method==="POST" && ["/__project/source","/__project/design","/__project/delivery"].includes(path)) {
                if (req.headers.origin!==editor.origin || !req.headers["content-type"]?.startsWith("application/json")) fail(403,"Invalid request");
                let raw = "";
                req.setEncoding("utf8");
                for await (const chunk of req) {
                    raw += chunk;
                    if (raw.length>2_200_000) fail(413,"Request too large");
                }
                let change;
                try { change = JSON.parse(raw); } catch { fail(400,"Invalid JSON"); }
                if (path==="/__project/delivery") {
                    const result=await exports.publish();
                    return {...result,url:preview.origin+"/__release/"+result.sha256+"/index.html"};
                }
                const visual = path.endsWith("/design");
                const data = await sources.save(change,visual,build);
                return visual ? design() : data;
            }
            return null;
        }
        if (path==="/src/studio.html") return page.replace("<html>",'<html data-lily-project="true"'+
            (specification ? " data-project-spec" : "")+(serverFiles ? " data-project-backend" : "")+">")
            .replace("</head>",serverFiles ? '<link rel="stylesheet" href="project-backend.css"><script defer src="project-backend.js"></script></head>' : "</head>")
            .replace("</head>",'<link rel="stylesheet" href="project-design.css"><link rel="stylesheet" href="ribbit.css"></head>')
            .replace("<body>",'<body><script src="project-client.js"></script><script src="project-design.js"></script><script src="ribbit.js"></script>');
        if (path.startsWith("/__ribbit/")) return asset(ribbit,path.slice("/__ribbit".length));
        if (/^\/src\/(project-backend|project-design|project-client|ribbit)\.(js|css)$/.test(path)) return asset(assets,path.slice(4));
        if (!path.startsWith("/src/") && path!=="/froglet-page.js") return null;
        return asset(studio,path);
    });
    return {url:editor.origin+"/src/studio.html#project="+token,preview:preview.origin+entry,
        close(){specification?.stop(); editor.server.close(); preview.server.close();}};
}
if (resolve(process.argv[1])===fileURLToPath(import.meta.url)) {
    const [folder,studio,site,ribbit,frog,backend] = process.argv.slice(2);
    if (!frog) fail(400,"Usage: node open-project.mjs PROJECT STUDIO_SITE PROJECT_SITE RIBBIT_SITE FROG");
    const {LILY_PROJECT_SPEC_ROOT:root,LILY_PROJECT_KASSINA:core,LILY_PROJECT_KASSINA_SITE:kSite}=process.env;
    const kassina = root && core && kSite ? {root,core,site:kSite} : null;
    const session = await launch({folder,studio,site,ribbit,frog,kassina,backend});
    process.once("SIGINT",session.close);
    process.once("SIGTERM",session.close);
    console.log(session.url);
}
