import { test } from "node:test";
import { createRequire } from "node:module";
import { join } from "node:path";
import assert from "node:assert/strict";
import { bindings } from "./project-source.mjs";

const field={id:"headerItems",type:"blocks",label:"Components",group:"Content",
    slots:[{id:"start",label:"Start"},{id:"end",label:"End"}],
    kinds:[{id:"text",label:"Text"},{id:"metric",label:"Count",targeted:true}],
    targets:[{id:"tasks",label:"Tasks"},{id:"projects",label:"Projects"}]};
const code=[
    "// Keep this unchanged",
    "export fun headerItems(): List<Block> {",
    "    List<Block> items = [];",
    "    return items;",
    "}",
    'export fun title(): String { return "Hello"; }'
].join("\r\n");
const entry={id:"b1",slot:"end",kind:"metric",text:'État "Live" \\ [preview]',target:"tasks"};
const patch=rows=>({headerItems:JSON.stringify(rows)});
test("Typed component literals preserve source around the list, line numbers and Unicode",()=>{
    const fields=[{id:"title",type:"text"},field];
    const draft=patch([entry,{...entry,id:"b2",text:"Open tasks"}]);
    const result=bindings(code,fields,draft);
    assert.ok(result.text.startsWith("// Keep this unchanged\r\n"));
    assert.deepEqual(result.fields[1].lines,[{id:"b1",line:4,end:4},{id:"b2",line:5,end:5}]);
    assert.equal(result.fields[0].line,9);
    assert.deepEqual(JSON.parse(result.fields[1].value),JSON.parse(draft.headerItems));
    assert.equal(bindings(result.text,fields,patch([])).text,code);
    const handEdited=result.text.replace('kind: "metric",','kind: "metric",\r\n           ');
    const parsed=bindings(handEdited,fields);
    assert.deepEqual(parsed.fields[1].lines[0],{id:"b1",line:4,end:5});
    assert.equal(bindings(handEdited,fields,{title:"Changed",headerItems:parsed.fields[1].value}).text,
        handEdited.replace("Hello","Changed"));
});
test("Reject ambiguous, executable and undeclared component values",()=>{
    for (const data of [[entry,entry],[{...entry,slot:"unlisted"}],[{...entry,kind:"unknown"}],
        [{...entry,text:"$value"}],[{...entry,target:"task.delete"}],[{...entry,kind:"text"}],
        [{...entry,text:" "}],[{...entry,id:"bad id"}],[{...entry,extra:"unexpected"}]]) {
        assert.throws(()=>bindings(code,[field],patch(data)),{status:422});
    }
    const source=bindings(code,[field],patch([entry])).text;
    for (const invalid of [source+source,source.replace('target: "tasks"','target: call()'),
        source.replace('target: "tasks"','target: "tasks.delete"'),source.replace('target:', 'kind:')]) {
        assert.throws(()=>bindings(invalid,[field]),{status:422});
    }
});

let chromium;
try { ({chromium}=createRequire(import.meta.url)("playwright-core")); } catch {}
test("Create, connect, transfer, edit and remove a block with history", {
    skip: !chromium && "Install playwright-core"
},async t=>{
    const browser=await chromium.launch();
    t.after(()=>browser.close());
    const page=await browser.newPage({viewport:{width:1480,height:840}});
    page.setDefaultTimeout(4000);
    const errors=[];
    page.on("pageerror",err=>errors.push(err.message));
    const origin="http://studio.test", preview="http://127.0.0.1:19876/";
    await page.route("**/*",route=>{
        const url=new URL(route.request().url());
        if (url.href===origin+"/") return route.fulfill({contentType:"text/html; charset=utf-8",body:
            '<html lang="en"><link rel="stylesheet" href="project-design.css">'+
            '<body><main id="project-design" style="height:760px"></main><script src="project-design.js"></script></body></html>'});
        if (url.href===preview) return route.fulfill({contentType:"text/html; charset=utf-8",body:
            '<html><body><main data-lily-slot="start"></main><script type="application/json" id="project-schema">'+JSON.stringify({origin,fields:[field]})+
            '</script><script src="/project-canvas.js"></script></body></html>'});
        if ([origin+"/project-design.js",origin+"/project-design.css",preview+"project-canvas.js"].includes(url.href))
            return route.fulfill({path:join(import.meta.dirname,"../src",url.pathname)});
        return route.abort();
    });
    await page.addInitScript(({preview,field})=>{
        if (window!==parent) return;
        window.saved=[];
        window.lilyProject={async request(path,options){
            if (options?.method==="POST") {
                field.value=JSON.parse(options.body).values.headerItems;
                window.saved.push(JSON.parse(field.value));
            }
            return {preview,fields:[field],file:"src/content.flet",revision:"r"+window.saved.length,name:"Example"};
        }};
    },{preview,field:{...field,value:"[]"}});
    await page.goto(origin+"/");
    const button=name=>page.getByRole("button",{name,exact:true});
    const save=button("Save and rebuild");
    await button("Add component").click();
    await page.locator('[data-insert="metric"]').dragTo(page.locator('[data-slot="end"] .pd-empty'));
    assert.deepEqual(errors,[]);
    const controls=page.locator(".pd-block-details");
    await controls.getByLabel("Source").selectOption("projects");
    const input=controls.locator("input");
    assert.equal(await input.inputValue(),"Projects");
    await input.fill("$invalid");
    assert.ok(await save.isDisabled());
    await input.fill("Open");
    await controls.getByLabel("Section").selectOption("start");
    assert.equal(await page.locator('[data-slot="start"] [data-block]').count(),1);
    await button("Duplicate").click();
    await controls.getByLabel("Type").selectOption("text");
    assert.equal(await controls.getByLabel("Source").count(),0);
    await button("Remove").click();
    await page.keyboard.press("Control+z");
    assert.equal(await page.locator("[data-block]").count(),2);
    await page.keyboard.press("Control+y");
    assert.equal(await page.locator("[data-block]").count(),1);
    assert.deepEqual(await page.evaluate(()=>window.saved),[]);
    await save.click();
    await page.getByText("Project rebuilt").waitFor();
    const [row]=await page.evaluate(()=>window.saved[0]);
    assert.deepEqual(row,{id:row.id,kind:"metric",slot:"start",text:"Open",target:"projects"});
    assert.deepEqual(errors,[]);
});

test("A retained specification frame cannot cover the Design inspector after a mode switch", {
    skip: !chromium && "Install playwright-core"
},async t=>{
    const browser=await chromium.launch();
    t.after(()=>browser.close());
    const page=await browser.newPage();
    page.setDefaultTimeout(4000);
    await page.setContent('<html data-lily-project><style>iframe,section{display:block}</style>'+
        '<body><main id="project-design"><button>Insert</button></main>'+
        '<iframe id="project-kassina" title="Kassina" style="position:fixed;inset:0;width:100%;height:100%"></iframe>'+
        '<section id="ribbit-pane" hidden></section></body></html>');
    await page.addStyleTag({path:join(import.meta.dirname,"../src/project-design.css")});
    const spec=page.locator("#project-kassina");
    assert.ok(await spec.isVisible());
    await spec.evaluate(el=>{el.hidden=true;});
    assert.ok(await spec.isHidden());
    assert.ok(await page.locator("#ribbit-pane").isHidden());
    await page.getByRole("button",{name:"Insert"}).click();
    await spec.evaluate(el=>{el.hidden=false;});
    assert.ok(await spec.isVisible());
});
