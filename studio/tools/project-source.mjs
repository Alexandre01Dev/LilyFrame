import { createHash } from "node:crypto";
import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { cpSync, lstatSync, readFileSync, readdirSync, realpathSync, writeFileSync, mkdtempSync } from "node:fs";
import { join, resolve } from "node:path";
import { tmpdir } from "node:os";

const run = promisify(execFile);
export function fail(status, message) { throw Object.assign(new Error(message), {status}); }

const viewName = name => typeof name === "string" && /^[a-z][a-z0-9-]{0,31}$/.test(name);
const dimension = n => Number.isInteger(n) && n >= 240 && n <= 4096;
const layerName = layer => layer === "" || viewName(layer);
const viewKeys = ["id","label","formFactor","width","height","layer"];
function viewsOf(views) {
    if (views === undefined) return [
        {id:"desktop",label:"PC",formFactor:"desktop",width:1280,height:800,layer:""},
        {id:"phone",label:"Mobile",formFactor:"mobile",width:390,height:844,layer:""}
    ];
    if (!Array.isArray(views) || views.length < 1 || views.length > 12) fail(422,"Use 1 to 12 design views.");
    const seen = new Set();
    for (const view of views) {
        if (!view || !viewName(view.id) || seen.has(view.id) ||
            Object.keys(view).some(key=>!viewKeys.includes(key))) fail(422,"Invalid or duplicate view ID or property.");
        seen.add(view.id);
        if (typeof view.label !== "string" || !view.label.trim() || view.label.length > 40 ||
            /[\x00-\x1f\x7f]/.test(view.label)) fail(422,"Use 1 to 40 printable characters for the view label.");
        if (!["desktop","mobile","tablet"].includes(view.formFactor) || !layerName(view.layer))
            fail(422,"Invalid form factor or layer for view "+view.id);
        if (!dimension(view.width) || !dimension(view.height))
            fail(422,"Use whole dimensions from 240 to 4096 pixels for view "+view.id);
    }
    return views;
}

