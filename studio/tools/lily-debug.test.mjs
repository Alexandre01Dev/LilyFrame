// Les conditions de point d'arrêt à travers le lanceur, avec un vrai `frog debug` (Froglet 0970522f et après) :
// une condition sur un paramètre `ref` arrête au bon tour, une condition invalide est refusée à la pose avec sa
// raison, une condition qui ne s'évalue pas pendant l'exécution n'arrête pas et revient en « important ».
// FROG doit pointer vers ce frog ; sans lui, le test est sauté (il ne prouverait rien).
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import path from "node:path";
import net from "node:net";
import { fileURLToPath } from "node:url";

const ici = path.dirname(fileURLToPath(import.meta.url));
const FROG = process.env.FROG;
let PORT = 0, PORT_APP = 0;
/// Un port libre de 127.0.0.1 : d'autres serveurs de ce poste tiennent déjà des ports fixes (8794, 8795…).
function portLibre() {
    return new Promise((ok, ko) => {
        const s = net.createServer();
        s.once("error", ko);
        s.listen(0, "127.0.0.1", () => { const p = s.address().port; s.close(() => ok(p)); });
    });
}


let client = "";
async function message(ordre) {
    const r = await fetch(`http://127.0.0.1:${PORT}/message`, {
        method: "POST",
        headers: { "content-type": "application/json", origin: "http://127.0.0.1:8766" },
        body: JSON.stringify({ channel: "run", payload: JSON.stringify(client ? { client, ...ordre } : ordre) }),
    });
    const vus = (await r.json()).map(([, e]) => JSON.parse(e));
    // Le lanceur donne un numéro de lecteur à la première réponse : on le renvoie, comme la page du Studio.
    const ok = vus.find((e) => e.t === "ok" && e.client);
    if (!client && ok) { client = ok.client; }
    return vus;
}

async function attendre(vus, pred, ms = 60000) {
    const fin = Date.now() + ms;
    while (Date.now() < fin) {
        for (const e of await message({ op: "rien" })) { vus.push(e); }
        const x = vus.find(pred);
        if (x) { return x; }
        await new Promise((r) => setTimeout(r, 150));
    }
    throw new Error("attendu, pas vu : " + pred.toString() + "\n" + JSON.stringify(vus.slice(-8)));
}

test("conditions de point d'arrêt : ref, refus, important", { skip: !FROG && "FROG n'est pas posé" }, async () => {
    PORT = await portLibre();
    PORT_APP = await portLibre();
    const lanceur = spawn(process.execPath, [path.join(ici, "lily-run.mjs"), "--frog", FROG, "--port", String(PORT), "--port-app", String(PORT_APP)],
        { cwd: path.join(ici, ".."), windowsHide: true });
    try {
        await new Promise((ok) => lanceur.stdout.once("data", ok));
        const vus = [];
        await message({ op: "etat" });
        for (const e of await message({
            op: "deboguer",
            arrets: [
                { file: "src/export_cli.flet", line: 14, condition: "t.montant > 300.0 && t.n < 5" },
                { file: "src/export_cli.flet", line: 15, condition: "t.montant >" },
                { file: "src/export_cli.flet", line: 24, condition: "t.absent > 1.0" },
            ],
        })) { vus.push(e); }
        const poses = await attendre(vus, (e) => e.t === "arrets");
        assert.deepEqual(poses.poses.map((p) => p.ok), [true, false, true], JSON.stringify(poses));
        assert.match(poses.poses[1].message, /condition/i);

        // Le premier arrêt : dans cumuler, quand le cumul lu à travers `ref t` dépasse 300 (5e commande : 321,4).
        const pause = await attendre(vus, (e) => e.t === "pause");
        assert.equal(pause.line, 14);
        assert.equal(pause.file, "src/export_cli.flet");
        const t = pause.valeurs.find((v) => v.nom === "t");
        assert.match(t.valeur, /montant: 321.4/, JSON.stringify(pause.valeurs));
        assert.match(t.valeur, /n: 4/);
        // La console évalue dans le cadre de la pause, à travers le ref.
        for (const e of await message({ op: "eval", expr: "t.montant", pause: true })) { vus.push(e); }
        await attendre(vus, (e) => e.t === "log" && e.sorte === "r" && /321.4/.test(e.texte));

        await message({ op: "continuer", thread: pause.thread });
        // La condition du point de la ligne 24 ne s'évalue pas : le programme va au bout, le point est marqué
        // non vérifié avec sa raison, et le débogueur l'a dit en « important » (la Console le montre en avertissement).
        const change = await attendre(vus, (e) => e.t === "arret-change" && !e.ok);
        assert.equal(change.file, "src/export_cli.flet");
        assert.equal(change.line, 24);
        await attendre(vus, (e) => e.t === "debug-fin");
        assert.equal(vus.filter((e) => e.t === "pause").length, 1, "un seul arrêt : la condition n'est vraie qu'au 5e tour");
        const important = vus.filter((e) => e.t === "log" && e.sorte === "w" && e.source === "frog debug").map((e) => e.texte).join("\n");
        assert.match(important, /t\.absent > 1\.0/);
        assert.match(important, /could not be evaluated|invalid/);
        assert.ok(vus.some((e) => e.t === "log" && /Cumul : 6 commandes/.test(e.texte)), "le programme est allé au bout");
    } finally {
        lanceur.kill();
    }
});
