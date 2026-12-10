// lily-services : les services « Sur ce PC » d'un projet, de vrais conteneurs Docker (ou Podman).
//
// Le projet les déclare dans lily.connector.toml, une section [local.<nom>] par service :
//
//   [local.postgres]
//   image = "postgres:16"
//   port = "55432:5432"                     # port du PC : port du conteneur, publiés sur 127.0.0.1 seulement
//   env = ["POSTGRES_HOST_AUTH_METHOD=trust"]
//   donnees = "donnees/commandes.sql"       # le jeu de test, rejoué par « Remettre les données de test »
//   compte = "select count(*) from commandes"   # ce que la remise vérifie (Postgres)
//
// Sortes reconnues par l'image : postgres (psql), redis (redis-cli, donnees = commandes Redis, une par ligne),
// mailpit (API HTTP : la boîte est vidée). Aucun secret dans ce fichier : les services locaux n'en ont pas besoin.
// Les conteneurs s'appellent lily-<projet>-<nom> et sont lancés avec --rm : arrêtés, ils disparaissent.

import fs from "node:fs";
import path from "node:path";
import http from "node:http";
import { spawn } from "node:child_process";

/// Lit les sections [local.<nom>] : chaînes, nombres, booléens et listes de chaînes. Le reste est ignoré.
export function lireConnecteur(texte) {
    const services = [];
    let courant = null;
    for (const brut of texte.split(/\r?\n/)) {
        const l = brut.replace(/^\s+|\s+$/g, "");
        if (l === "" || l.startsWith("#")) { continue; }
        const sec = /^\[([^\]]+)\]$/.exec(l);
        if (sec) {
            const nom = sec[1].trim();
            courant = nom.startsWith("local.") ? { nom: nom.slice(6) } : null;
            if (courant) { services.push(courant); }
            continue;
        }
        const kv = /^([A-Za-z_][\w-]*)\s*=\s*(.+?)\s*(#.*)?$/.exec(l);
        if (!kv || !courant) { continue; }
        courant[kv[1]] = valeur(kv[2]);
    }
    return services.filter((s) => typeof s.image === "string" && s.image !== "");
}

function valeur(v) {
    if (v.startsWith("[")) {
        return [...v.matchAll(/"((?:[^"\\]|\\.)*)"/g)].map((m) => m[1]);
    }
    if (v.startsWith("\"")) { return v.slice(1, v.lastIndexOf("\"")); }
    if (v === "true" || v === "false") { return v === "true"; }
    const n = Number(v);
    return Number.isNaN(n) ? v : n;
}

/// La sorte d'un service, d'après son image.
export function sorte(s) {
    const i = s.image.toLowerCase();
    if (i.includes("postgres")) { return "postgres"; }
    if (i.includes("redis")) { return "redis"; }
    if (i.includes("mailpit")) { return "mailpit"; }
    return "autre";
}

export function nomConteneur(projet, s) {
    return `lily-${projet}-${s.nom}`.toLowerCase().replace(/[^a-z0-9_.-]/g, "-");
}

/// Lance une commande, rend { code, sortie, erreur } ; `entree` est écrite sur stdin.
export function executer(cmd, argv, { entree = null, delai = 120000 } = {}) {
    return new Promise((ok) => {
        const p = spawn(cmd, argv, { windowsHide: true });
        let sortie = "";
        let erreur = "";
        const minuteur = setTimeout(() => { try { p.kill(); } catch {} }, delai);
        p.stdout.on("data", (b) => { sortie += b; });
        p.stderr.on("data", (b) => { erreur += b; });
        p.on("error", (e) => { clearTimeout(minuteur); ok({ code: -1, sortie, erreur: String(e.message) }); });
        p.on("close", (code) => { clearTimeout(minuteur); ok({ code, sortie, erreur }); });
        if (entree !== null) { p.stdin.end(entree); } else { p.stdin.end(); }
    });
}

export class Services {
    constructor(moteur, journal) {
        this.moteur = moteur;   // "docker" ou "podman"
        this.journal = journal; // (texte, sorte, source)
        this.occupe = false;
    }