// Keep unrelated fields byte-for-byte, including hand-formatted component catalogues.
// The manifest is already parsed and validated. Only replace its top-level views array.
function writeViews(text, views) {
    const nl = text.includes("\r\n") ? "\r\n" : "\n";
    const indent = text.match(/\n([ \t]*)"/)?.[1] ?? "";
    const rendered = JSON.stringify(views,null,indent).replaceAll("\n",nl+indent);
    let depth=0, start=-1, end=-1;
    for (const token of text.matchAll(/("(?:[^"\\]|\\.)*")(\s*:\s*)?|[{}\[\]]/g)) {
        if (token[1]) {
            if (depth===1 && token[2] && JSON.parse(token[1])==="views") {
                if (start!==-1) fail(422,"Declare project views only once.");
                start=token.index+token[0].length;
            }
        } else if (token[0]==="[" || token[0]==="{") depth++;
        else if (--depth===1 && start!==-1 && end===-1) end=token.index+1;
    }
    if (start!==-1) return text.slice(0,start)+rendered+text.slice(end);
    const insert = text.slice(0,text.lastIndexOf("}")).trimEnd().length;
    return text.slice(0,insert)+","+(indent ? nl+indent : "")+'"views":'+(indent ? " " : "")+rendered+text.slice(insert);
}

// A layer can be reused by several views or left dormant. Only the manifest may
// establish an override. A view change never renames or deletes a Flet binding.
function checkLayers(fields) {
    const byId = new Map(), overrides = new Set();
    for (const field of fields) {
        if (typeof field?.id !== "string" || !/^[a-zA-Z]\w*$/.test(field.id) || byId.has(field.id))
            fail(422,"Invalid or duplicate binding name");
        if (field.layer !== undefined && !layerName(field.layer)) fail(422,"Invalid layer for "+field.id);
        if (field.layer && !["blocks","order","text","boolean","select","color","number"].includes(field.type))
            fail(422,"Invalid field type for "+field.id);
        byId.set(field.id,field);
    }
    for (const field of fields) {
        if (field.overrides === undefined) continue;
        if (typeof field.overrides !== "string") fail(422,"Invalid override by "+field.id);
        const base = byId.get(field.overrides);
        const key = field.layer+"/"+field.overrides;
        if (!field.layer || !base || base.layer || overrides.has(key) || base.type !== field.type ||
            typeof base.selector !== "string" || !base.selector.trim() || base.selector !== field.selector ||
            base.property !== field.property) fail(422,"Invalid or repeated override by "+field.id);
        overrides.add(key);
    }
    return byId;
}

function checked(value, field) {
    if (field.type === "order") {
        const items = field.items;
        const id = /^#[a-zA-Z][\w-]*$/;
        if (!Array.isArray(items) || items.length < 2 || !id.test(field.selector) ||
            items.some(item => !item || typeof item.id !== "string" || !/^[a-zA-Z][\w-]*$/.test(item.id) ||
                !id.test(item.selector) || !item.label || item.selector === field.selector) ||
            new Set(items.map(item => item.selector)).size !== items.length) {
            fail(422, "Invalid panel declarations for " + field.id);
        }
        const keys = typeof value === "string" ? value.split(",") : [];
        if (keys.length !== items.length || new Set(keys).size !== items.length ||
            !keys.every(key => items.some(item => item.id === key))) {
            fail(422, "List each panel once in " + field.id + " with commas between keys.");
        }
        return value;
    }
    const valid = field.type === "boolean" ? typeof value === "boolean" :
        field.type === "number" ? Number.isSafeInteger(value) && value >= field.min && value <= field.max :
        field.type === "select" ? typeof value === "string" && Array.isArray(field.options) && field.options.includes(value) :
        field.type === "color" ? typeof value === "string" && /^#[\da-f]{6}$/i.test(value) :
        typeof value === "string" && value.trim().length && value.length <= 100 && !/[\x00-\x1f$]/.test(value);
    if (!valid) fail(422, "Invalid value for " + field.id);
    return value;
}

// Read a typed list of plain records without evaluating expressions from a project.
function blockBinding(text, field, edits) {
    const names = ["id","kind","slot","text","target"];
    const problem = reason => fail(422,field.id + " · " + reason);
    const declarations = [...text.matchAll(new RegExp("^[ \\t]*export\\s+fun\\s+"+field.id+
        "\\s*\\(\\s*\\)\\s*:\\s*List<Block>\\s*\\{\\s*List<Block>\\s+items\\s*=\\s*(?=\\[)","gm"))];
    if (declarations.length !== 1) problem("Expected a single List<Block> items declaration.");
    const header = declarations[0], start = header.index + header[0].length;
    const lineAt = offset => text.slice(0,offset).split("\n").length;
    let pos = start;
    function consume(pattern) {
        pattern.lastIndex = pos;
        const token = pattern.exec(text);
        if (!token) problem("Expected literal Block records at line "+lineAt(pos)+".");
        pos = pattern.lastIndex;
        return token;
    }
    const rows = [], lines = [];
    consume(/\[\s*/y);
    while (text[pos] !== "]") {
        const first = lineAt(pos);
        consume(/Block\s*\(\s*/y);
        const row = {};
        for (let i=0;i<names.length;i++) {
            if (i) consume(/,\s*/y);
            const [,key,raw] = consume(/(\w+)\s*:\s*("(?:[^"\\\r\n]|\\.)*")\s*/y);
            if (!names.includes(key) || Object.hasOwn(row,key)) problem("Unknown or repeated property "+key);
            try { row[key] = JSON.parse(raw); } catch { problem("Invalid string literal in "+key); }
        }
        consume(/\)/y);
        rows.push(Object.fromEntries(names.map(name=>[name,row[name]])));
        lines.push({id:row.id,line:first,end:lineAt(pos)});
        consume(/\s*/y);
        if (text[pos] !== "]") consume(/,\s*/y);
    }
    const end = pos+1;
    consume(/\]\s*;\s*return\s+items\s*;\s*\}/y);
    const key = /^[a-zA-Z][\w-]{0,63}$/;
    for (const options of [field.slots,field.kinds,field.targets]) {
        if (!Array.isArray(options) || !options.every(o=>o && typeof o.id==="string" && key.test(o.id) && o.label) ||
            new Set(options.map(o=>o.id)).size!==options.length) problem("Invalid component options.");
    }
    if (!field.slots.length || !field.kinds.length || (field.kinds.some(k=>k.targeted) && !field.targets.length))
        problem("Missing component options.");
    const value = JSON.stringify(rows);
    const changed = edits && Object.hasOwn(edits,field.id) && edits[field.id] !== value;
    let next = rows;
    if (changed) {
        try { next = JSON.parse(edits[field.id]); } catch { problem("Invalid component list."); }
    }
    if (!Array.isArray(next) || next.length>48) problem("Use at most 48 components.");
    const ids = new Set();
    const pages = new Set();
    const parents = new Map();
    const reserved = new Set(field.slots.map(s=>s.id));
    if (field.pages) reserved.add("pages");
    for (const kind of field.kinds) {
        if (kind.container !== undefined && (typeof kind.container!=="boolean" || (kind.container && kind.targeted)))
            problem("A container cannot be a destination control.");
    }
    for (const row of next) {
        if (field.kinds.some(k=>k.container && k.id===row?.kind)) parents.set(row.id,row.slot);
    }
    if (field.pages) {
        if (field.kinds.some(k=>k.id==="page") || [...field.slots,...field.targets].some(s=>s.id.startsWith("page")))
            problem("Page-enabled lists reserve page IDs.");
        // Resolve forward references too. A page may occur after its links and children.
        for (const row of next) {
            if (row?.kind !== "page") continue;
            if (!/^page[A-Za-z0-9_-]+$/.test(row.id) || row.id==="pages" || row.slot!=="pages" || row.target!=="")
                problem("Use a page ID starting with page, the pages section and an empty destination.");
            pages.add(row.id);
        }
    }
    for (const row of next) {
        if (!row || Object.keys(row).length !== names.length || names.some(name=>typeof row[name]!=="string") ||
            !key.test(row.id) || ids.has(row.id)) problem("Each component must have a unique ID and five string properties.");
        ids.add(row.id);
        if (reserved.has(row.id)) problem("A component ID cannot also be a section name.");
        if (!row.text.trim() || row.text.length>240 || /[\x00-\x1f$]/.test(row.text)) problem("Use 1 to 240 plain characters without interpolation.");
        if (pages.has(row.id) && row.kind==="page") continue;
        const kind = field.kinds.find(k=>k.id===row.kind);
        const path = new Set([row.id]);
        let slot = row.slot;
        while (parents.has(slot)) {
            if (path.has(slot)) problem("A component cannot contain itself. Check "+row.id+".");
            path.add(slot);
            slot = parents.get(slot);
        }
        if (!kind || !(field.slots.some(s=>s.id===slot) || pages.has(slot))) problem("Unknown component or section.");
        const linkedPage = row.kind==="shortcut" && pages.has(row.target);
        if (kind.targeted ? !linkedPage && !field.targets.some(t=>t.id===row.target) : row.target!=="") problem("Invalid destination.");
    }
    if (changed) {
        const nl = text.includes("\r\n") ? "\r\n" : "\n";
        const records = next.map(row=>"        Block("+names.map(name=>name+": "+JSON.stringify(row[name])).join(", ")+")");
        const list = records.length ? "["+nl+records.join(","+nl)+nl+"    ]" : "[]";
        return blockBinding(text.slice(0,start)+list+text.slice(end),field);
    }
    return {text, field:{...field, value, line:lineAt(header.index), lines}};
}

