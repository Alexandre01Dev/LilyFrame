import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, writeFileSync, linkSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { launch } from "./open-project.mjs";
import { backendSources } from "./project-backend.mjs";

function project() {
    const root=mkdtempSync(join(tmpdir(),"studio server "));
    const app=join(root,"web");
    mkdirSync(join(app,"design"),{recursive:true});
    mkdirSync(join(root,"backend"));
    const manifest=join(app,"design","backend.json");
    const file=join(root,"backend","main.flet");
    const item={label:"Server",file:"backend/main.flet"};
    const write=rows=>writeFileSync(manifest, JSON.stringify(rows));
    write([item]);
    writeFileSync(file,"first");
    return {app,file,manifest,write,item,open:()=>backendSources(app,manifest)};
}

test("Only explicit file IDs can be read, with a fresh digest per read",()=>{
    const p=project(), read=p.open();
    assert.deepEqual(read(null),{files:[{id:"0",...p.item}]});
    assert.throws(()=>read(p.item.file),{status:404});
    const first=read("0");
    assert.equal(first.text,"first");
    writeFileSync(p.file,"second");
    assert.notEqual(read("0").revision,first.revision);
    assert.equal(read("0").text,"second");
    linkSync(p.file,p.file+".linked");
    assert.throws(()=>read("0"),{status:422});
});

test("The manifest and entries must be bounded and inside the declared project",()=>{
    const p=project();
    assert.throws(()=>backendSources(p.app,p.file),{status:422});
    for(const rows of [[],[p.item,p.item],[{...p.item,label:"<button>"}],
        ...["../other.flet","/server/main.flet","backend/.secret","backend/main.yml","backend/missing.flet"]
            .map(file=>[{...p.item,file}])]) {
        p.write(rows);
        assert.throws(p.open,{status:422});
    }
    p.write([p.item]);
    const read=p.open();
    writeFileSync(p.file,"x".repeat(1024*1024+1));
    assert.throws(()=>read("0"),{status:422});
});

test("The Server view requires an explicit manifest and an authenticated editor session", async t => {
    const {app,manifest}=project();
    mkdirSync(join(app,"src"));
    writeFileSync(join(app,"src","studio.html"),"<html><head></head><body></body></html>");
    for(const entry of ["src/index.html","index.html"]) writeFileSync(join(app,entry),"<html></html>");
    writeFileSync(join(app,"design","project.json"),JSON.stringify({
        version:1,name:"Example",entry:"src/index.html",fields:[]
    }));
    for (const backend of [undefined,manifest]) {
        const session=await launch({folder:app,studio:app,site:app,ribbit:app,frog:"unused",backend});
        t.after(()=>session.close());
        const editor=new URL(session.url);
        const headers={authorization:"Bearer "+editor.hash.slice(9)};
        const url=editor.origin+"/__project/backend?id=0";
        const page=await (await fetch(editor)).text();
        assert.equal(page.includes("data-project-backend"),Boolean(backend));
        assert.equal((await fetch(url)).status,403);
        const result=await fetch(url,{headers});
        assert.equal(result.status,backend?200:404);
        if(backend) assert.equal((await result.json()).text,"first");
        assert.equal((await fetch(url,{headers,method:"POST"})).status,404);
    }
});
