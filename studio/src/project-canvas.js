(() => {
    const {origin,fields}=JSON.parse(document.getElementById("project-schema").textContent);
    let inspect=false, selected, lastScene, preview;
    const all = f => f?.selector ? [...document.querySelectorAll(f.selector)] : [];
    function outline(el) {
        if (selected === el) return;
        if (selected) selected.style.removeProperty("outline");
        selected=el;
        if (el) el.style.outline="3px solid Highlight";
    }
    const fieldAt = el => fields.filter(f=>f.selector && el.closest(f.selector))
        .sort((a,b)=>Number(el.matches(b.selector))-Number(el.matches(a.selector)))[0];
    document.addEventListener("pointerover",e=>{
        if (inspect) outline(all(fieldAt(e.target))[0]);
    });
    document.addEventListener("click",e=>{
        if (!inspect) return;
        e.preventDefault();
        e.stopImmediatePropagation();
        const field=fieldAt(e.target);
        if (field) parent.postMessage({type:"lily:select",id:field.id},origin);
    },true);
    window.addEventListener("message",e=>{
        if (e.source!==parent || e.origin!==origin) return;
        const {type,values,id,enabled}=e.data || {};
        if (type==="lily:inspect") {inspect=!!enabled; if(!inspect) outline(null);}
        if (type==="lily:focus" && inspect) {
            const el=all(fields.find(f=>f.id===id))[0];
            outline(el);
            el?.scrollIntoView({block:"nearest"});
        }
        if (type!=="lily:design" || !values) return;
        for (const field of fields) {
            const value=values[field.id];
            if (value===undefined) continue;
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
                if (field.property==="text") el.textContent=value;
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
    });
})();
