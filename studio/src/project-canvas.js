(() => {
    const {origin,fields:schema}=JSON.parse(document.getElementById("project-schema").textContent);
    let fields=schema.filter(f=>!f.layer);
    let inspect=false, selected, lastScene, preview;
    const all = f => f?.selector ? [...document.querySelectorAll(f.selector)] : [];
    let blocks = fields.filter(f=>f.type==="blocks");
    let pages = blocks.find(f=>f.pages);
    let designValues;
    // The Flet module can mount after iframe load. Replay any early draft and selection
    // once the application owns its page heading and its event listeners are installed.
    if (pages && !document.querySelector("[data-lily-page]")) {
        const ready=new MutationObserver(()=>{
            if (!document.querySelector("[data-lily-page]")) return;
            ready.disconnect();
            if (!designValues) return;
            window.dispatchEvent(new Event("lily-components"));
            parent.postMessage({type:"lily:ready"},origin);
        });
        ready.observe(document.documentElement,{childList:true,subtree:true,attributes:true,attributeFilter:["data-lily-page"]});
    }
    function pageOf(id) {
        if (!pages) return "";
        const list = JSON.parse(designValues?.[pages.id] || "[]");
        const byId = new Map(list.map(row=>[row.id,row]));
        let row=byId.get(id);
        for (let remaining=list.length;row && remaining>0;remaining--) {
            if (row.kind==="page") return row.id;
            row=byId.get(row.slot);
        }
        return "";
    }
    function showPage(id) {
        document.documentElement.setAttribute("data-lily-current",id);
        window.dispatchEvent(new Event("lily-page"));
    }
    const componentAt = el => {
        if (pages) {
            const link = el.closest("[data-lily-page-link],[data-lily-page]");
            const id = link?.dataset.lilyPageLink || link?.dataset.lilyPage;
            if (id && pageOf(id)) return {node:link,field:pages,id};
        }
        const node = el.closest("[data-lily-block]");
        const slot = node?.closest("[data-lily-slot]")?.dataset.lilySlot;
        const field = blocks.find(f=>f.slots.some(s=>s.id===slot) || (slot && f.pages && pageOf(slot)===slot));
        return field && {node,field};
    };
    let groups = fields.filter(f=>f.type==="order");
    let grip, hovered, drag, drop, locale;
    function panels(group) {
        const board = all(group)[0];
        if (!board) return [];
        return group.items.flatMap(item=>{
            const el = all(item)[0];
            return el?.parentElement === board ? [{group,item,el}] : [];
        });
    }
    function reorder(group,value) {
        const children = panels(group);
        const byId = new Map(children.map(entry=>[entry.item.id,entry.el]));
        const ordered = value.split(",").map(key=>byId.get(key)).filter(Boolean);
        if (!ordered.length) return;
        const parent = ordered[0].parentElement;
        const current = [...parent.children].filter(el=>ordered.includes(el));
        if (current.every((el,i)=>el===ordered[i])) return;
        hideGrip();
        for (const el of ordered) parent.append(el);
    }
    function move(entry, target) {
        parent.postMessage({type:"lily:move",id:entry.group.id,panel:entry.item.id,target},origin);
    }
    function hideGrip() {
        if (grip) grip.hidden=true;
        hovered=null;
    }
    function positionGrip() {
        if (!hovered || drag) return;
        const {el}=hovered;
        const rect=el.getBoundingClientRect();
        if (!inspect || !el.isConnected || !rect.width || rect.top < 0 || rect.top > innerHeight) return hideGrip();
        grip.style.left = (rect.left + rect.width/2 - 22)+"px";
        grip.style.top = Math.max(0,rect.top-12)+"px";
    }
    function endDrag(cancel) {
        if (!drag) return;
        const {entry,pointer}=drag;
        drag=null;
        if (grip.hasPointerCapture(pointer)) grip.releasePointerCapture(pointer);
        grip.style.cursor="grab";
        outline(null);
        if (!cancel && drop) move(entry,drop.item.id);
        else if (!cancel) move(entry,entry.item.id);
        drop=null;
        hideGrip();
    }
    function showGrip(entry) {
        if (!entry || !inspect) return hideGrip();
        if (!grip) {
            grip=document.createElement("button");
            grip.type="button";
            grip.dataset.lilyHandle="";
            grip.style.cssText="position:fixed;z-index:9998;width:44px;height:26px;padding:0;border:1px solid Canvas;border-radius:6px;cursor:grab;touch-action:none;background:Highlight;color:HighlightText;line-height:1";
            grip.innerHTML='<svg aria-hidden="true" width="24" height="14" viewBox="0 0 24 14"><path d="M5 4h.1M12 4h.1M19 4h.1M5 10h.1M12 10h.1M19 10h.1" stroke="currentColor" stroke-width="3" stroke-linecap="round"/></svg>';
            document.body.append(grip);
            grip.onpointerdown=e=>{
                if (!hovered || !e.isPrimary || e.button!==0) return;
                grip.setPointerCapture(e.pointerId);
                grip.style.cursor="grabbing";
                drag={entry:hovered,pointer:e.pointerId};
                drop=hovered;
            };
            grip.onpointermove=e=>{
                if (!drag || drag.pointer!==e.pointerId) return;
                const {clientX:x,clientY:y}=e;
                drop=panels(drag.entry.group).find(({el})=>{
                    const r=el.getBoundingClientRect();
                    return x>=r.left && x<=r.right && y>=r.top && y<=r.bottom;
                });
                outline(drop?.el);
            };
            grip.onpointerup=e=>{
                if (drag?.pointer===e.pointerId) endDrag(false);
            };
            grip.onpointercancel=grip.onlostpointercapture=()=>endDrag(true);
            grip.onkeydown=e=>{
                if (!hovered) return;
                if (e.key==="Escape") { endDrag(true); hideGrip(); return; }
                if (["Enter"," "].includes(e.key)) { e.preventDefault(); move(hovered,hovered.item.id); }
            };
            document.addEventListener("scroll",positionGrip,true);
            window.addEventListener("resize",positionGrip);
            window.addEventListener("blur",()=>endDrag(true));
        }
        hovered=entry;
        const name = locale==="fr" ? "Déplacer · "+(entry.item.labelFr||entry.item.label) : "Move · "+entry.item.label;
        grip.title=name;
        grip.setAttribute("aria-label",name);
        grip.hidden=false;
        positionGrip();
    }
    document.addEventListener("pointerleave",()=>{
        if (!drag && document.activeElement!==grip) hideGrip();
    });
    document.addEventListener("keydown",e=>{
        if (e.key==="Escape" && drag) { e.preventDefault(); endDrag(true); }
    },true);
    function outline(el) {
        if (selected === el) return;
        if (selected) selected.style.removeProperty("outline");
        selected=el;
        if (el) el.style.outline="3px solid Highlight";
    }
    const fieldAt = el => fields.filter(f=>f.selector && el.closest(f.selector))
        .sort((a,b)=>Number(el.matches(b.selector))-Number(el.matches(a.selector)))[0];
    document.addEventListener("pointerover",e=>{
        if (!inspect || drag || grip?.contains(e.target)) return;
        const entry=groups.flatMap(panels).find(({el})=>el.contains(e.target));
        showGrip(entry);
        const field=fieldAt(e.target);
        outline(componentAt(e.target)?.node || (field?.property==="text" ? all(field)[0] : entry?.el || all(field)[0]));
    });
    document.addEventListener("click",e=>{
        if (!inspect) return;
        e.preventDefault();
        e.stopImmediatePropagation();
        if (grip?.contains(e.target)) return;
        const field=fieldAt(e.target);
        const component=componentAt(e.target);
        if (component) parent.postMessage({type:"lily:select",id:component.field.id,block:component.id || component.node.dataset.lilyBlock},origin);
        else if (field) parent.postMessage({type:"lily:select",id:field.id},origin);
    },true);
    window.addEventListener("message",e=>{
        if (e.source!==parent || e.origin!==origin) return;
        const {type,values,id,enabled}=e.data || {};
        if (type==="lily:device") {
            const form=e.data.formFactor;
            if (!["desktop","tablet","mobile"].includes(form)) return;
            const root=document.documentElement;
            if(Array.isArray(e.data.fields)) {
                const active=new Set(e.data.fields);
                fields=schema.filter(f=>active.has(f.id));
                blocks=fields.filter(f=>f.type==="blocks");
                pages=blocks.find(f=>f.pages);
                groups=fields.filter(f=>f.type==="order");
                root.dataset.lilyView=e.data.id;
                root.dataset.lilyLayer=e.data.layer || "";
            }
            if (root.dataset.formFactor!==form) {
                root.dataset.formFactor=form;
                window.dispatchEvent(new Event("resize"));
            }
            return;
        }
        if (type==="lily:inspect") {
            inspect=!!enabled;
            if (e.data.locale) locale=e.data.locale;
            if (!inspect) {endDrag(true); hideGrip(); outline(null);}
        }
        if (type==="lily:focus" && inspect) {
            const field=fields.find(f=>f.id===id);
            if (pages) {
                const page = field===pages ? pageOf(e.data.block) : "";
                const previous = document.documentElement.getAttribute("data-lily-current");
                showPage(page);
                if (previous!==page && !page && designValues) requestAnimationFrame(()=>apply(designValues));
            }
            if (field?.type==="blocks") {
                requestAnimationFrame(()=>{
                    if (!inspect) return;
                    const el=[...document.querySelectorAll("[data-lily-block],[data-lily-page]")].find(node=>
                        e.data.block && (node.dataset.lilyBlock===e.data.block || node.dataset.lilyPage===e.data.block));
                    outline(el);
                    if (el?.hasAttribute("data-lily-page")) {
                        // A LilyFrame shell can scroll inside a main element instead of the window.
                        for (let parent=el.parentElement;parent;parent=parent.parentElement) parent.scrollTop=0;
                    } else el?.scrollIntoView({block:"nearest"});
                });
                return;
            }
            const el=field?.type==="order" ? panels(field).find(p=>p.item.id===e.data.panel)?.el : all(field)[0];
            outline(el);
            if (el && field.type==="order" && el.parentElement.firstElementChild === el) {
                window.scrollTo(0,0);
            } else el?.scrollIntoView({block:"nearest"});
        }
        if (type!=="lily:design" || !values) return;
        designValues = values;
        apply(values);
    });
    function apply(values) {
        for (const field of fields) {
            const value=values[field.id];
            if (value===undefined) continue;
            if (field.type==="blocks") {
                const name="data-lily-"+field.id;
                if (document.documentElement.getAttribute(name)!==value) {
                    document.documentElement.setAttribute(name,value);
                    window.dispatchEvent(new Event("lily-components"));
                }
                continue;
            }
            if (field.type==="order") {
                reorder(field,value);
                if (hovered) positionGrip();
                continue;
            }
            if (field.property==="loading" && field.options.includes(value)) {
                if (lastScene && lastScene!==value && field.artwork?.[value]) {
                    preview?.remove();
                    const image=document.createElement("img");
                    image.alt=value;
                    const pose=matchMedia("(prefers-reduced-motion: reduce)").matches?"still":"motion";
                    image.src=field.artwork[value][pose];
                    preview=image;
                    image.style.cssText="position:fixed;inset:0;width:100%;height:100%;object-fit:cover;z-index:9999;pointer-events:none";
                    document.body.append(image);
                    setTimeout(()=>image.remove(),2200);
                }
                lastScene=value;
            }
            all(field).forEach((el,i)=>{
                if (field.property==="text" && el.textContent!==value) {
                    // Preserve the text node held by the reactive view when switching pages.
                    if (el.childNodes.length===1 && el.firstChild.nodeType===Node.TEXT_NODE) el.firstChild.data=value;
                    else el.textContent=value;
                }
                if (field.property==="gap") el.style.gap=Number(value)+"px";
                if (field.property==="padding") el.style.padding=Number(value)+"px";
                if (field.property==="radius") el.style.borderRadius=Number(value)+"px";
                if (field.property==="first") el.style.order=value?"-1":"0";
                if (field.property==="placeholder") {
                    el.placeholder=value;
                    el.setAttribute("aria-label",value);
                }
                if (field.property==="visible") el.style.display=value?"flex":"none";
                if (field.property==="limit") el.style.display=i<value?"flex":"none";
            });
        }
    }
})();
