import {test} from "node:test";
import assert from "node:assert/strict";
import {createHash} from "node:crypto";
import {mkdirSync,mkdtempSync,readFileSync,writeFileSync} from "node:fs";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {bindings,openSources} from "./project-source.mjs";

const pc = {id:"desktop",label:"PC",formFactor:"desktop",width:1280,height:800,layer:""};
const phone = {id:"phone",label:"Mobile",formFactor:"mobile",width:390,height:844,layer:""};
const small = {...phone,id:"compact",label:"Téléphone étroit",layer:"handset",width:320};
const tablet = {...small,id:"touch",label:"Tablette",formFactor:"tablet",width:768,height:1024};
const title = {id:"title",selector:"#title",property:"text",type:"text"};
const mobile = {...title,id:"mobileTitle",layer:"handset",overrides:"title"};
const fields = [mobile,title,{id:"rows",type:"number",min:1,max:10,layer:"wide"}];
const source = [
    '// Keep comments and line endings',
    'export fun title(): String { return "Services"; }',
    'export fun mobileTitle(): String { return "My games"; }',
    'export fun rows(): Int { return 7; }'
].join("\r\n");
const file = "src/appearance.flet";
const build = async()=>()=>{};
const hash = text=>createHash("sha256").update(text).digest("hex");
function fixture(extra={}) {
    const root = mkdtempSync(join(tmpdir(),"lily-views-"));
    mkdirSync(join(root,"src"));
    mkdirSync(join(root,"design"));
    const manifest = join(root,"design/project.json");
    const data = {version:1,file,fields,entry:"src/index.html",name:"Exemple",extra:{keep:"é"},...extra};
    writeFileSync(manifest,JSON.stringify(data,null,2).replaceAll("\n","\r\n")+"\r\n");
    writeFileSync(join(root,file),source);
    return {root,manifest,data,read:()=>readFileSync(manifest,"utf8")};
}
const change = ({revision,viewsRevision},views,values={})=>({revision,viewsRevision,views,values});

test("Legacy projects receive two views without rewriting their manifest",async()=>{
    const f=fixture(), before=f.read(), app=openSources(f.root), design=app.design();
    assert.deepEqual(design.views,[pc,phone]);
    assert.equal(design.viewsRevision,hash(before));
    assert.equal(design.revision,hash(source));
    await app.save({revision:design.revision,values:{title:"Servers"}},true,build);
    assert.equal(f.read(),before);
    assert.equal(app.source(file).text,source.replace('"Services"','"Servers"'));
    assert.throws(()=>app.source("design/project.json"),{status:404});
    await app.save(change(app.design(),[pc,phone]),true,build);
    assert.deepEqual(JSON.parse(f.read()).views,[pc,phone]);
});

test("A shared layer overrides only its own binding and survives removing all of its views",async()=>{
    const f=fixture(), app=openSources(f.root), before=app.design();
    const views=[small,tablet,{...pc,layer:"unused"}];
    const first=await app.save({...change(before,views,{mobileTitle:"Mes jeux"}),fields:[],name:"Other"},true,build);
    assert.deepEqual(first.views,views);
    assert.deepEqual(app.project.views,views);
    assert.equal(first.viewsRevision,hash(f.read()));
    assert.deepEqual(JSON.parse(f.read()),{...f.data,views});
    assert.equal(f.read().replaceAll("\r\n","").includes("\n"),false);
    assert.equal(app.source(file).text,source.replace("My games","Mes jeux"));
    assert.deepEqual(openSources(f.root).design(),first);
    const second=await app.save(change(first,[pc]),true,build);
    assert.equal(second.revision,first.revision);
    assert.notEqual(second.viewsRevision,first.viewsRevision);
    assert.deepEqual(second.fields,first.fields);
    assert.deepEqual(JSON.parse(f.read()),{...f.data,views:[pc]});
    assert.deepEqual((await app.save(change(second,[phone,small]),true,build)).fields,first.fields);
});

test("Editing views preserves unrelated JSON bytes, including nested views and quoted delimiters",async()=>{
    const f=fixture({views:[pc]});
    const tricky='{"views":[42], "label":"a ] } \\"views\\""}';
    const original=JSON.stringify(f.data).replace(JSON.stringify(f.data.extra),tricky)
        .replace('"views":['+JSON.stringify(pc),'"\\u0076iews" : ['+JSON.stringify(pc));
    writeFileSync(f.manifest,original);
    const app=openSources(f.root);
    const views=[{...small,label:'a ] } "views"'}];
    await app.save(change(app.design(),views),true,build);
    assert.equal(f.read(),original.replace(JSON.stringify([pc]),JSON.stringify(views)));
    await app.save(change(app.design(),[pc]),true,build);
    assert.equal(f.read(),original);
});

