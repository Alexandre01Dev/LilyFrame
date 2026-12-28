// Generate a Froglet entry, putting the exact allowlisted UTF-8 web assets in the native executable.
import { readFileSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
const [folder, output, portText, ...names] = process.argv.slice(2);
const port = Number(portText);
if (!Number.isInteger(port) || port < 0 || port > 65535) throw Error("Invalid listening port");
const types = { html: "text/html", js: "text/javascript", css: "text/css", svg: "image/svg+xml", json: "application/json" };
const quote = value => JSON.stringify(value).replaceAll("$", "\\$");
const lines = ["role server", "include lilyframe;", "import application.{application};", "const service = application();"];
for (const name of names) {
    const mime = types[name.split(".").at(-1)];
    if (!mime || basename(name) !== name || !/^[a-zA-Z0-9._-]+$/.test(name)) throw Error("Unsupported text asset " + name);
    const data = readFileSync(join(folder, name), "utf8");
    const route = name === "index.html" ? "/" : "/" + name;
    const chunks = data.match(/[\s\S]{1,4096}/gu) ?? [""];
    const value = chunks.map(quote).join(" + ");
    lines.push("asset(service, " + quote(route) + ", " + quote(mime + "; charset=utf-8") + ", " + value + ");");
}
lines.push("service.listen(" + port + ");", "service.origin = service.http.url;", "print(service.origin);");
writeFileSync(output, lines.join("\n") + "\n");
