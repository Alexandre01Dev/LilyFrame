// node --test studio/tools/lily-services.test.mjs : les services de boutique-demo pour de vrai (Docker requis).
// Démarrer, abîmer les données, « Remettre les données de test », vérifier qu'on retrouve le jeu de départ, arrêter.
import test from "node:test";
import assert from "node:assert/strict";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { Services, lireConnecteur, executer, nomConteneur } from "./lily-services.mjs";

const projet = path.join(path.dirname(fileURLToPath(import.meta.url)), "..", "exemples", "boutique-demo");
const docker = (await executer("docker", ["version", "--format", "{{.Server.Version}}"], { delai: 10000 })).code === 0;

test("lily.connector.toml : trois services locaux", () => {
    const s = lireConnecteur(`[local.postgres]\nimage = "postgres:16"\nport = "55432:5432"\nenv = ["A=b", "C=d"]\n[remote]\nurl = "x"\n[local.mail]\nimage = "m"\nport = ["1:2", "3:4"]\n`);
    assert.deepEqual(s.map((x) => x.nom), ["postgres", "mail"]);
    assert.deepEqual(s[0].env, ["A=b", "C=d"]);
    assert.deepEqual(s[1].port, ["1:2", "3:4"]);
});

test("Remettre les données de test rend le jeu de départ", { skip: !docker && "Docker ne répond pas" , timeout: 900000 }, async () => {
    const journal = [];
    const sv = new Services("docker", (t, s) => journal.push(`${s || "i"} ${t}`));
    try {
        await sv.demarrer(projet);
        const etat = await sv.etat(projet);
        assert.deepEqual(etat.map((e) => e.etat), ["marche", "marche", "marche"], journal.join("\n"));
        const pg = nomConteneur("boutique-demo", { nom: "postgres" });
        const compter = async () => Number((await executer("docker", ["exec", pg, "psql", "-U", "postgres", "-tA", "-c", "select count(*) from commandes"])).sortie.trim());
        assert.equal(await compter(), 120);
        await executer("docker", ["exec", pg, "psql", "-U", "postgres", "-c", "delete from commandes where numero < 10450"]);
        assert.equal(await compter(), 71);
        const r = await sv.remettre(projet);
        assert.equal(r.find((x) => x.nom === "postgres").compte, 120);
        assert.equal(await compter(), 120);
        assert.equal(r.find((x) => x.nom === "redis").compte, 3);
        assert.ok(r.find((x) => x.nom === "mail").ok);
    } finally {
        await sv.arreter(projet);
    }
    const apres = await sv.etat(projet);
    assert.deepEqual(apres.map((e) => e.etat), ["arrete", "arrete", "arrete"]);
});