// Edit only literal return expressions. Never reprint the surrounding Flet file.
export function bindings(text, fields, edits) {
    const byId = checkLayers(fields);
    if (edits && Object.keys(edits).some(id => !byId.has(id))) fail(422,"Unknown binding");
    const parsed = fields.map(field => {
        if (field.type === "blocks") {
            const result = blockBinding(text,field,edits);
            if (field.overrides) blockBinding(result.text,{...byId.get(field.overrides),id:field.id});
            text = result.text;
            return result.field;
        }
        const type = ({boolean:"Bool", number:"Int"})[field.type] || "String";
        const re = new RegExp('^([ \\t]*export\\s+fun\\s+' + field.id + '\\s*\\(\\s*\\)\\s*:\\s*' + type +
            '\\s*\\{\\s*return\\s+)("(?:[^"\\\\\\r\\n]|\\\\.)*"|true|false|-?\\d+)(?=\\s*;\\s*\\})','gm');
        const matches = [...text.matchAll(re)];
        if (matches.length !== 1) fail(422, "Expected a single literal in " + field.id + "(). Open Code to fix it.");
        const raw = matches[0][2];
        let value;
        try { value = JSON.parse(raw); } catch { fail(422,"Unsupported literal for " + field.id); }
        if (edits && Object.hasOwn(edits,field.id) && edits[field.id] !== value) {
            value = checked(edits[field.id],field);
            text = text.replace(re, (_,prefix) => prefix + JSON.stringify(value));
        }
        const line = text.slice(0,matches[0].index).split("\n").length;
        if (field.overrides) checked(value,byId.get(field.overrides));
        return {...field,value:checked(value,field),line};
    });
    // A longer list may have shifted fields that appeared earlier in the descriptor.
    if (edits && fields.some(field=>field.type==="blocks")) return bindings(text,fields);
    return {text,fields:parsed};
}

