// Connected projects have their own sources, separate from the sample connector editor.
(()=>{
    "use strict";
    const path="/__project/backend";
    const language=()=>document.documentElement.lang==="fr";
    const t=(fr,en)=>language()?fr:en;
    const element=(tag,text)=>{
        const node=document.createElement(tag);
        if(text) node.textContent=text;
        return node;
    };
    let slot,selected="0",generation=0,locale;
    const queries=new Map();
    async function mount(root) {
        const heading=element("h2",t("Sources du serveur","Server sources"));
        const list=element("nav");
        list.setAttribute("aria-label",heading.textContent);
        const info=element("p",t("Lecture seule","Read only"));
        const left=element("div");
        left.append(heading,info,list);
        const main=element("article"),toolbar=element("header"),file=element("strong");
        const search=element("input"),reload=element("button",t("Actualiser","Refresh"));
        search.type="search";
        search.placeholder=t("Rechercher dans le fichier","Find in file");
        search.setAttribute("aria-label",search.placeholder);
        const stats=element("span");
        stats.setAttribute("role","status");
        const area=element("pre");
        area.tabIndex=0;
        toolbar.append(file,search,reload);
        main.append(toolbar,area,stats);
        root.replaceChildren(left,main);
        let documentLines=[],matches=[],cursor=-1;
        function select(index){
            matches[cursor]?.removeAttribute("data-hit");
            cursor=index;
            const row=matches[index];
            if(row) {
                row.dataset.hit="true";
                area.scrollTop=Math.max(0,row.offsetTop-area.clientHeight/3);
            }
            stats.textContent=search.value ? (index+1)+" / "+matches.length+t(" résultats"," results") :
                documentLines.length+t(" lignes"," lines");
        }
        function filter(){
            queries.set(selected,search.value);
            const query=search.value.toLowerCase();
            matches[cursor]?.removeAttribute("data-hit");
            matches=query?documentLines.filter(n=>n.textContent.toLowerCase().includes(query)):[];
            select(matches.length?0:-1);
        }
        search.oninput=filter;
        search.onkeydown=e=>{
            if(e.key==="Enter" && matches.length) select((cursor+(e.shiftKey?-1:1)+matches.length)%matches.length);
            if(e.key==="Escape") { search.value=""; filter(); }
        };
        async function open(id){
            const ticket=++generation;
            selected=id;
            search.value=queries.get(id)||"";
            for(const button of list.children) button.setAttribute("aria-current",button.dataset.id===id?"page":"false");
            file.textContent=list.querySelector('[aria-current="page"]')?.title || "";
            area.replaceChildren();
            documentLines=[];
            matches=[];
            stats.textContent=t("Lecture…","Reading…");
            search.disabled=true;
            try {
                const data=await window.lilyProject.request(path+"?id="+encodeURIComponent(id));
                if(ticket!==generation || !root.isConnected) return;
                area.setAttribute("aria-label",data.file);
                const frag=document.createDocumentFragment();
                documentLines=data.text.split(/\r?\n/).map((text,index)=>{
                    const line=element("span",text+"\n");
                    line.dataset.line=String(index+1);
                    if(/^\s*\/\//.test(text)) line.className="server-note";
                    if(/^(?:export )?(?:fun|record|class|enum) /.test(text)) line.className="server-declaration";
                    frag.append(line);
                    return line;
                });
                area.append(frag);
                area.scrollTop=area.scrollLeft=0;
                search.disabled=false;
                filter();
            } catch(error) {
                if(ticket===generation) stats.textContent=error.message;
            }
        }
        reload.onclick=()=>mount(root);
        try {
            const {files}=await window.lilyProject.request(path);
            if(root.firstChild!==left || !root.isConnected) return;
            for(const item of files) {
                const button=element("button",item.label);
                button.title=item.file;
                button.dataset.id=item.id;
                button.onclick=()=>open(item.id);
                list.append(button);
            }
            reload.onclick=()=>open(selected);
            open(selected);
        } catch(error) { stats.textContent=error.message; }
    }
    function sync(){
        const current=document.getElementById("project-backend");
        if(current!==slot || locale!==language()){
            generation++;
            slot=current;
            locale=language();
            if(slot) mount(slot);
        }
    }
    new MutationObserver(sync).observe(document.documentElement,{subtree:true,childList:true,attributes:true,attributeFilter:["lang"]});
    sync();
})();
