(() => {
    const match = /^#project=([\w-]{43})$/.exec(location.hash);
    if (match) {
        sessionStorage.setItem("lily-project",match[1]);
        history.replaceState(null,"","#/design");
    }
    const token = sessionStorage.getItem("lily-project");
    let info, pending;
    async function request(path, options = {}) {
        if (!/^\/__project\/(design|source|files|spec)(\?|$)/.test(path)) throw Error("Unknown project operation");
        const response = await fetch(path,{...options,redirect:"error",headers:{
            "Authorization":"Bearer "+token,"Content-Type":"application/json"
        }});
        const data = await response.json();
        if (!response.ok) throw Object.assign(Error(data.error),{status:response.status});
        if (options.method==="POST" && path==="/__project/design") {
            window.dispatchEvent(new CustomEvent("lily:source",{detail:{file:data.file,revision:data.revision}}));
        }
        return data;
    }
    function sync() {
        syncSpec();
        const name = document.querySelector("#project-name");
        if (name && info && name.textContent!==info.name) name.textContent=info.name;
        if (pending && document.querySelector("#project-code")) {
            const detail = pending;
            pending = null;
            setTimeout(()=>window.dispatchEvent(new CustomEvent("lily:code",{detail})),0);
        }
    }
    let slot, frame, loading=false;
    function place() {
        if (!frame) return;
        const rect=slot?.getBoundingClientRect();
        frame.hidden=!rect || !rect.width || !rect.height;
        if (!frame.hidden) Object.assign(frame.style,{left:rect.left+"px",top:rect.top+"px",
            width:rect.width+"px",height:rect.height+"px"});
    }
    const measure=new ResizeObserver(place);
    async function openSpec() {
        if (loading || frame) return;
        loading=true;
        try {
            const {url}=await request("/__project/spec");
            const element=document.createElement("iframe");
            const language=document.documentElement.lang==="en"?"en":"fr";
            const theme=document.documentElement.dataset.theme==="dark"?"nd_olive":"nl_olive";
            element.src=url+"&screen=spec&view=noeuds&theme="+theme+"&lang="+language;
            element.title="Kassina";
            element.id="project-kassina";
            element.referrerPolicy="no-referrer";
            element.style.cssText="position:fixed;z-index:3;border:0";
            frame=element;
            document.body.append(frame);
            place();
        } catch {
            if (!slot) return;
            const status=slot.querySelector("[role=status]");
            status.textContent=status.dataset.error;
            slot.querySelector("button").hidden=false;
        } finally {loading=false;}
    }
    function syncSpec() {
        const current=document.getElementById("project-spec");
        if (slot===current) return;
        measure.disconnect();
        slot=current;
        if (slot) {
            measure.observe(slot);
            slot.querySelector("button").onclick=openSpec;
            openSpec();
        }
        place();
    }
    window.addEventListener("resize",place);
    document.addEventListener("animationend",place);
    new MutationObserver(sync).observe(document.body,{subtree:true,childList:true});
    window.lilyProject={request,code(file,line) {
        pending={file,line,column:1};
        document.querySelector("#rail-code")?.click();
        sync();
    }};
    request("/__project/files").then(data=>{info=data;sync()}).catch(e=>{info={name:e.message};sync()});
    document.addEventListener("click",event=>{
        if (event.target.closest("#project-preview") && info?.preview) window.open(info.preview,"_blank","noopener");
    });
})();