export function applyArtwork(body, field) {
    if (!field?.artwork) return body;
    if (field.type !== "select" || !Array.isArray(field.options) || !field.options.includes(field.value)) {
        fail(422,"Select a loading artwork option");
    }
    const pairs = field.options.map(key => field.artwork[key]);
    const file = name => typeof name === "string" && /^[\w-]+(?:\.[\w-]+)*\.svg$/.test(name);
    if (!pairs.every(pair => file(pair?.motion) && file(pair?.still))) {
        fail(422,"Expected local motion and still SVG filenames");
    }
    const selected = field.artwork[field.value];
    return body.replace(/<!--lily-loading-->[\s\S]*?<!--\/lily-loading-->/, block =>
        block.replace(/\b(src|srcset)="([^"]+)"/g, (original,attr,name) => {
            const pose = attr === "src" ? "motion" : "still";
            return pairs.some(pair => pair[pose] === name) ? attr+'="'+selected[pose]+'"' : original;
        }));
}

export function openSources(folder) {
    const root = realpathSync(folder);
    const manifest = "design/project.json";
    let project, viewsRevision;
    function descriptor(snapshot) {
        let data;
        try { data = JSON.parse(snapshot.text); } catch { fail(422,"Invalid design/project.json"); }
        if (data?.version !== 1 || !/^src\/[\w/-]+\.html$/.test(data.entry) || !Array.isArray(data.fields))
            fail(422,"Unsupported design project");
        if (project && (data.entry !== project.entry || data.file !== project.file))
            fail(409,"Project entry or design source changed. Reopen this project.");
        checkLayers(data.fields);
        if (data.views !== undefined) viewsOf(data.views);
        return data;
    }
    function reload() {
        const snapshot = read(manifest);
        project = descriptor(snapshot);
        project.views ??= viewsOf();
        viewsRevision = snapshot.revision;
    }
    reload();
    function files() {
        const list = ["app.flet"];
        function visit(relative) {
            for (const dirent of readdirSync(join(root,relative), {withFileTypes:true})) {
                if (dirent.isSymbolicLink() || !/^[\w.-]+$/.test(dirent.name)) continue;
                const file = relative + "/" + dirent.name;
                if (dirent.isDirectory() && dirent.name !== "gen") visit(file);
                if (dirent.isFile() && /\.(fletx?|moss)$/.test(file)) list.push(file);
            }
        }
        visit("src");
        return list;
    }
    function read(file) {
        const path = join(root,file);
        const stat = lstatSync(path,{throwIfNoEntry:false});
        if (!stat?.isFile() || stat.nlink !== 1 || realpathSync(path)!==path || stat.size > 1048576) {
            fail(403,"Unsupported project file");
        }
        const text = readFileSync(path,"utf8");
        return {file,text,revision:createHash("sha256").update(text).digest("hex")};
    }
    function source(file) {
        if (!files().includes(file)) fail(404,"Unknown source file");
        return read(file);
    }
    function design() {
        reload();
        const {text,revision} = source(project.file);
        return {...project,revision,viewsRevision,fields:bindings(text,project.fields).fields};
    }
    let writing = false;
    async function save(change, visual, build) {
        if (writing) fail(423,"A build is in progress. Try again when it finishes.");
        if (!change || typeof change !== "object" || Array.isArray(change)) fail(422,"Invalid project change");
        const config = read(manifest);
        const editViews = Object.hasOwn(change,"views");
        if (editViews && !visual) fail(422,"Edit views in Design.");
        if (editViews && typeof change.viewsRevision !== "string") fail(422,"Missing views revision");
        const expected = visual && Object.hasOwn(change,"viewsRevision") ? change.viewsRevision : viewsRevision;
        if (config.revision !== expected) fail(409,"Design changed on disk. Reload before saving.");
        const current = descriptor(config);
        const file = visual ? current.file : change.file;
        const before = source(file);
        if (before.revision !== change.revision) fail(409,"File changed on disk. Reload before saving.");
        if (visual && (!change.values || typeof change.values !== "object" || Array.isArray(change.values)))
            fail(422,"Missing field values");
        const text = visual ? bindings(before.text,current.fields,change.values).text : change.text;
        if (typeof text !== "string" || Buffer.byteLength(text)>1048576) fail(422,"Invalid source");
        if (file === current.file && !visual) bindings(text,current.fields);
        let next = config.text;
        if (editViews) {
            const views = viewsOf(change.views);
            if (JSON.stringify(views) !== JSON.stringify(current.views)) {
                next = writeViews(config.text,views);
                if (Buffer.byteLength(next)>1048576) fail(422,"Design manifest too large");
            }
        }
        writing = true;
        try {
            const publish = await build(file,text);
            if (source(file).revision !== before.revision) fail(409,"File changed on disk. Reload before saving.");
            if (read(manifest).revision !== config.revision) fail(409,"Design changed on disk. Reload before saving.");
            // Both revisions have to survive the same build. Keep the two writes
            // synchronous and restore the old files if the second write fails.
            const writes = [[before,text],[config,next]].filter(([old,value])=>old.text!==value);
            const started = [];
            try {
                for (const [old,value] of writes) {
                    started.push(old);
                    writeFileSync(join(root,old.file),value,"utf8");
                }
                publish();
            } catch (error) {
                const failures = [];
                for (const old of started.reverse()) {
                    try {
                        if (read(old.file).revision !== old.revision) writeFileSync(join(root,old.file),old.text,"utf8");
                    } catch (rollback) { failures.push(rollback); }
                }
                if (failures.length) throw new AggregateError([error,...failures],"Could not restore the project.");
                throw error;
            }
            return visual ? design() : source(file);
        } finally { writing = false; }
    }
    return {root,get project(){return project;},files,source,design,save};
}

