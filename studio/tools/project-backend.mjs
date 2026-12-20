// The launcher explicitly opts in to a fixed list of sibling Flet sources.
// Never enumerate the repository or use a client-supplied path.
import {lstatSync,readFileSync,realpathSync} from "node:fs";
import {dirname,join,resolve} from "node:path";
import {createHash} from "node:crypto";
import {fail} from "./project-source.mjs";

export function backendSources(folder,manifest) {
    const project=realpathSync(folder);
    const root=dirname(project);
    function checked(file,limit) {
        let path=root;
        const parts=file.split("/");
        for(const [index,part] of parts.entries()) {
            path=join(path,part);
            const stat=lstatSync(path,{throwIfNoEntry:false});
            if(!stat || stat.isSymbolicLink() || (index<parts.length-1 ? !stat.isDirectory() :
                !stat.isFile() || stat.nlink!==1 || stat.size>limit)) fail(422,"Unavailable backend file");
        }
        if(realpathSync(path)!==path) fail(422,"Unexpected backend path");
        return path;
    }
    const expected=join(project,"design","backend.json");
    if(resolve(manifest)!==expected) fail(422,"Unexpected backend manifest");
    const config=checked(project.slice(root.length+1)+"/design/backend.json",32768);
    const files=JSON.parse(readFileSync(config,"utf8"));
    if(!Array.isArray(files)||files.length===0||files.length>64) fail(422,"Invalid backend file list");
    const catalog=files.map((item,index)=>{
        if(typeof item?.label!=="string" || !/^[\p{L}\p{N} ._-]{1,48}$/u.test(item.label) ||
           typeof item.file!=="string" || !/^(?:[\w-]+\/){1,6}[\w-]+\.fletx?$/.test(item.file)) fail(422,"Invalid backend entry");
        checked(item.file,1024*1024);
        return {id:String(index),label:item.label,file:item.file};
    });
    if(new Set(catalog.map(row=>row.file)).size!==catalog.length) fail(422,"Repeated backend entry");
    return id=>{
        if(id===null) return {files:catalog};
        const entry=catalog.find(row=>row.id===id);
        if(!entry) fail(404,"Unknown backend source");
        const text=readFileSync(checked(entry.file,1024*1024),"utf8");
        return {...entry,text,revision:createHash("sha256").update(text).digest("hex")};
    };
}
