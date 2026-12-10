// Le rechargement à chaud à travers le lanceur, pour de vrai (Froglet 1f962f20 et après, Docs/froglet/web.md
// « Hot reload ») : l'app tourne dans Edge, on enregistre un fichier de src, la page prend la nouvelle version.
// - un champ ajouté : état conservé (la recherche tapée reste) ;
// - un type changé : état réinitialisé, avec la raison ;
// - une erreur de compilation : les diagnostics, l'app garde sa version ;
// - un module qui lève au chargement : reloadFailed, l'ancien module continue.
// Le projet est une copie de boutique-demo dans un dossier temporaire. FROG (un frog 1f962f20 avec MOSS),
// FROGLET_EVAL (froglet-eval construit avec HotReload=true) et playwright-core (NODE_PATH) sont nécessaires.
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import net from "node:net";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const ici = path.dirname(fileURLToPath(import.meta.url));
const { FROG, FROGLET_EVAL } = process.env;
let chromium = null;
try { ({ chromium } = createRequire(import.meta.url)("playwright-core")); } catch {}
const manque = !FROG ? "FROG n'est pas posé" : !FROGLET_EVAL ? "FROGLET_EVAL n'est pas posé" : !chromium ? "playwright-core introuvable" : false;

function portLibre() {
    return new Promise((ok, ko) => {
        const s = net.createServer();
        s.once("error", ko);
        s.listen(0, "127.0.0.1", () => { const p = s.address().port; s.close(() => ok(p)); });
    });
}

let PORT = 0, client = "";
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

test("rechargement à chaud : conservé, réinitialisé, erreur de compilation, reloadFailed", { skip: manque, timeout: 300000 }, async () => {
    const projet = fs.mkdtempSync(path.join(os.tmpdir(), "lily-chaud-"));
    fs.cpSync(path.join(ici, "..", "exemples", "boutique-demo"), projet, { recursive: true, filter: (f) => !/glfw_debug\.log$/.test(f) });
    const source = path.join(projet, "src", "boutique.fletx");
    const origine = fs.readFileSync(source, "utf8");
    PORT = await portLibre();
    const portApp = await portLibre();
    const lanceur = spawn(process.execPath, [path.join(ici, "lily-run.mjs"), "--frog", FROG, "--eval-hote", FROGLET_EVAL,
        "--projet", projet, "--port", String(PORT), "--port-app", String(portApp)], { cwd: path.join(ici, ".."), windowsHide: true });
    const navigateur = await chromium.launch({ channel: "msedge" });
    try {
        await new Promise((ok) => lanceur.stdout.once("data", ok));
        const vus = [];
        await message({ op: "etat" });
        for (const e of await message({ op: "lancer", cible: "web" })) { vus.push(e); }
        await attendre(vus, (e) => e.t === "log" && /Console Froglet prête/.test(e.texte), 150000);
        const page = await navigateur.newPage();
        await page.goto(`http://127.0.0.1:${portApp}/`, { waitUntil: "load" });
        await page.locator("#recherche").waitFor();
        await page.fill("#recherche", "Léa");
        await page.waitForFunction(() => document.querySelectorAll("[id^=commande-]").length === 1);

        /// Enregistrer une version de boutique.fletx, puis la notice de rechargement qui suit.
        const enregistrer = async (texte) => {
            const deja = vus.length;
            fs.writeFileSync(source, texte);
            return attendre(vus, (e) => e.t === "rechargement" && e.etat !== "encours" && vus.indexOf(e) >= deja);
        };
        const store = "    recherche: String = \"\"\n}";

        // 1. Un champ ajouté : l'état est conservé.
        const v1 = origine.replace(store, "    recherche: String = \"\"\n    ajout: Int = 7\n}")
            .replace("<h1 class={b.titre} id=\"titre\">Commandes</h1>", "<h1 class={b.titre} id=\"titre\">Commandes · v2</h1>");
        assert.notEqual(v1, origine, "le store de boutique.fletx a changé : le test ne sait plus où ajouter");
        const conserve = await enregistrer(v1);
        assert.equal(conserve.etat, "conserve", JSON.stringify(conserve));
        await page.waitForFunction(() => document.getElementById("titre").textContent.includes("v2"));
        assert.equal(await page.inputValue("#recherche"), "Léa", "la recherche (un champ de store) est gardée");
        assert.equal(await page.locator("[id^=commande-]").count(), 1);

        // 2. Un type changé : réinitialisé, avec la raison.
        const v2 = v1.replace("    ajout: Int = 7", "    ajout: String = \"sept\"");
        const reinit = await enregistrer(v2);
        assert.equal(reinit.etat, "reinitialise", JSON.stringify(reinit));
        assert.match(reinit.raison, /ajout/);
        assert.match(reinit.raison, /type/);
        assert.equal(await page.inputValue("#recherche"), "Léa", "les autres champs restent");

        // 3. Une erreur de compilation : diagnostics, l'app garde sa version.
        const erreur = await enregistrer(v2.replace("    ajout: String = \"sept\"", "    ajout: String = "));
        assert.equal(erreur.etat, "erreur", JSON.stringify(erreur));
        assert.ok(erreur.raison.length > 0 && erreur.ligne > 0, JSON.stringify(erreur));
        assert.match(erreur.fichier, /boutique\.fletx$/);
        assert.equal(await page.inputValue("#recherche"), "Léa");
        assert.match(await page.textContent("#titre"), /v2/, "la page n'a pas bougé");

        // 4. Un module qui lève au chargement : reloadFailed, l'ancien continue.
        const casse = v2.replace("store {", "var casse: Int = [1, 2][5];\n\nstore {");
        const echec = await enregistrer(casse.replace("Commandes · v2", "Commandes · v3"));
        assert.equal(echec.etat, "echec", JSON.stringify(echec));
        assert.ok(echec.raison.length > 0, JSON.stringify(echec));
        assert.match(await page.textContent("#titre"), /v2/, "l'ancien module garde la page");
        await page.fill("#recherche", "Hugo");
        await page.waitForFunction(() => document.querySelectorAll("[id^=commande-]").length === 1);

        // Et une version saine repasse.
        const retour = await enregistrer(v2.replace("Commandes · v2", "Commandes · v4"));
        assert.ok(["conserve", "reinitialise"].includes(retour.etat), JSON.stringify(retour));
        await page.waitForFunction(() => document.getElementById("titre").textContent.includes("v4"));
        assert.equal(await page.inputValue("#recherche"), "Hugo");
        const journal = vus.filter((e) => e.t === "log").map((e) => e.texte).join("\n");
        assert.match(journal, /état conservé/);
        assert.match(journal, /état réinitialisé/);
    } finally {
        await navigateur.close();
        lanceur.kill();
        await new Promise((r) => setTimeout(r, 500));
        fs.rmSync(projet, { recursive: true, force: true });
    }
});