// Build candidates outside the checkout. The editor cannot supply a command or dependency.
export async function compile(root, frog, file, text) {
    const cwd = mkdtempSync(join(tmpdir(),"lily-edit-"));
    const copy = name => cpSync(join(root,name),join(cwd,name),{
        recursive:true,filter: p => !lstatSync(p).isSymbolicLink() && !/[\\/]src[\\/]gen$/.test(p)
    });
    for (const name of ["app.flet","locales","src"]) copy(name);
    let pad = readFileSync(join(root,"project.pad"),"utf8");
    const lock = JSON.parse(readFileSync(join(root,"frog.lock"),"utf8"));
    for (const [id,pkg] of Object.entries(lock.packages)) {
        if (!pkg.path) continue;
        const local = resolve(root,pkg.path).replaceAll("\\","/");
        pad = pad.replaceAll(JSON.stringify(pkg.path),()=>JSON.stringify(local));
        if (lock.requires[id]) lock.requires[id] = "path:"+local;
        pkg.path = local;
    }
    writeFileSync(join(cwd,"project.pad"),pad);
    writeFileSync(join(cwd,"frog.lock"),JSON.stringify(lock,null,2));
    if (file) writeFileSync(join(cwd,file),text);
    const out = cwd+"-web";
    for (const args of [["install"],["x","lily","gen"],["build","--target","web","-o",out]]) {
        try { await run(frog,args,{cwd,windowsHide:true,timeout:60000}); }
        catch (e) { fail(422,(e.stderr || e.stdout || e.message).replaceAll(cwd,".").slice(0,2000)); }
    }
    return out;
}
