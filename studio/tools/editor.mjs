// Opens a LilyFrame project in the editor:  node studio/tools/editor.mjs <project folder> [options]
//
//   --frog <path>        the Froglet compiler (else LILY_FROG, else `frog` of the PATH)
//   --froglight <path>   LilyFrame's engine, for the native pictures (else LILY_FROGLIGHT, else the repository's build)
//   --port <n>           a fixed port instead of a free one
//   --no-open            print the address and leave the browser alone
//
// The address holds a token: it opens the project for whoever has it, on this computer only, until the editor is closed.

import { spawn } from "node:child_process";
import { parseArgs } from "node:util";
import { launch } from "./editor/server.mjs";

const { values, positionals } = parseArgs({
    allowPositionals: true,
    options: { frog: { type: "string" }, froglight: { type: "string" }, port: { type: "string" }, "no-open": { type: "boolean" } },
});
if (positionals.length !== 1) {
    console.error("Usage: node studio/tools/editor.mjs <project folder> [--frog <path>] [--froglight <path>] [--port <n>] [--no-open]");
    process.exit(2);
}
try {
    const session = await launch({ folder: positionals[0], frog: values.frog, engine: values.froglight, port: Number(values.port) || 0 });
    console.log(`${session.version}\n${session.url}`);
    if (!values["no-open"]) {
        const [program, ...args] = process.platform === "darwin" ? ["open"] : process.platform === "win32" ? ["rundll32", "url.dll,FileProtocolHandler"] : ["xdg-open"];
        spawn(program, [...args, session.url], { stdio: "ignore", detached: true }).on("error", () => {}).unref();
    }
    const close = async () => { await session.close(); process.exit(0); };
    process.once("SIGINT", close);
    process.once("SIGTERM", close);
} catch (e) {
    console.error(e.status ? `${e.code}${e.detail ? `\n${e.detail}` : ""}` : e);
    process.exit(1);
}
