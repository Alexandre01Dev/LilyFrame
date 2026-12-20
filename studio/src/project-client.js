(() => {
    const match = /^#project=([\w-]{43})$/.exec(location.hash);
    if (match) {
        sessionStorage.setItem("lily-project",match[1]);
        history.replaceState(null,"","#/design");
    }
    const token = sessionStorage.getItem("lily-project");
    let info, pending;
    async function request(path, options = {}) {
        if (!/^\/__project\/(design|source|files|spec|delivery|backend)(\?|$)/.test(path)) throw Error("Unknown project operation");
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
    const label=(fr,en)=>document.documentElement.lang==="en"?en:fr;
    function element(tag,text) {
        const el=document.createElement(tag);
        if (text) el.textContent=text;
        return el;
    }
    function syncDelivery() {
        const preview=document.querySelector("#project-preview");
        if (!preview) return;
        const existing=document.querySelector("#project-delivery");
        if (existing) {
            const title=label("Modules et export web","Modules and web export");
            if (existing.title!==title) {
                existing.title=title;
                existing.setAttribute("aria-label",title);
                existing.querySelector("span").textContent=label("Exporter","Export");
            }
            return;
        }
        const button=element("button");
        button.type="button";
        button.id="project-delivery";
        button.setAttribute("aria-haspopup","dialog");
        button.title=label("Modules et export web","Modules and web export");
        button.setAttribute("aria-label",button.title);
        button.innerHTML='<svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true"><path d="M12 16V3m-6 6 6-6 6 6M4 14v6h16v-6"/></svg>';
        button.append(element("span",label("Exporter","Export")));
        button.onclick=openDelivery;
        preview.after(button);
    }
    let release, pendingBuild;
    async function openDelivery() {
        const dialog=element("dialog");
        dialog.id="project-release";
        dialog.setAttribute("aria-labelledby","release-title");
        const title=element("h2",label("Export web","Web export"));
        title.id="release-title";
        const close=element("button",label("Fermer","Close"));
        close.onclick=()=>dialog.close();
        const header=element("header");
        header.append(title,close);
        const status=element("p",label("Lecture des modules…","Reading modules…"));
        status.setAttribute("role","status");
        const output=element("section");
        const submit=element("button",label("Créer le site","Build site"));
        submit.id="release-build";
        submit.disabled=true;
        const helper=element("p",label(
            "Studio compile les fichiers enregistrés dans un nouveau dossier dist/web-… du projet. Enregistre tes modifications avant de lancer l’export.",
            "Studio compiles saved files into a new dist/web-… folder in your project. Save changes before exporting."));
        dialog.append(header,helper,submit,status,output);
        dialog.onclose=()=>dialog.remove();
        document.body.append(dialog);
        dialog.showModal();
        function showRelease(data) {
            const path=element("code",data.folder);
            const link=element("a",label("Tester le site exporté","Test exported site"));
            link.href=data.url;
            link.target="_blank";
            link.rel="noopener";
            const checksum=element("details");
            checksum.append(element("summary","SHA-256"),element("code",data.sha256));
            output.replaceChildren(path,link,checksum);
            status.textContent=data.count+label(" fichiers · "," files · ")+Math.ceil(data.bytes/1024)+label(" Kio · Sur ce PC"," KiB · Local only");
        }
        async function build() {
            submit.disabled=true;
            status.textContent=label("Compilation de la version enregistrée…","Building saved version…");
            output.replaceChildren();
            try {
                pendingBuild??=request("/__project/delivery",{method:"POST",body:"{}"});
                release=await pendingBuild;
                showRelease(release);
            } catch (e) { status.textContent=e.message; }
            finally { pendingBuild=null; submit.disabled=false; }
        }
        try {
            const data=await request("/__project/delivery");
            if (!dialog.isConnected) return;
            const describe=m=>m.id+" · "+m.version+" · "+m.runtime;
            const section=element("section");
            section.append(element("h3",label("Module du projet","Project module")));
            if (data.module) {
                section.append(element("strong",describe(data.module)),element("code",data.module.modes.join(", ")));
            } else section.append(element("p",label("Aucun module déclaré","No declared module")));
            const catalog=element("details");
            const list=element("ul");
            for (const item of data.catalog) list.append(element("li",describe(item)));
            catalog.append(element("summary",label("Catalogue local","Local catalog")+" ("+data.catalog.length+")"),
                element("p",label("Ces modules restent en dehors de l’export.","These modules are excluded from the export.")),list);
            section.append(catalog);
            dialog.append(section);
            status.textContent=data.available?"":label("Ce projet ne déclare aucun fichier web.","No web files declared by this project.");
            submit.disabled=!data.available;
            submit.onclick=build;
            if (pendingBuild) await build();
            else if (release) showRelease(release);
        } catch(e) { status.textContent=e.message; }
    }
    function sync() {
        syncDelivery();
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
    new MutationObserver(sync).observe(document.documentElement,{subtree:true,childList:true,attributes:true,attributeFilter:["lang"]});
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
