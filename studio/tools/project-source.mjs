import { createHash } from "node:crypto";
import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { cpSync, lstatSync, readFileSync, readdirSync, realpathSync, writeFileSync, mkdtempSync } from "node:fs";
import { join, resolve, sep } from "node:path";
import { tmpdir } from "node:os";

const run = promisify(execFile);
export function fail(status, message) { throw Object.assign(new Error(message), {status}); }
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
        field.type === "select" ? field.options.includes(value) :
        field.type === "color" ? /^#[\da-f]{6}$/i.test(value) :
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
    if (edits && Object.keys(edits).some(id => !fields.some(f => f.id === id))) fail(422,"Unknown binding");
    const parsed = fields.map(field => {
        if (!/^[a-zA-Z]\w*$/.test(field.id)) fail(422,"Invalid binding name");
        if (field.type === "blocks") {
            const result = blockBinding(text,field,edits);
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
    const read = file => readFileSync(join(root,file),"utf8");
    const project = JSON.parse(read("design/project.json"));
    if (project.version !== 1 || !/^src\/[\w/-]+\.html$/.test(project.entry)) fail(422,"Unsupported design project");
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
    function source(file) {
        if (!files().includes(file)) fail(404,"Unknown source file");
        const path = join(root,file);
        const stat = lstatSync(path);
        if (!stat.isFile() || stat.nlink !== 1 || !realpathSync(path).startsWith(root+sep) || stat.size > 1048576) {
            fail(403,"Unsupported project file");
        }
        const text = read(file);
        return {file,text,revision:createHash("sha256").update(text).digest("hex")};
    }
    function design() {
        const {text,revision} = source(project.file);
        return {...project,revision,fields:bindings(text,project.fields).fields};
    }
    let writing = false;
    async function save(change, visual, build) {
        if (writing) fail(423,"A build is in progress. Try again when it finishes.");
        const file = visual ? project.file : change.file;
        const before = source(file);
        const fresh = () => {
            if (source(file).revision !== change.revision) fail(409,"File changed on disk. Reload before saving.");
        };
        fresh();
        if (visual && (!change.values || typeof change.values !== "object")) fail(422,"Missing field values");
        const text = visual ? bindings(before.text,project.fields,change.values).text : change.text;
        if (typeof text !== "string" || Buffer.byteLength(text)>1048576) fail(422,"Invalid source");
        if (file === project.file) bindings(text,project.fields);
        writing = true;
        try {
            const publish = await build(file,text);
            fresh();
            if (before.text !== text) writeFileSync(join(root,file),text,"utf8");
            publish();
            return visual ? design() : source(file);
        } finally { writing = false; }
    }
    return {root,project,files,source,design,save};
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
