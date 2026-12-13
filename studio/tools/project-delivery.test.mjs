import { test } from "node:test";
import { strict as assert } from "node:assert";
import { mkdtempSync, writeFileSync, readFileSync, existsSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { moduleInfo, webFiles, writeSite } from "./project-delivery.mjs";
import { launch } from "./open-project.mjs";

const temp=()=>mkdtempSync(join(tmpdir(),"lily-delivery-"));
const entry="src/index.html";
const required=["froglet-page.js",entry,"src/index.js"];

test("Module summary excludes private settings and does not execute code",()=>{
    const root=temp();
    assert.equal(moduleInfo(root),null);
    writeFileSync(join(root,"lily.plugin.toml"),'[module]\nid = "workshop"\nversion = "1.2.3"\nruntime = "froglet"\n[contributes]\nmodes = ["workshop.home"]\n[settings]\nsecret = "private"');
    assert.deepEqual(moduleInfo(root),{id:"workshop",version:"1.2.3",runtime:"froglet",modes:["workshop.home"]});
});

test("Web export includes only the declared static entry and public assets",()=>{
    assert.deepEqual(webFiles({entry}),[]);
    assert.deepEqual(webFiles({entry,webFiles:required}),required);
    for(const name of ["../out.html","/src/index.html","src\\index.js","src/studio.html","src/a.flet","src/.env","src/index.js","src/plugin.js","src/con.svg","lily.plugin.toml","src/other.txt"]) {
        assert.throws(()=>webFiles({entry,webFiles:[...required,name]}),{status:422});
    }
    assert.throws(()=>webFiles({entry,webFiles:["src/index.js"]}),{status:422});
});

test("Successive exports keep previous versions intact and content hashed",()=>{
    const root=temp();
    const files=new Map(required.map(name=>[name,Buffer.from("one")]));
    assert.throws(()=>writeSite(root,new Map([...files,["../escape",Buffer.from("no")]])),{status:422});
    const one=writeSite(root,files);
    const two=writeSite(root,files);
    assert.notEqual(one.folder,two.folder);
    assert.equal(one.sha256,two.sha256);
    files.set(entry,Buffer.from("two"));
    assert.notEqual(one.sha256,writeSite(root,files).sha256);
    assert.equal(readFileSync(join(one.folder,entry),"utf8"),"one");
});

test("Export requires an authorized editor and never exposes other checkout files",async t=>{
    const folder=temp();
    const {mkdirSync}=await import("node:fs");
    for(const name of ["src","design"]) mkdirSync(join(folder,name));
    for(const name of ["src/studio.html",entry,"index.html"]) writeFileSync(join(folder,name),"<html></html>");
    writeFileSync(join(folder,"design/project.json"),JSON.stringify({name:"Example",version:1,entry,fields:[]}));
    const instance=await launch({folder,studio:folder,ribbit:folder,site:folder,frog:"unused"});
    t.after(()=>instance.close());
    const editor=new URL(instance.url);
    const url=editor.origin+"/__project/delivery";
    const headers={authorization:"Bearer "+editor.hash.slice(9),"Content-Type":"application/json"};
    assert.equal((await fetch(url)).status,403);
    assert.equal((await fetch(url,{headers})).status,200);
    assert.equal((await fetch(url,{method:"POST",headers,body:"{}"})).status,403);
    assert.equal((await fetch(url,{method:"POST",headers:{...headers,origin:editor.origin},body:"{}"})).status,422);
    assert.equal((await fetch(new URL("/__release/fake/src/index.js",instance.preview))).status,404);
    assert.equal(existsSync(join(folder,"dist")),false);
});
