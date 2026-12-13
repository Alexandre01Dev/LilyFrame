import { test } from "node:test";
import { createRequire } from "node:module";
import { join } from "node:path";
import assert from "node:assert/strict";

let chromium;
try { ({chromium}=createRequire(import.meta.url)("playwright-core")); } catch {}
test("Reorder independent sections by pointer and keyboard and keep the draft until save", {
    skip: !chromium && "Install playwright-core"
},async t=>{
    const browser=await chromium.launch();
    t.after(()=>browser.close());
    const page=await browser.newPage({viewport:{width:1480,height:840}});
    page.setDefaultTimeout(4000);
    const errors=[];
    page.on("pageerror",err=>errors.push(err.message));
    const origin="http://studio.test", preview="http://127.0.0.1:19875/";
    const field={id:"panels",type:"order",property:"order",label:"Panel order",group:"Layout",
        selector:"#layout",value:"one,two,three",items:["one","two","three"].map(id=>({id,label:id,selector:"#"+id}))};
    await page.route("**/*",route=>{
        const url=new URL(route.request().url());
        if (url.href===origin+"/") return route.fulfill({contentType:"text/html; charset=utf-8",body:
            '<html lang="en"><link rel="stylesheet" href="project-design.css">'+
            '<body><main id="project-design" style="height:760px"></main><script src="project-design.js"></script></body></html>'});
        if (url.href===preview) return route.fulfill({contentType:"text/html; charset=utf-8",body:
            '<html><body><main id="layout" style="margin:32px">'+field.items.map(({id})=>
                '<section id="'+id+'" style="height:120px">'+id+'</section>').join("")+
            '</main><script type="application/json" id="project-schema">'+JSON.stringify({origin,fields:[field]})+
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
                field.value=JSON.parse(options.body).values.panels;
                window.saved.push(field.value);
            }
            return {preview,fields:[field],file:"src/layout.flet",revision:"r"+window.saved.length,name:"Example"};
        }};
    },{preview,field});
    await page.goto(origin+"/");
    const canvas=page.frameLocator("#project-design iframe");
    const row=key=>page.locator('[data-panel="'+key+'"] button:first-child');
    const order=async keys=>{
        await page.waitForFunction(value=>[...document.querySelectorAll("[data-panel]")].map(el=>el.dataset.panel).join(",")===value,keys);
        await canvas.locator("#layout > :first-child#"+keys.split(",")[0]).waitFor();
        assert.equal(await canvas.locator("#layout > section").evaluateAll(nodes=>nodes.map(el=>el.id).join(",")),keys);
    };
    await order("one,two,three");
    await row("two").focus();
    await page.keyboard.press("Control+ArrowUp");
    await order("two,one,three");
    assert.ok(await row("two").evaluate(el=>el===document.activeElement));
    await page.keyboard.press("Control+z");
    await order("one,two,three");
    await page.keyboard.press("Control+y");
    await order("two,one,three");
    await page.getByRole("button",{name:"Move down · two"}).click();
    await order("one,two,three");
    const grip=canvas.locator("[data-lily-handle]");
    for (const cancel of [true,false]) {
        await canvas.locator("#three").hover();
        await grip.hover();
        await page.mouse.down();
        const target=await canvas.locator("#one").boundingBox();
        await page.mouse.move(target.x+50,target.y+30,{steps:10});
        if (cancel) await page.keyboard.press("Escape");
        await page.mouse.up();
        if (cancel) await order("one,two,three");
    }
    await order("three,one,two");
    assert.deepEqual(await page.evaluate(()=>window.saved),[]);
    await page.getByRole("button",{name:"Save and rebuild"}).click();
    await page.getByText("Project rebuilt").waitFor();
    await order("three,one,two");
    assert.deepEqual(await page.evaluate(()=>window.saved),["three,one,two"]);
    assert.deepEqual(errors,[]);
});
