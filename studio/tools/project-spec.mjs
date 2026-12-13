import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import { existsSync } from "node:fs";
import { join } from "node:path";
import { fail } from "./project-source.mjs";

// Start an independent local Kassina session only when the user opens Spec.
export function projectSpec({root,core,site}) {
    if (![core,join(site,"embed.html"),join(root,"spec")].every(existsSync)) {
        fail(422,"Missing Kassina executable, site or project specification");
    }
    let child, ready;
    function stop(){
        const running = child;
        ready = child = undefined;
        if (running && running.exitCode===null) running.kill();
    }
    function start(){
        if (ready) return ready;
        ready = new Promise((ok,no)=>{
            const processHandle = spawn(core,["view",root,"--port","0","--no-window"],{
                env:{...process.env,FROGSPAWN_VIEW_DIST:site},windowsHide:true,
                stdio:["ignore","pipe","ignore"]
            });
            child = processHandle;
            const failure = () => {
                clearTimeout(deadline);
                if (processHandle===child) stop();
                no(Object.assign(Error("Could not open the project specification"),{status:503}));
            };
            const deadline = setTimeout(failure,15000);
            processHandle.once("error",failure);
            processHandle.once("exit",failure);
            createInterface({input:processHandle.stdout}).on("line",line=>{
                const match = line.match(/(http:\/\/127\.0\.0\.1:\d+)\/#token=([\w-]{43})$/);
                if (match && child===processHandle) {
                    clearTimeout(deadline);
                    ok({url:match[1]+"/embed.html#token="+match[2]});
                }
            });
        });
        return ready;
    }
    return {start,stop};
}
