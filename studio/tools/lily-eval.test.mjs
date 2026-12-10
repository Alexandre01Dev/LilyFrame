// La Console Froglet à travers le lanceur, pour de vrai (Froglet 36a89f1e et après, Docs/froglet/web.md « Dev eval ») :
// - web : build --dev, l'hôte tools/froglet-eval, l'agent froglet.eval de la page ouverte dans Edge ;
// - frog debug : evaluate dans une pause.
// Succès, erreur de compilation (sa position), erreur d'exécution (« position inconnue » en web), valeur tronquée,
// portée d'un module, refus d'un appel par le débogueur.
// FROG (un frog avec MOSS), FROGLET_EVAL (froglet-eval.dll) et playwright-core (NODE_PATH) sont nécessaires ; sans
// eux le test est sauté.
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import path from "node:path";
import net from "node:net";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const ici = path.dirname(fileURLToPath(import.meta.url));
const { FROG, FROGLET_EVAL } = process.env;
let chromium = null;
try { ({ chromium } = createRequire(import.meta.url)("playwright-core")); } catch {}
let PORT = 0, PORT_APP = 0;
/// Un port libre de 127.0.0.1 : d'autres serveurs de ce poste tiennent déjà des ports fixes (8794, 8795…).
function portLibre() {
    return new Promise((ok, ko) => {
        const s = net.createServer();
        s.once("error", ko);
        s.listen(0, "127.0.0.1", () => { const p = s.address().port; s.close(() => ok(p)); });
    });
}

const manque = !FROG ? "FROG n'est pas posé" : !FROGLET_EVAL ? "FROGLET_EVAL n'est pas posé" : !chromium ? "playwright-core introuvable" : false;

let client = "";
async function message(ordre) {
    const r = await fetch(`http://127.0.0.1:${PORT}/message`, {
        method: "POST",
        headers: { "content-type": "application/json", origin: "http://127.0.0.1:8766" },
        body: JSON.stringify({ channel: "run", payload: JSON.stringify(client ? { client, ...ordre } : ordre) }),
    });
    const vus = (await r.json()).map(([, e]) => JSON.parse(e));
    const ok = vus.find((e) => e.t === "ok" && e.client);
    if (!client && ok) { client = ok.client; }
    return vus;
}

async function attendre(vus, pred, ms = 90000) {
    const fin = Date.now() + ms;
    while (Date.now() < fin) {
        for (const e of await message({ op: "rien" })) { vus.push(e); }
        const x = vus.find(pred);
        if (x) { return x; }
        await new Promise((r) => setTimeout(r, 150));
    }
    throw new Error("attendu, pas vu : " + pred.toString() + "\n" + JSON.stringify(vus.slice(-10)));
}

/// Une évaluation : l'ordre de la Console, puis sa réponse (l'événement eval de cette expression).
async function evaluer(vus, expr, autres = {}) {
    const deja = vus.length;
    for (const e of await message({ op: "eval", expr, ...autres })) { vus.push(e); }
    return attendre(vus, (e) => e.t === "eval" && e.expr === expr && vus.indexOf(e) >= deja, 20000);
}

test("Console Froglet : web et frog debug", { skip: manque, timeout: 240000 }, async () => {
    PORT = await portLibre();
    PORT_APP = await portLibre();
    const lanceur = spawn(process.execPath, [path.join(ici, "lily-run.mjs"), "--frog", FROG, "--eval-hote", FROGLET_EVAL,
        "--port", String(PORT), "--port-app", String(PORT_APP)], { cwd: path.join(ici, ".."), windowsHide: true });
    const navigateur = await chromium.launch({ channel: "msedge" });
    try {
        await new Promise((ok) => lanceur.stdout.once("data", ok));
        const vus = [];
        await message({ op: "etat" });
        for (const e of await message({ op: "lancer", cible: "web" })) { vus.push(e); }
        await attendre(vus, (e) => e.t === "log" && /Console Froglet prête/.test(e.texte), 150000);
        const portees = await attendre(vus, (e) => e.t === "portees");
        assert.ok(portees.liste.includes("global") && portees.liste.includes("boutique"), JSON.stringify(portees.liste));
        const page = await navigateur.newPage();
        await page.goto(`http://127.0.0.1:${PORT_APP}/`, { waitUntil: "load" });
        await page.locator("text=Commandes").first().waitFor();

        // Web
        const somme = await evaluer(vus, "1 + 2");
        assert.equal(somme.ok, true, JSON.stringify(somme));
        assert.equal(somme.value, "3");
        assert.equal(somme.type, "Int");
        assert.equal(somme.chemin, "web");
        assert.equal(typeof somme.ms, "number");
        const store = await evaluer(vus, "occupe()", { portee: "boutique" });
        assert.equal(store.ok, true, JSON.stringify(store));
        assert.equal(store.value, "false");
        const liste = await evaluer(vus, "semaine()");
        assert.match(liste.value, /Commande\(numero: 10482, client: "Léa Martin"/);
        const longue = await evaluer(vus, "[" + Array.from({ length: 30 }, (_, i) => i + 1).join(", ") + "]");
        assert.match(longue.value, /… \(\+10\)/, longue.value);
        const compil = await evaluer(vus, "1 +");
        assert.equal(compil.ok, false);
        assert.equal(compil.position, "ligne 1, colonne 4");
        const execution = await evaluer(vus, "[1, 2, 3][9]");
        assert.equal(execution.ok, false);
        assert.match(execution.message, /FLET2501/);
        assert.equal(execution.position, "position inconnue");
        const ligne = vus.find((e) => e.t === "log" && e.sorte === "r" && e.texte === "3");
        assert.ok(ligne && /web · Int/.test(ligne.source), "la Console montre la valeur, son chemin et son type");

        // frog debug
        for (const e of await message({ op: "deboguer", arrets: [{ file: "src/export_cli.flet", line: 14, condition: "t.n == 2" }] })) { vus.push(e); }
        const pause = await attendre(vus, (e) => e.t === "pause");
        assert.equal(pause.line, 14);
        const lu = await evaluer(vus, "t.montant + 1.0", { pause: true });
        assert.equal(lu.ok, true, JSON.stringify(lu));
        assert.equal(lu.chemin, "frog debug");
        assert.equal(lu.value, "214.5"); // 84 + 129,5 (les deux premières commandes), plus 1
        const mal = await evaluer(vus, "t.montant >", { pause: true });
        assert.equal(mal.ok, false);
        assert.equal(mal.position, "ligne 1, colonne 12");
        const appel = await evaluer(vus, "cumuler(ref t, c)", { pause: true });
        assert.equal(appel.ok, false);
        assert.match(appel.message, /Calls are not allowed/);
        await attendre(vus, (e) => e.t === "log" && /n'évalue pas encore les appels/.test(e.texte), 5000);
        await message({ op: "arreter-debug" });
    } finally {
        await navigateur.close();
        lanceur.kill();
    }
});
