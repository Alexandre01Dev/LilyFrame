(() => {
    const match = /^#project=([\w-]{43})$/.exec(location.hash);
    if (match) {
        sessionStorage.setItem("lily-project",match[1]);
        history.replaceState(null,"","#/design");
    }
    const token = sessionStorage.getItem("lily-project");
    let info, pending;
    async function request(path, options = {}) {
        if (!/^\/__project\/(design|source|files)(\?|$)/.test(path)) throw Error("Unknown project operation");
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
        const name = document.querySelector("#project-name");
        if (name && info && name.textContent!==info.name) name.textContent=info.name;
        if (pending && document.querySelector("#project-code")) {
            const detail = pending;
            pending = null;
            setTimeout(()=>window.dispatchEvent(new CustomEvent("lily:code",{detail})),0);
        }
    }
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
