import { createHash } from "node:crypto";
import { existsSync, lstatSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, writeFileSync } from "node:fs";
import { dirname, join, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { compile, fail } from "./project-source.mjs";

const plugins=fileURLToPath(new URL("../plugins/",import.meta.url));
function regular(base,name) {
    const file=join(base,name);
    if (!existsSync(file)) return;
    const stat=lstatSync(file);
    if (!stat.isFile() || stat.nlink!==1 || !realpathSync(file).startsWith(realpathSync(base)+sep)) fail(422,"Expected a local project file");
    return file;
}

// Show only the public fields in Lily's simple module declaration. Never load plugin code or settings.
export function moduleInfo(folder) {
    const file=regular(folder,"lily.plugin.toml");
    if (!file) return null;
    if (lstatSync(file).size>65536) fail(422,"Module manifest exceeds 64 KiB");
    const text=readFileSync(file,"utf8");
    const section=name=>text.split(new RegExp("^\\["+name+"\\]\\s*$","m"))[1]?.split(/^\[/m)[0] || "";
    const field=key=>section("module").match(new RegExp('^'+key+'\\s*=\\s*"([\\w.+-]+)"\\s*$','m'))?.[1];
    const id=field("id"),version=field("version"),runtime=field("runtime");
    if (!id || !version || !runtime) fail(422,"Invalid module declaration");
    const names=section("contributes").match(/^modes\s*=\s*\[([^\]]*)\]/m)?.[1] || "";
    return {id,version,runtime,modes:[...names.matchAll(/"([\w.-]+)"/g)].map(m=>m[1])};
}

export function inventory(root) {
    const catalog=[];
    if (existsSync(plugins)) for (const dir of readdirSync(plugins,{withFileTypes:true})) {
        if (!dir.isDirectory()) continue;
        const item=moduleInfo(join(plugins,dir.name));
        if (item) catalog.push(item);
    }
    return {module:moduleInfo(root),catalog:catalog.sort((a,b)=>a.id.localeCompare(b.id))};
}

export function webFiles({entry,webFiles}) {
    if (!webFiles) return [];
    const valid=/^(?:froglet-page\.js|src\/(?:index\.(?:html|js)|[\w-]+\.(?:css|png|ico|woff2|svg)|[\w-]+-LICENSE\.txt))$/;
    if (!Array.isArray(webFiles) || webFiles.length>128 || webFiles.some(f=>typeof f!=="string" || !valid.test(f) || /\/(?:con|prn|aux|nul|com\d|lpt\d)\./i.test(f)) ||
        new Set(webFiles.map(f=>f.toLowerCase())).size!==webFiles.length ||
        ![entry,"src/index.js","froglet-page.js"].every(n=>webFiles.includes(n))) fail(422,"Invalid static web file list");
    return webFiles;
}

function revision(sources) {
    const hash=createHash("sha256");
    for (const name of ["frog.lock","project.pad","design/project.json",...sources.files().sort()]) {
        const path=regular(sources.root,name);
        if (!path) fail(409,"Reload the project before exporting");
        hash.update(name).update("\0").update(readFileSync(path)).update("\0");
    }
    return hash.digest("hex");
}

export function writeSite(root,files) {
    const names=[...files.keys()].filter(name=>name!=="index.html");
    webFiles({entry:"src/index.html",webFiles:names});
    const dist=join(root,"dist");
    if (!existsSync(dist)) mkdirSync(dist);
    if (lstatSync(dist).isSymbolicLink() || realpathSync(dist)!==dist) fail(422,"Use a local dist directory");
    const folder=mkdtempSync(join(dist,"web-"));
    const hash=createHash("sha256");
    let bytes=0;
    for (const [name,data] of files) {
        const path=join(folder,name);
        mkdirSync(dirname(path),{recursive:true});
        writeFileSync(path,data,{flag:"wx"});
        hash.update(name).update("\0").update(String(data.length)).update("\0").update(data);
        bytes+=data.length;
    }
    return {folder,bytes,count:files.size,sha256:hash.digest("hex")};
}

export function delivery(sources,frog,site,decorate) {
    let busy=false;
    const previews=new Map();
    function details() {
        return {...inventory(sources.root),available:webFiles(sources.project).length>0};
    }
    async function publish() {
        if (busy) fail(409,"Export already in progress");
        const names=webFiles(sources.project);
        if (!names.length) fail(422,"No static web files declared");
        busy=true;
        try {
            const before=revision(sources);
            const out=await compile(sources.root,frog);
            if (before!==revision(sources)) fail(409,"The project changed. Export again.");
            const files=new Map();
            for (const name of names) {
                const path=regular(out,name) || (!/\.(js|html)$/.test(name) && regular(site,name));
                if (!path || !lstatSync(path).size) fail(422,"Missing web asset "+name);
                const data=readFileSync(path);
                files.set(name,name===sources.project.entry ? Buffer.from(decorate(data.toString())) : data);
            }
            files.set("index.html",Buffer.from('<!doctype html><meta charset="utf-8"><meta http-equiv="refresh" content="0;url=./src/index.html"><a href="./src/index.html">Open app</a>'));
            const info=writeSite(sources.root,files);
            previews.set(info.sha256,files);
            if (previews.size>4) previews.delete(previews.keys().next().value);
            return info;
        } finally {busy=false;}
    }
    function preview(path) {
        const parts=path.slice("/__release/".length).split("/");
        return previews.get(parts.shift())?.get(parts.join("/")) ?? null;
    }
    return {details,publish,preview};
}
