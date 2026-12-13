import {test} from "node:test";
import assert from "node:assert/strict";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {mkdirSync,mkdtempSync,writeFileSync,readFileSync} from "node:fs";
import {bindings,openSources,applyArtwork} from "./project-source.mjs";

const fields = [
    {id:"title",type:"text"}, {id:"visible",type:"boolean"},
    {id:"spacing",type:"number",min:4,max:32}
];
const text = [
    "// Keep this comment", 'export fun title(): String { return "Hello"; }',
    "export fun visible(): Bool { return true; }",
    "export fun spacing(): Int { return 12; }"
].join("\r\n");
function fixture(){
    const root=mkdtempSync(join(tmpdir(),"lily-project-test-"));
    mkdirSync(join(root,"src"));
    mkdirSync(join(root,"design"));
    const file="src/title.flet";
    writeFileSync(join(root,"design/project.json"),JSON.stringify({version:1,file,fields,entry:"src/index.html"}));
    writeFileSync(join(root,file),text);
    return openSources(root);
}
test("Edit the selected expression and preserve comments, newlines and unrelated functions",()=>{
    const change=bindings(text,fields,{title:'Main "room"',spacing:16,visible:false});
    assert.deepEqual(change.fields.map(f=>f.line),[2,3,4]);
    assert.deepEqual(bindings(change.text,fields).fields.map(f=>f.value),['Main "room"',false,16]);
    assert.equal(change.text,text.replace("Hello",'Main \\"room\\"').replace("true","false").replace("12","16"));
});
test("Refuse ambiguous symbols and edits outside the declared fields",()=>{
    for (const edit of [{other:true},{visible:"false"},{title:"$code"},{spacing:3}]) {
        assert.throws(()=>bindings(text,fields,edit),{status:422});
    }
    assert.throws(()=>bindings(text+"\n"+text,fields),{status:422});
    const project=fixture();
    assert.throws(()=>project.source("../app.flet"),{status:404});
    assert.throws(()=>project.source("design/project.json"),{status:404});
});
test("An unsuccessful build or a competing write leaves disk and active preview intact",async()=>{
    const project=fixture();
    const {file,revision}=project.design();
    const input={file,revision,values:{title:"Changed"}};
    await assert.rejects(project.save(input,true,async()=>{throw Error("compile failed")}),/compile failed/);
    assert.equal(project.source(file).text,text);
    let active=false;
    await assert.rejects(project.save(input,true,async()=>{
        await assert.rejects(project.save(input,true,()=>{}),{status:423});
        writeFileSync(join(project.root,file),text+"\n");
        return ()=>{active=true;};
    }),{status:409});
    assert.equal(active,false);
    assert.equal(readFileSync(join(project.root,file),"utf8"),text+"\n");
});
test("Ribbit and Design share one content revision",async()=>{
    const project=fixture();
    const {file,revision}=project.design();
    const build=async()=>()=>{};
    const first=await project.save({revision,values:{title:"Design"}},true,build);
    assert.match(project.source(file).text,/Design/);
    await assert.rejects(project.save({revision,file,text},false,build),{status:409});
    const second=await project.save({file,revision:first.revision,text:text.replace("Hello","Ribbit")},false,build);
    assert.equal(project.design().revision,second.revision);
    assert.equal(project.design().fields[0].value,"Ribbit");
});

test("Only the declared artwork inside the loading region changes",()=>{
    const field={type:"select",options:["a","b"],value:"b",artwork:{
        a:{motion:"day.svg",still:"day.still.svg"}, b:{motion:"night.svg",still:"night.still.svg"}
    }};
    const image='<img src="day.svg">';
    const region='<!--lily-loading--><source srcset="day.still.svg">'+image+'<img src="mark.svg"><!--/lily-loading-->';
    assert.equal(applyArtwork(image+region,field),image+region.replaceAll("day","night"));
    assert.equal(applyArtwork(image+region),image+region);
    field.artwork.a.motion="../unsafe.svg";
    assert.throws(()=>applyArtwork(region,field),{status:422});
});

test("Panel order rewrites only the literal and requires a complete permutation from either editor", () => {
    const field = {id:"layout", type:"order", selector:"#board", items:[
        {id:"alerts", selector:"#warnings", label:"Alerts"},
        {id:"stats", selector:"#stats", label:"Statistics"}
    ]};
    const original = '// Panels\r\nexport fun layout(): String { return "alerts,stats"; } // Order';
    const result = bindings(original,[field],{layout:"stats,alerts"});
    assert.equal(result.text,original.replace("alerts,stats","stats,alerts"));
    assert.equal(result.fields[0].line,2);
    for (const bad of ["stats","stats,stats","other,stats","stats,alerts,","alerts, stats"]) {
        assert.throws(()=>bindings(original,[field],{layout:bad}),{status:422});
        assert.throws(()=>bindings(original.replace("alerts,stats",bad),[field]),{status:422});
    }
    const alias = {...field,items:[field.items[0],{...field.items[1],selector:"#warnings"}]};
    assert.throws(()=>bindings(original,[alias]),{status:422});
});
