// What a page of a lesson finds as window.lilyframe when the reader's own browser draws it: the same names and the same answers
// as in LilyFrame, for what the course uses, over a small folder that lives in the page. The dialogs are drawn in the page, where
// LilyFrame opens those of the system. window.js puts it in a page whose scripts speak of lilyframe or of localStorage.
export const STAND_IN = `{
const HOME = "/Users/you", text = new TextEncoder();
const french = /^fr/.test(document.documentElement.lang), say = (english, words) => (french ? words : english);
const files = new Map([["lily.txt", say("Five lily pads.\\nOne is yours.\\n", "Cinq nénuphars.\\nUn pour vous.\\n")]].map(([name, words]) => [HOME + "/PondNotes/" + name, text.encode(words)]));
const refuse = (name, words) => { throw Object.assign(new Error(words), { name }); };
const fs = {
home: () => HOME,
stat: (path) => (files.has(path) ? { size: files.get(path).length } : refuse("NotFoundError", "there is no file " + path)),
readFile: (path) => files.get(path) ?? refuse("NotFoundError", "there is no file " + path),
writeFile: (path, bytes) => { files.set(path, bytes); },
readdir: (folder) => [...files.keys()].filter((path) => path.startsWith(folder + "/")).map((path) => [path.slice(folder.length + 1), 1]),
mkdir: () => {},
delete: (path) => { files.delete(path); },
rename: (from, to) => { files.set(to, fs.readFile(from)); files.delete(from); },
copy: (from, to) => { files.set(to, fs.readFile(from)); },
};
const box = (title, inside) => new Promise((answer) => {
const dialog = document.createElement("dialog");
dialog.style.cssText = "width:min(340px,86vw);padding:18px 20px 20px;border:0;border-radius:12px;background:#fff;color:#1b2130;font:15px/1.5 system-ui,sans-serif;box-shadow:0 0 0 1px #0002,0 24px 60px #0006";
const head = document.createElement("p");
head.style.cssText = "margin:0 0 10px;font-weight:600";
head.textContent = title;
const button = (words, value, main) => { const one = document.createElement("button"); one.textContent = words; one.style.cssText = "display:block;width:100%;margin:6px 0 0;padding:8px 12px;border:0;border-radius:7px;text-align:left;font:inherit;cursor:pointer;" + (main ? "background:#2f8f4e;color:#fff" : "background:#eef3f0;color:#1b2130"); one.onclick = () => { dialog.close(); answer(typeof value === "function" ? value() : value); }; return one; };
dialog.append(head, ...inside(button));
dialog.addEventListener("cancel", () => answer(null));
dialog.addEventListener("close", () => dialog.remove());
document.body.append(dialog);
dialog.showModal();
});
const nameOf = (path) => path.split("/").pop();
const dialog = {
async showOpenDialog({ title = say("Open", "Ouvrir") } = {}) {
const path = await box(title, (button) => [...[...files.keys()].map((path) => button(nameOf(path), path)), button(say("Cancel", "Annuler"), null)]);
return { canceled: !path, filePaths: path ? [path] : [] };
},
async showSaveDialog({ title = say("Save", "Enregistrer"), defaultPath = "note.txt" } = {}) {
const path = await box(title, (button) => {
const field = document.createElement("input");
field.value = nameOf(defaultPath);
field.setAttribute("aria-label", say("Name", "Nom"));
field.style.cssText = "width:100%;box-sizing:border-box;padding:8px 10px;border:1px solid #b9c6c0;border-radius:7px;font:inherit";
return [field, button(say("Save", "Enregistrer"), () => HOME + "/PondNotes/" + (field.value || "note.txt"), true), button(say("Cancel", "Annuler"), null)];
});
return { canceled: !path, filePath: path ?? "" };
},
};
if (!window.lilyframe) Object.defineProperty(window, "lilyframe", { value: { fs, dialog } });
try { localStorage.length; } catch {
const kept = new Map();
Object.defineProperty(window, "localStorage", { value: { get length() { return kept.size; }, key: (at) => [...kept.keys()][at] ?? null, getItem: (name) => kept.get(String(name)) ?? null, setItem: (name, value) => { kept.set(String(name), String(value)); }, removeItem: (name) => { kept.delete(String(name)); }, clear: () => kept.clear() } });
}
}`;