    declares(dossier) {
        const f = path.join(dossier, "lily.connector.toml");
        if (!fs.existsSync(f)) { return []; }
        return lireConnecteur(fs.readFileSync(f, "utf8"));
    }

    /// L'état de chaque service déclaré : { nom, image, port, sorte, etat: "marche" | "arrete" }.
    async etat(dossier) {
        const projet = path.basename(dossier);
        const declares = this.declares(dossier);
        if (declares.length === 0 || !this.moteur) { return declares.map((s) => this.fiche(s, "arrete")); }
        const r = await executer(this.moteur, ["ps", "--filter", `name=lily-${projet.toLowerCase()}-`, "--format", "{{.Names}}"], { delai: 15000 });
        const vivants = new Set(r.sortie.split(/\r?\n/).map((l) => l.trim()).filter(Boolean));
        return declares.map((s) => this.fiche(s, vivants.has(nomConteneur(projet, s)) ? "marche" : "arrete"));
    }

    fiche(s, etat) {
        return { nom: s.nom, image: s.image, port: String(s.port || ""), sorte: sorte(s), etat };
    }

    async demarrer(dossier) {
        const projet = path.basename(dossier);
        for (const s of this.declares(dossier)) {
            const nom = nomConteneur(projet, s);
            const deja = await executer(this.moteur, ["ps", "-q", "--filter", `name=^${nom}$`], { delai: 15000 });
            if (deja.sortie.trim() !== "") {
                this.journal(`${s.nom} tourne déjà (${nom})`, "", this.moteur);
                continue;
            }
            const image = await executer(this.moteur, ["image", "inspect", s.image], { delai: 15000 });
            if (image.code !== 0) {
                this.journal(`${this.moteur} pull ${s.image} : l'image n'est pas sur ce PC, je la télécharge`, "w", this.moteur);
                const pull = await executer(this.moteur, ["pull", s.image], { delai: 600000 });
                if (pull.code !== 0) {
                    this.journal(`${s.image} ne se télécharge pas : ${ligneErreur(pull.erreur)}`, "e", this.moteur);
                    continue;
                }
            }
            const argv = ["run", "-d", "--rm", "--name", nom, "--label", `lily.projet=${projet}`];
            for (const p of [].concat(s.port || [])) {
                argv.push("-p", `127.0.0.1:${p}`);
            }
            for (const e of [].concat(s.env || [])) {
                argv.push("-e", e);
            }
            argv.push(s.image);
            const r = await executer(this.moteur, argv, { delai: 60000 });
            if (r.code !== 0) {
                this.journal(`${s.nom} ne démarre pas : ${ligneErreur(r.erreur)}`, "e", this.moteur);
                continue;
            }
            this.journal(`${s.nom} démarré : ${s.image}, 127.0.0.1:${String(s.port || "").split(":")[0]} (conteneur ${r.sortie.trim().slice(0, 12)})`, "", this.moteur);
            await this.pret(projet, s);
            if (s.donnees) {
                await this.remettreUn(dossier, s);
            }
        }
    }

    async arreter(dossier) {
        const projet = path.basename(dossier);
        for (const s of this.declares(dossier)) {
            const nom = nomConteneur(projet, s);
            const r = await executer(this.moteur, ["stop", "-t", "2", nom], { delai: 30000 });
            if (r.code === 0) {
                this.journal(`${s.nom} arrêté (${nom})`, "", this.moteur);
            }
        }
    }

    /// Attend que le service réponde (Postgres : pg_isready ; Redis : PING ; Mailpit : son API).
    async pret(projet, s) {
        const nom = nomConteneur(projet, s);
        const so = sorte(s);
        for (let i = 0; i < 60; i++) {
            let ok = true;
            if (so === "postgres") {
                ok = (await executer(this.moteur, ["exec", nom, "pg_isready", "-U", "postgres"], { delai: 5000 })).code === 0;
            } else if (so === "redis") {
                ok = /PONG/.test((await executer(this.moteur, ["exec", nom, "redis-cli", "ping"], { delai: 5000 })).sortie);
            } else if (so === "mailpit") {
                ok = (await requete("GET", portHote(s, 8025), "/api/v1/messages")).code === 200;
            }
            if (ok) { return true; }
            await new Promise((r) => setTimeout(r, 500));
        }
        this.journal(`${s.nom} ne répond pas après 30 s`, "e", this.moteur);
        return false;
    }