test("Only a complete, bounded list of distinct views can be saved",async()=>{
    const f=fixture(), before=f.read(), app=openSources(f.root), design=app.design();
    const invalid=[null,{},[],[null],[pc,pc],Array.from({length:13},(_,i)=>({...pc,id:"v"+i}))];
    for (const patch of [
        {id:""},{id:"../view"},{id:"A"},{id:"x".repeat(33)},{label:" "},{label:"\nOops"},
        {label:"x".repeat(41)},{formFactor:"phone"},{layer:null},{layer:"../../outside"},
        {width:239},{height:4097},{width:"400"},{height:541.25},{file:"src/other.flet"}
    ]) invalid.push([{...pc,...patch}]);
    let built=false;
    for (const views of invalid) {
        await assert.rejects(app.save(change(design,views,{title:"Changed"}),true,async()=>{built=true;}),{status:422});
    }
    assert.equal(built,false);
    assert.equal(f.read(),before);
    assert.equal(app.source(file).text,source);
    assert.throws(()=>openSources(fixture({views:[pc,pc]}).root),{status:422});
    const views=Array.from({length:12},(_,i)=>({...pc,id:"v"+i,label:"é".repeat(40),width:240,height:4096}));
    assert.deepEqual((await app.save(change(design,views),true,build)).views,views);
});

test("Layer references and the shared binding's value constraints apply in Design and Code",async()=>{
    for (const bad of [
        {...mobile,layer:""}, {...mobile,layer:"unsafe/name"}, {...mobile,overrides:"absent"},
        {...mobile,overrides:"mobileTitle"}, {...mobile,selector:"#other"}, {...mobile,property:"gap"},
        {...mobile,type:"number"}, {...mobile,id:"title"}
    ]) assert.throws(()=>bindings(source,[title,bad]),{status:422});
    assert.throws(()=>bindings(source,[{...mobile,type:"unknown"}]),{status:422});
    assert.throws(()=>bindings(source,[title,mobile,{...mobile,id:"another"}]),{status:422});
    assert.throws(()=>bindings(source,[title,mobile,{...mobile,id:"other",layer:"wide",overrides:mobile.id}]),{status:422});
    const constrained={...title,type:"select",options:["Services","My games"]};
    const scoped={...mobile,type:"select",options:["My games","Forbidden"]};
    const f=fixture({fields:[constrained,scoped]}), app=openSources(f.root), design=app.design();
    for (const edit of [{mobileTitle:"Forbidden"},{mobileTitle:"Services"},{unknown:"Other"}])
        await assert.rejects(app.save(change(design,[small],edit),true,build),{status:422});
    await assert.rejects(app.save({file,revision:design.revision,text:source.replace("My games","Forbidden")},false,build),{status:422});
    assert.equal(app.source(file).text,source);
    assert.equal(f.read().includes('"views"'),false);
});

test("Source and manifest revisions are guarded separately before and after the build",async()=>{
    const f=fixture(), app=openSources(f.root), design=app.design();
    const edit=change(design,[small],{title:"Edited"});
    await assert.rejects(app.save({...edit,viewsRevision:undefined},true,build),{status:422});
    await assert.rejects(app.save({...edit,revision:"old"},true,build),{status:409});
    await assert.rejects(app.save({...edit,viewsRevision:"old"},true,build),{status:409});
    await assert.rejects(app.save({...edit,file,text:source},false,build),{status:422});
    const external=JSON.stringify({...f.data,views:[tablet],name:"Changed elsewhere"});
    let published=false;
    await assert.rejects(app.save(edit,true,async()=>{
        writeFileSync(f.manifest,external);
        return ()=>{published=true;};
    }),{status:409});
    assert.equal(published,false);
    assert.equal(f.read(),external);
    assert.equal(app.source(file).text,source);
    const fresh=app.design();
    assert.deepEqual(fresh.views,[tablet]);
    await assert.rejects(app.save(edit,true,build),{status:409});
    await assert.rejects(app.save(change(fresh,[small]),true,async()=>{
        writeFileSync(join(f.root,file),source+"\n");
        return ()=>{published=true;};
    }),{status:409});
    assert.equal(f.read(),external);
    assert.equal(published,false);
});

test("A failed build or preview handoff leaves both files unchanged",async()=>{
    const f=fixture(), app=openSources(f.root), before=f.read(), design=app.design();
    const edit=change(design,[small],{title:"Edited"});
    const failure=()=>{throw Error("failed");};
    for (const compile of [failure,async()=>failure]) {
        await assert.rejects(app.save(edit,true,compile),/failed/);
        assert.equal(f.read(),before);
        assert.equal(app.source(file).text,source);
        assert.deepEqual(app.design(),design);
    }
});

test("A failed manifest write restores the previous Flet source",async()=>{
    const f=fixture(), app=openSources(f.root), before=f.read(), design=app.design();
    const edit=change(design,[small],{title:"Edited"});
    // Simulate the second write failing after the compile, even on a privileged CI account.
    const {default:fs}=await import("node:fs");
    const {syncBuiltinESMExports}=await import("node:module");
    const original=fs.writeFileSync;
    let failed=false;
    try {
        fs.writeFileSync=(path,...args)=>{
            if (path===f.manifest) {
                failed=true;
                throw Error("Read-only manifest");
            }
            return original(path,...args);
        };
        syncBuiltinESMExports();
        await assert.rejects(app.save(edit,true,build),/Read-only manifest/);
    } finally {
        fs.writeFileSync=original;
        syncBuiltinESMExports();
    }
    assert.equal(failed,true);
    assert.equal(f.read(),before);
    assert.equal(app.source(file).text,source);
});