    /// « Remettre les données de test » : chaque service revient à son jeu de départ.
    async remettre(dossier) {
        const resultats = [];
        for (const s of this.declares(dossier)) {
            resultats.push(await this.remettreUn(dossier, s));
        }
        return resultats;
    }

    async remettreUn(dossier, s) {
        const projet = path.basename(dossier);
        const nom = nomConteneur(projet, s);
        const so = sorte(s);
        const fichier = s.donnees ? path.join(dossier, s.donnees) : "";
        const jeu = fichier && fs.existsSync(fichier) ? fs.readFileSync(fichier, "utf8") : "";
        if (so === "postgres") {
            const r = await executer(this.moteur, ["exec", "-i", nom, "psql", "-U", "postgres", "-v", "ON_ERROR_STOP=1", "-q"], { entree: jeu, delai: 60000 });
            if (r.code !== 0) {
                this.journal(`${s.nom} : le jeu de test échoue : ${ligneErreur(r.erreur)}`, "e", "postgres");
                return { nom: s.nom, ok: false, compte: -1 };
            }
            let compte = -1;
            if (s.compte) {
                const c = await executer(this.moteur, ["exec", nom, "psql", "-U", "postgres", "-tA", "-c", s.compte], { delai: 15000 });
                compte = Number(c.sortie.trim());
            }
            this.journal(`${s.nom} remis à son jeu de test${compte >= 0 ? ` : ${compte} lignes` : ""}`, "", "postgres");
            return { nom: s.nom, ok: true, compte };
        }
        if (so === "redis") {
            const r = await executer(this.moteur, ["exec", "-i", nom, "redis-cli"], { entree: "FLUSHALL\n" + jeu, delai: 30000 });
            const c = await executer(this.moteur, ["exec", nom, "redis-cli", "DBSIZE"], { delai: 15000 });
            const compte = Number(c.sortie.trim());
            this.journal(`${s.nom} vidé puis rechargé : ${compte} clés`, r.code === 0 ? "" : "e", "redis");
            return { nom: s.nom, ok: r.code === 0, compte };
        }
        if (so === "mailpit") {
            const r = await requete("DELETE", portHote(s, 8025), "/api/v1/messages");
            this.journal(`${s.nom} : boîte de test vidée`, r.code === 200 ? "" : "e", "mailpit");
            return { nom: s.nom, ok: r.code === 200, compte: 0 };
        }
        return { nom: s.nom, ok: true, compte: -1 };
    }
}

/// Le port du PC qui mène au port `interne` du conteneur ("58025:8025" -> 58025).
export function portHote(s, interne) {
    for (const p of [].concat(s.port || [])) {
        const [h, c] = String(p).split(":");
        if (Number(c) === interne) { return Number(h); }
    }
    return interne;
}

function requete(methode, port, chemin) {
    return new Promise((ok) => {
        const r = http.request({ host: "127.0.0.1", port, path: chemin, method: methode, timeout: 3000 }, (res) => {
            res.resume();
            res.on("end", () => ok({ code: res.statusCode }));
        });
        r.on("error", () => ok({ code: 0 }));
        r.on("timeout", () => { r.destroy(); ok({ code: 0 }); });
        r.end();
    });
}

/// La ligne qui dit ce qui ne va pas dans la sortie d'erreur de docker (pas son « Run docker run --help »).
function ligneErreur(texte) {
    const lignes = texte.split(/\r?\n/).map((l) => l.trim()).filter(Boolean);
    return lignes.find((l) => /error|erreur|denied|not found|unable/i.test(l)) || lignes[0] || "";
}
