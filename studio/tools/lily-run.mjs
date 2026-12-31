// lily-run : le lanceur local du mode Exécuter de LilyFrame Studio. La page du Studio est un site statique : elle ne
// peut ni construire, ni lancer, ni tuer un processus. Ce petit serveur le fait pour elle, sur 127.0.0.1 seulement.
//
//   node studio/tools/lily-run.mjs [--projet <dossier>] [--frog <frog.exe>] [--port 8770] [--port-app 5173]
//
// La page lui parle par son canal `run` (studio.html : data-route-run="fetch:http://127.0.0.1:8770/message") :
// chaque `send("run", json)` est un POST, la réponse rend les événements en attente (`[["run", json], …]`).
//
// Ce qu'il fait, pour de vrai :
// - Web : `frog build --target web` du projet, puis un serveur local qui sert ce build (port 5173). Chaque requête
//   est notée (onglet Réseau). Une sonde injectée dans la page renvoie ses logs et ses erreurs (Console), choisit un
//   élément (Éléments) et évalue une expression.
// - Desktop : le même build ouvert dans FrogLight (`--app`), quand FrogLight est installé ; ses sorties vont à la
//   Console.
// - Débogage : `frog debug` (Debug Adapter Protocol) lance la logique du projet sur ce PC (src/export_cli.flet) :
//   vrais points d'arrêt, pas suivant, valeurs, chemin d'appel.
// - Tests : `frog test` dans le projet, résultat par test.
// - Arrêter : chaque processus lancé est tué avec ses enfants (taskkill /T /F).
// Rien n'écoute ailleurs qu'en 127.0.0.1 ; seule l'origine du Studio a le droit d'appeler (CORS).

import http from "node:http";
import fs from "node:fs";
import path from "node:path";
import os from "node:os";
import { spawn, spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { canvasLocale } from "./canvas-locales.mjs";
import { projectMode, previewCommand, enabledFor } from "./project-modes.mjs";
import { Services } from "./lily-services.mjs";
import { creerTests } from "./lily-tests.mjs";
import { allowedHost, allowedOrigin } from "./lily-origins.mjs";

const ici = path.dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const arg = (nom, defaut) => {
    const i = args.indexOf(nom);
    return i >= 0 && args[i + 1] ? args[i + 1] : defaut;
};

let PROJET = path.resolve(arg("--projet", path.join(ici, "..", "exemples", "boutique-demo")));
const FROG = arg("--frog", process.env.FROG || "frog");
const PORT = Number(arg("--port", "8770"));
const PORT_APP = Number(arg("--port-app", "5173"));
const ORIGINES = (process.env.LILY_RUN_ORIGINS || "http://127.0.0.1:8766,http://localhost:8766").split(",");
/// Le Studio a le droit d'appeler : ses origines connues, ou son port 8766 sur cette machine. Depuis un autre poste,
/// son adresse se donne dans LILY_RUN_ORIGINS (lily-origins.mjs).
const origineAdmise = (o) => allowedOrigin(o, ORIGINES);
const sortie = () => path.join(os.tmpdir(), "lily-run", path.basename(PROJET));
const PROGRAMME = arg("--programme", "src/export_cli.flet");

// ---- Les événements en attente pour la page. ----

let file = [];
// Les événements gardent un numéro ; chaque page (lecteur) a son curseur. Une page qui ne s'est pas montrée depuis
// deux minutes est oubliée.
let numero = 0;
const lecteurs = new Map();
let prochainLecteur = 1;
function dire(evenement) {
    const d = new Date();
    evenement.quand = d.getTime();
    evenement.heure = d.toLocaleTimeString("fr-FR", { hour12: false });
    numero += 1;
    file.push({ n: numero, e: evenement });
    if (file.length > 2000) {
        file = file.slice(-1500);
    }
}
function lecteurDe(id) {
    const maintenant = Date.now();
    for (const [k, l] of lecteurs) {
        if (maintenant - l.vu > 120000) { lecteurs.delete(k); }
    }
    if (id && lecteurs.has(id)) {
        const l = lecteurs.get(id);
        l.vu = maintenant;
        return [id, l];
    }
    const nouveau = "p" + prochainLecteur++ + "-" + maintenant.toString(36);
    // Une page qui arrive reçoit d'abord ce que la console et le réseau ont déjà montré (les 300 dernières lignes),
    // pas les changements d'état passés : l'ordre etat les redonne.
    const deja = file.filter((x) => x.e.t === "log" || x.e.t === "requete" || x.e.t === "portees" || x.e.t === "design-alerte").slice(-300);
    const l = { n: numero, vu: maintenant, deja };
    lecteurs.set(nouveau, l);
    return [nouveau, l];
}
function journal(texte, sorte = "", source = "") {
    dire({ t: "log", texte, sorte, source });
}

// ---- Les processus lancés : un par rôle, tués avec leurs enfants. ----

const processus = new Map();

function tuer(role) {
    const p = processus.get(role);
    if (!p) {
        return false;
    }
    processus.delete(role);
    if (p.exitCode === null && p.pid) {
        if (process.platform === "win32") {
            spawnSync("taskkill", ["/PID", String(p.pid), "/T", "/F"], { stdio: "ignore" });
        } else {
            try { process.kill(-p.pid, "SIGKILL"); } catch { try { p.kill("SIGKILL"); } catch {} }
        }
    }
    return true;
}

function lancer(role, cmd, argv, options, surLigne, finie) {
    tuer(role);
    const p = spawn(cmd, argv, { ...options, windowsHide: true, detached: process.platform !== "win32" });
    processus.set(role, p);
    const lignes = (flux, err) => {
        let reste = "";
        flux.setEncoding("utf8");
        flux.on("data", (bout) => {
            reste += bout;
            let i;
            while ((i = reste.indexOf("\n")) >= 0) {
                const l = reste.slice(0, i).replace(/\r$/, "");
                reste = reste.slice(i + 1);
                surLigne(l, err);
            }
        });
        flux.on("end", () => { if (reste) { surLigne(reste, err); reste = ""; } });
    };
    if (p.stdout) { lignes(p.stdout, false); }
    if (p.stderr) { lignes(p.stderr, true); }
    p.on("error", (e) => {
        journal(`${cmd} ne démarre pas : ${e.message}`, "e");
        if (processus.get(role) === p) { processus.delete(role); }
        finie && finie(-1);
    });
    // close, pas exit : la fin du processus et de ses sorties, toutes les lignes lues.
    p.on("close", (code) => {
        if (processus.get(role) === p) { processus.delete(role); }
        finie && finie(code);
    });
    return p;
}

// ---- Ce que ce PC a. ----

const trouves = {};
function trouve(nom) {
    if (nom in trouves) { return trouves[nom]; }
    return (trouves[nom] = trouveVraiment(nom));
}
function trouveVraiment(nom) {
    const r = spawnSync(process.platform === "win32" ? "where" : "which", [nom], { encoding: "utf8" });
    return r.status === 0 ? r.stdout.split(/\r?\n/)[0].trim() : "";
}
function froglight() {
    const a = arg("--froglight", "");
    if (a && fs.existsSync(a)) {
        return a;
    }
    if (process.env.FROGLIGHT && fs.existsSync(process.env.FROGLIGHT)) {
        return process.env.FROGLIGHT;
    }
    return trouve("froglight");
}
/// Un moteur de conteneurs qui répond vraiment (`docker version`), pas seulement présent sur le PATH ; gardé 30 s.
const moteurs = {};
function moteur(nom) {
    const m = moteurs[nom] || { quand: 0, installe: false, marche: false, version: "", enCours: false };
    moteurs[nom] = m;
    // Jamais de spawnSync ici : un Docker lent (un pull, un démarrage) figeait tout le lanceur, et la page le
    // croyait absent. La réponse vient du dernier essai ; le suivant part en tâche de fond.
    if (!m.enCours && Date.now() - m.quand > 30000) {
        m.enCours = true;
        m.quand = Date.now();
        m.installe = trouve(nom) !== "";
        if (!m.installe) {
            m.enCours = false;
            return m;
        }
        const p = spawn(nom, ["version", "--format", "{{.Server.Version}}"], { windowsHide: true });
        let sortie = "";
        const minuteur = setTimeout(() => { try { p.kill(); } catch {} }, 8000);
        p.stdout.on("data", (b) => { sortie += b; });
        p.on("error", () => {});
        p.on("close", (code) => {
            clearTimeout(minuteur);
            const t = sortie.trim().split(/\r?\n/)[0];
            const avant = m.marche + m.version;
            m.marche = code === 0 && t !== "";
            m.version = m.marche ? t : "";
            m.enCours = false;
            if (avant !== m.marche + m.version) {
                dire(etat());
            }
        });
    }
    return m;
}

function etat() {
    const d = moteur("docker");
    const pm = moteur("podman");
    return {
        t: "etat",
        projet: path.basename(PROJET),
        dossier: PROJET,
        frog: FROG,
        froglight: froglight(),
        docker: d.marche,
        dockerInstalle: d.installe,
        dockerVersion: d.version,
        podman: pm.marche,
        podmanInstalle: pm.installe,
        podmanVersion: pm.version,
        lance: cible,
        app: cible === "web" && serveurApp ? adresseApp() : "",
        debogue: processus.has("debug"),
        tests: essais.etat(),
        moteur: moteurFrog(),
    };
}

// ---- Le build : ses erreurs vont au mode Code (fichier:ligne). ----

let cible = "";
let pageApp = "/";
let serveurApp = null;

function construire(fini) {
    fs.mkdirSync(sortie(), { recursive: true });
    dire({ t: "statut", statut: "build" });
    journal(`frog build --target web (${path.basename(PROJET)})`, "", "");
    const erreurs = [];
    let derniere = null;
    const debut = Date.now();
    lancer("build", FROG, ["build", "--target", "web", "-o", sortie()], { cwd: PROJET }, (l) => {
        const e = /^error ([A-Z]+\d+): (.*)$/.exec(l.trim());
        if (e) {
            derniere = { code: e[1], message: e[2], file: "", line: 0, col: 0 };
            erreurs.push(derniere);
            return;
        }
        const o = /^-->\s+(.+?):(\d+):(\d+)/.exec(l.trim());
        if (o && derniere && !derniere.file) {
            derniere.file = o[1].replace(/\\/g, "/");
            derniere.line = Number(o[2]);
            derniere.col = Number(o[3]);
            return;
        }
        if (/^lily:|^error:/.test(l.trim())) {
            journal(l.trim(), l.startsWith("error") ? "e" : "");
        }
    }, (code) => {
        const ms = Date.now() - debut;
        if (code !== 0) {
            for (const e of erreurs) {
                dire({ t: "build-error", ...e });
                journal(`${e.code} : ${e.message}`, "e", e.file ? `${e.file}:${e.line}` : "");
            }
            if (erreurs.length === 0) {
                dire({ t: "build-error", code: "", message: `frog build s'est arrêté (code ${code})`, file: "", line: 0, col: 0 });
            }
            dire({ t: "statut", statut: "erreur" });
            cible = "";
            return;
        }
        journal(`Build web prêt en ${(ms / 1000).toFixed(1).replace(".", ",")} s`, "", "");
        construireDev(fini);
    });
}

// ---- La Console : l'évaluation réelle de Froglet (Docs/froglet/web.md, « Dev eval »). ----
// Web : le module de la page est reconstruit en --dev (l'agent froglet.eval) par-dessus le site ; tools/froglet-eval
// (FletWebEvalSession) compile chaque expression, la page la fait tourner et renvoie sa valeur, l'hôte la met en forme.
// En pause sous frog debug : son evaluate (mêmes champs id, ok, value, ms, error).

const HOTE_EVAL = arg("--eval-hote", process.env.FROGLET_EVAL || "");
let hoteEval = null;
let attentesEval = [];
let tamponEval = "";
const evals = new Map();
let portees = ["global"];
let numeroEval = 1;

/// Le module de la page : le .fletx de src qui a son start (le build de site en fait src/<nom>.js).
function entreePage() {
    const src = path.join(PROJET, "src");
    try {
        for (const n of fs.readdirSync(src).sort()) {
            if (n.endsWith(".fletx") && /export fun start\(/.test(fs.readFileSync(path.join(src, n), "utf8"))) {
                return path.join(src, n);
            }
        }
    } catch {}
    return "";
}

/// Les portées qu'on propose : global, puis chaque écran (.fletx) ou store du projet, par son nom de fichier.
function porteesDuProjet() {
    const v = ["global"];
    const src = path.join(PROJET, "src");
    try {
        for (const n of fs.readdirSync(src).sort()) {
            const t = /\.(fletx|flet)$/.exec(n);
            if (t && (t[1] === "fletx" || /^\s*store\s*\{/m.test(fs.readFileSync(path.join(src, n), "utf8")))) {
                v.push(n.replace(/\.(fletx|flet)$/, ""));
            }
        }
    } catch {}
    return v;
}

function demanderHote(ordre) {
    return new Promise((ok) => {
        if (!hoteEval || hoteEval.exitCode !== null) { ok({ ok: false, message: "hôte d'évaluation arrêté" }); return; }
        attentesEval.push(ok);
        hoteEval.stdin.write(JSON.stringify(ordre) + "\n");
    });
}

function ouvrirHote(entree) {
    if (!hoteEval || hoteEval.exitCode !== null) {
        hoteEval = spawn("dotnet", [HOTE_EVAL], { windowsHide: true });
        attentesEval = [];
        tamponEval = "";
        hoteEval.stdout.setEncoding("utf8");
        hoteEval.stdout.on("data", (t) => {
            tamponEval += t;
            let i;
            while ((i = tamponEval.indexOf("\n")) >= 0) {
                const l = tamponEval.slice(0, i).trim();
                tamponEval = tamponEval.slice(i + 1);
                const ok = attentesEval.shift();
                if (ok && l) { try { ok(JSON.parse(l)); } catch { ok({ ok: false, message: l }); } }
            }
        });
        hoteEval.on("exit", () => { for (const ok of attentesEval.splice(0)) { ok({ ok: false, message: "hôte d'évaluation arrêté" }); } });
        processus.set("eval", hoteEval);
    }
    return demanderHote({ op: "open", entry: entree });
}

function construireDev(fini) {
    const entree = entreePage();
    if (!HOTE_EVAL || !entree) {
        if (!HOTE_EVAL) { journal("Console Froglet : pas d'hôte d'évaluation (--eval-hote) ; seule la pause de frog debug évalue.", "w", ""); }
        fini();
        return;
    }
    const dossier = path.join(sortie(), path.relative(PROJET, path.dirname(entree)));
    lancer("build-dev", FROG, ["build", "--target", "web", "--dev", entree, "-o", dossier], { cwd: PROJET }, (l) => {
        if (/^error/.test(l.trim())) { journal(l.trim(), "e", "frog build --dev"); }
    }, async (code) => {
        if (code !== 0) {
            journal("Console Froglet : le build --dev a échoué ; l'app tourne sans évaluation.", "w", "");
            fini();
            return;
        }
        const r = await ouvrirHote(entree);
        if (r.ok) { surveiller(); }
        portees = porteesDuProjet();
        dire({ t: "portees", liste: portees });
        journal(r.ok ? `Console Froglet prête : ${path.basename(entree)} (build --dev)` : `Console Froglet indisponible : ${r.message}`, r.ok ? "" : "w", "");
        fini();
    });
}

// ---- Le rechargement à chaud (Docs/froglet/web.md, « Hot reload ») : à chaque enregistrement d'un fichier de
// src, l'hôte fait le build --dev du module édité (PrepareReload) et la page le prend sans perdre ses stores. Une
// erreur de compilation laisse l'app sur sa version d'avant. Seuls les stores survivent : les variables d'écran et
// state repartent de zéro, start est rejoué ; seules les pages std.dom en build --dev ont l'agent.

let surveillant = null;
let minuterieRecharge = null;
let rechargeAttendue = null;

/// Un fichier d'un diagnostic, relatif au projet : les deux chemins passés par realpath (un dossier temporaire peut
/// arriver sous son nom court, ALEXAN~1) ; hors du projet, son nom seul.
function cheminDuProjet(f) {
    if (!f) { return ""; }
    const vrai = (p) => { try { return fs.realpathSync.native(p); } catch { return path.resolve(p); } };
    const rel = path.relative(vrai(PROJET), vrai(path.resolve(PROJET, f)));
    return (rel.startsWith("..") || path.isAbsolute(rel) ? path.basename(f) : rel).replace(/\\/g, "/");
}

function surveiller() {
    if (surveillant) { return; }
    try {
        journal("Rechargement à chaud prêt : à chaque enregistrement de src, seuls les stores survivent (variables d'écran et state repartent, start est rejoué).", "", "rechargement");
        surveillant = fs.watch(path.join(PROJET, "src"), { recursive: true }, (_, nom) => {
            if (!nom || !/\.(fletx|flet|moss)$/.test(String(nom))) { return; }
            clearTimeout(minuterieRecharge);
            minuterieRecharge = setTimeout(() => { rechargerAChaud(String(nom)); }, 250);
        });
    } catch (e) {
        journal(`Rechargement à chaud : je ne peux pas surveiller src (${e.message})`, "w", "");
    }
}

function arreterSurveillance() {
    if (surveillant) { surveillant.close(); surveillant = null; }
    clearTimeout(minuterieRecharge);
}

async function rechargerAChaud(nom) {
    if (cible !== "web" || !serveurApp || !hoteEval || hoteEval.exitCode !== null) { return; }
    const entree = entreePage();
    if (!entree) { return; }
    dire({ t: "rechargement", etat: "encours", fichier: nom });
    const debut = Date.now();
    const r = await demanderHote({ op: "reload", entry: entree });
    if (r.message && /unknown op/.test(r.message)) {
        dire({ t: "rechargement", etat: "indisponible", raison: "ce frog n'a pas le rechargement à chaud : relance l'app" });
        journal("Rechargement à chaud indisponible avec ce frog : relance l'app pour voir la modification.", "w", "");
        return;
    }
    if (Array.isArray(r.diagnostics)) {
        // La page n'a rien reçu : elle garde sa version d'avant.
        const premier = r.diagnostics[0] || { message: r.message || "le build a échoué" };
        for (const d of r.diagnostics) {
            const fichier = cheminDuProjet(d.file);
            dire({ t: "build-error", code: d.code || "", message: d.message, file: fichier, line: d.line || 0, col: d.column || 0 });
            journal(`${d.code ? d.code + " : " : ""}${d.message}`, "e", fichier ? `${fichier}:${d.line}` : "");
        }
        dire({ t: "rechargement", etat: "erreur", raison: premier.message, code: premier.code || "",
            fichier: cheminDuProjet(premier.file), ligne: premier.line || 0, colonne: premier.column || 0 });
        journal("Erreur de compilation : l'app garde sa version d'avant.", "w", "rechargement");
        return;
    }
    if (!r.payload) {
        dire({ t: "rechargement", etat: "echec", raison: r.message || "pas de réponse de l'hôte" });
        return;
    }
    rechargeAttendue = { debut, nom };
    commandesSonde.push({ op: "feval", payload: r.payload });
    setTimeout(() => {
        if (rechargeAttendue && rechargeAttendue.debut === debut) {
            rechargeAttendue = null;
            dire({ t: "rechargement", etat: "echec", raison: "la page n'a pas répondu (l'agent froglet.eval est-il là ?)" });
        }
    }, 8000);
}

/// La notice de la page après un rechargement : reloaded (état conservé ou non, et pourquoi) ou reloadFailed.
function noticeRechargement(n) {
    const ms = rechargeAttendue ? Date.now() - rechargeAttendue.debut : 0;
    rechargeAttendue = null;
    if (n.type === "reloaded") {
        const etat = n.statePreserved ? "conserve" : "reinitialise";
        dire({ t: "rechargement", etat, raison: n.reason || "", ms });
        journal(n.statePreserved ? `Rechargé à chaud en ${ms} ms · état conservé` : `Rechargé à chaud en ${ms} ms · état réinitialisé : ${n.reason || ""}`,
            n.statePreserved ? "" : "w", "rechargement");
        // Les fichiers servis suivent, pour qu'un F5 ne rende pas l'ancienne version.
        const entree = entreePage();
        const dossier = path.join(sortie(), path.relative(PROJET, path.dirname(entree)));
        lancer("build-dev", FROG, ["build", "--target", "web", "--dev", entree, "-o", dossier], { cwd: PROJET }, () => {}, () => {});
    } else if (n.type === "reloadFailed") {
        dire({ t: "rechargement", etat: "echec", raison: n.reason || "" });
        journal(`Rechargement refusé par la page : ${n.reason || ""} ; l'ancienne version continue.`, "e", "rechargement");
    }
}

/// Une réponse d'évaluation, à la Console : la valeur (et son type, son temps), ou l'erreur et sa position.
function rendreEval(chemin, demande, rep, posConnue) {
    const ok = rep.ok === true;
    const err = rep.error || {};
    const position = ok ? "" : posConnue && err.line ? `ligne ${err.line}, colonne ${err.column}` : "position inconnue";
    dire({ t: "eval", chemin, expr: demande.expr, portee: demande.portee || "global", ok, value: rep.value || "", type: rep.type || "", ms: rep.ms ?? null, message: err.message || "", position });
    const ms = typeof rep.ms === "number" ? `${rep.ms.toFixed(1).replace(".", ",")} ms` : "";
    if (ok) {
        journal(rep.value, "r", [chemin, rep.type, ms].filter(Boolean).join(" · "));
    } else {
        journal(`${err.message || "échec"} (${position})`, "e", chemin);
    }
}

async function evaluerWeb(demande) {
    const id = "e" + numeroEval++;
    const requete = { id, expr: demande.expr };
    if (demande.portee && demande.portee !== "global") { requete.scope = demande.portee; }
    const r = await demanderHote({ op: "prepare", request: JSON.stringify(requete) });
    if (r.answer) { rendreEval("web", demande, JSON.parse(r.answer), true); return; }
    if (!r.payload) { journal(`Console Froglet : ${r.message || "pas de réponse de l'hôte"}`, "e", "web"); return; }
    evals.set(id, demande);
    commandesSonde.push({ op: "feval", payload: r.payload });
    setTimeout(() => {
        if (evals.delete(id)) { journal(`La page n'a pas répondu à « ${demande.expr} » (l'agent froglet.eval est-il là ?)`, "w", "web"); }
    }, 6000);
}

async function evaluerDebug(demande) {
    const id = "d" + numeroEval++;
    const r = await dapEnvoyer("evaluate", { expression: demande.expr, context: "repl", frameId: cadrePause, id });
    const corps = (r && r.body) || {};
    if (r && r.success) {
        rendreEval("frog debug", demande, { ok: true, value: corps.value ?? corps.result, type: corps.type, ms: corps.ms }, true);
        return;
    }
    const err = corps.error || {};
    const message = err.message || (err.format) || (r && r.message) || "échec";
    rendreEval("frog debug", demande, { ok: false, error: { message, line: err.line, column: err.column } }, !!err.line);
    // frog debug ne fait pas encore tourner les appels ni les affectations ; la Console web, si.
    if (/call|assign|appel|affect/i.test(message)) {
        journal("frog debug n'évalue pas encore les appels ni les affectations en pause ; la Console de l'app web, si.", "w", "frog debug");
    }
}

// ---- Le serveur de l'app (Web) : le build, la sonde, l'API d'essai, chaque requête notée. ----

const types = { ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".css": "text/css; charset=utf-8",
    ".json": "application/json", ".svg": "image/svg+xml", ".png": "image/png", ".woff2": "font/woff2" };
let commandesSonde = [];
let currentMode;
// La sonde attend ses ordres (attente longue) : un ordre part dès qu'il arrive, sans tour de 300 ms. Le thème choisi
// dans l'écran Thèmes est gardé et redonné à toute page qui se charge (?n=0), pour que l'app le garde au rechargement.
let attentesSonde = [];
let themeApp = null;
setInterval(() => {
    if (attentesSonde.length === 0) { return; }
    const maintenant = Date.now();
    const pret = commandesSonde.length > 0;
    const c = pret ? commandesSonde : [];
    if (pret) { commandesSonde = []; }
    attentesSonde = attentesSonde.filter((x) => {
        if (!pret && maintenant - x.depuis < 8000) { return true; }
        x.res.writeHead(200, { "content-type": "application/json", "cache-control": "no-store" });
        x.res.end(JSON.stringify(c));
        return false;
    });
}, 5).unref();

function pagePrincipale() {
    const src = path.join(sortie(), "src");
    const pages = fs.existsSync(src) ? fs.readdirSync(src).filter((f) => f.endsWith(".html")) : [];
    return pages.length ? `/src/${pages[0]}` : "/";
}

function servirApp() {
    if (serveurApp) {
        serveurApp.close();
        serveurApp = null;
    }
    pageApp = pagePrincipale();
    serveurApp = http.createServer((req, res) => {
        const debut = Date.now();
        // Réseau lent : un vrai délai avant de répondre, sauf pour la sonde.
        if (latence > 0 && !req.url.startsWith("/__lily/")) {
            setTimeout(() => repondreApp(req, res, debut), latence);
            return;
        }
        repondreApp(req, res, debut);
    });
    serveurApp.on("error", (e) => journal(`Le serveur de l'app ne démarre pas sur ${PORT_APP} : ${e.message}`, "e"));
    serveurApp.listen(PORT_APP, "127.0.0.1", () => {
        journal(`App servie sur ${adresseApp()} (et 127.0.0.1:${PORT_APP})`, "", "");
        dire({ t: "pret", url: adresseApp() });
        dire({ t: "statut", statut: "lance" });
    });
}

let latence = 0;

/// L'app est aussi servie par le port du lanceur (8770), à la racine : un seul port à relayer quand le Studio est
/// ouvert depuis une autre machine (Mac -> relais -> PC). Le port 5173 reste pour qui ouvre l'app à part.
function adresseApp() {
    return `http://127.0.0.1:${PORT}${pageApp}`;
}

function servirParLeLanceur(req, res) {
    const debut = Date.now();
    if (latence > 0 && !req.url.startsWith("/__lily/")) {
        setTimeout(() => repondreApp(req, res, debut), latence);
        return;
    }
    repondreApp(req, res, debut);
}

function repondreApp(req, res, debut) {
    {
        const url = new URL(req.url, `http://127.0.0.1:${PORT_APP}`);
        const noter = (code, taille) => {
            if (!url.pathname.startsWith("/__lily/")) {
                dire({ t: "requete", methode: req.method, url: url.pathname + url.search, code, ms: Date.now() - debut, taille });
            }
        };
        if (url.pathname === "/__lily/design.css") {
            const css = feuilleDesign();
            res.writeHead(200, { "content-type": "text/css; charset=utf-8", "cache-control": "no-store" });
            res.end(css);
            noter(200, css.length);
            return;
        }
        if (url.pathname === "/__lily/sonde.js") {
            res.writeHead(200, { "content-type": types[".js"], "cache-control": "no-store" });
            res.end(SONDE);
            return;
        }
        if (url.pathname === "/__lily/evt" && req.method === "POST") {
            corps(req, (texte) => {
                try { recuSonde(JSON.parse(texte)); } catch {}
                res.writeHead(204).end();
            });
            return;
        }
        if (url.pathname === "/__lily/cmd" && url.searchParams.get("n") !== "0" && commandesSonde.length === 0 && !enregistre) {
            attentesSonde.push({ res, depuis: Date.now() });
            return;
        }
        if (url.pathname === "/__lily/cmd") {
            const premiers = url.searchParams.get("n") === "0" && themeApp ? [{ op: "theme", ...themeApp }] : [];
            if (url.searchParams.get("n") === "0" && currentMode) premiers.push(currentMode);
            const c = enregistre ? [{ op: "enr", on: true }, ...premiers, ...commandesSonde] : [...premiers, ...commandesSonde];
            commandesSonde = [];
            res.writeHead(200, { "content-type": types[".json"], "cache-control": "no-store" });
            res.end(JSON.stringify(c));
            return;
        }
        if (url.pathname === "/api/message" && req.method === "POST") {
            corps(req, (texte) => {
                let canal = "api", reponse = "{\"ok\":true}";
                try {
                    const m = JSON.parse(texte);
                    canal = m.channel || "api";
                    const p = JSON.parse(m.payload || "{}");
                    if (p.op === "export") {
                        reponse = JSON.stringify({ ok: true, fichier: "commandes.csv", lignes: p.lignes || 0 });
                    }
                } catch {}
                const sortie = JSON.stringify([[canal, reponse]]);
                res.writeHead(200, { "content-type": types[".json"] });
                res.end(sortie);
                noter(200, sortie.length);
            });
            return;
        }
        let chemin = decodeURIComponent(url.pathname);
        if (chemin === "/") {
            res.writeHead(302, { location: pageApp }).end();
            noter(302, 0);
            return;
        }
        const fichier = path.normalize(path.join(sortie(), chemin));
        if (!fichier.startsWith(sortie()) || !fs.existsSync(fichier) || fs.statSync(fichier).isDirectory()) {
            res.writeHead(404, { "content-type": "text/plain; charset=utf-8" }).end("introuvable");
            noter(404, 0);
            return;
        }
        let donnees = fs.readFileSync(fichier);
        const ext = path.extname(fichier);
        if (ext === ".html") {
            donnees = Buffer.from(donnees.toString("utf8").replace("</head>", "<script src=\"/__lily/sonde.js\"></script>\n<link rel=\"stylesheet\" href=\"/__lily/design.css\">\n</head>"));
        }
        res.writeHead(200, { "content-type": types[ext] || "application/octet-stream", "cache-control": "no-store" });
        res.end(donnees);
        noter(200, donnees.length);
    }
}

// ---- Ce que l'app voit : la géométrie de ses éléments (sans retouches), mesurée par la sonde, et l'alerte quand le
// fichier de design en sort un de la vue (à gauche, à droite ou au-dessus ; en dessous, la page défile). ----

let geoApp = null;

function verifierDesign() {
    if (!geoApp) { return; }
    const liste = [];
    let fichiers = [];
    try { fichiers = fs.readdirSync(path.join(PROJET, "design")).filter((n) => n.endsWith(".design.json")); } catch { fichiers = []; }
    for (const n of fichiers) {
        let doc;
        try { doc = JSON.parse(fs.readFileSync(path.join(PROJET, "design", n), "utf8")); } catch { continue; }
        for (const c of Array.isArray(doc.calques) ? doc.calques : []) {
            const b = geoApp.boites[c.id];
            if (!b) { continue; }
            const x = b[0] + (Number(c.x) || 0), y = b[1] + (Number(c.y) || 0);
            const l = Number(c.largeur) > 0 ? Number(c.largeur) : b[2], h = Number(c.hauteur) > 0 ? Number(c.hauteur) : b[3];
            const hors = x + l <= 0 || x >= geoApp.vw || y + h <= 0;
            const coupe = !hors && (x < -0.5 || x + l > geoApp.vw + 0.5 || y < -0.5);
            if (hors || coupe) { liste.push({ id: c.id, quoi: hors ? "hors" : "coupe", vw: geoApp.vw }); }
        }
    }
    dire({ t: "design-alerte", liste, vw: geoApp.vw });
}

function recuSonde(e) {
    if (e.t === "geste") {
        geste(e);
        return;
    }
    if (e.t === "apres" && enregistre) {
        // L'élément touché, tel qu'il est devenu après le geste (« Exporter » devient « Export… ») : « Vérifier »
        // porte sur ce que la page montre maintenant, pas sur ce qu'elle montrait avant le clic.
        const loc = localisateur(e);
        // Avec un id, la vérification le vise : elle tient même quand le libellé dépend de la réponse de l'API (dans
        // le navigateur, « Export… » redevient vite « Exporter » ; rejoué par FrogLight sans API, il reste « Export… »).
        if (e.id) { derniereCible = `page.locator(${chaine("#" + e.id)})`; } else if (loc) { derniereCible = loc; }
        return;
    }
    if (e.t === "geo" && e.boites) {
        geoApp = e;
        verifierDesign();
        return;
    }
    if (e.t === "log") {
        const sorte = e.sorte === "error" ? "e" : e.sorte === "warn" ? "w" : e.sorte === "result" ? "r" : "";
        journal(e.texte, sorte, e.source || "");
        if (sorte === "e") {
            dire({ t: "erreur", texte: e.texte, source: e.source || "" });
        }
        return;
    }
    if (e.t === "element" || e.t === "page" || e.t === "garde") {
        dire(e);
    }
    if (e.t === "feval" && typeof e.payload === "string") {
        let id = "", type = "";
        try { const q = JSON.parse(e.payload); id = q.id; type = q.type || ""; } catch {}
        if (type) {
            // Une notice de rechargement : l'hôte la prend (sa console compile désormais contre le nouveau programme).
            demanderHote({ op: "complete", payload: e.payload }).then(() => noticeRechargement(JSON.parse(e.payload)));
            return;
        }
        const demande = evals.get(id);
        if (!demande) { return; }
        evals.delete(id);
        demanderHote({ op: "complete", payload: e.payload }).then((r) => {
            if (r.answer) { rendreEval("web", demande, JSON.parse(r.answer), false); }
            else { journal(`Console Froglet : ${r.message || "réponse illisible"}`, "e", "web"); }
        });
    }
}

function corps(req, fini) {
    const bouts = [];
    req.on("data", (b) => bouts.push(b));
    req.on("end", () => fini(Buffer.concat(bouts).toString("utf8")));
}

// ---- Desktop : FrogLight. ----

function lancerDesktop() {
    const fl = froglight();
    if (!fl) {
        journal("FrogLight n'est pas installé sur ce PC : `frog setup --only froglight` l'installe.", "e");
        dire({ t: "statut", statut: "erreur" });
        dire({ t: "desktop", ok: false, raison: "froglight" });
        cible = "";
        return;
    }
    const page = pagePrincipale().replace(/^\//, "");
    journal(`FrogLight --site ${sortie()} --page ${page} --app`, "", "");
    lancer("desktop", fl, ["--site", sortie(), "--page", page, "--app", "--app-name", path.basename(PROJET), "--size", "1100x760"], { cwd: sortie() }, (l, err) => journal(l, err ? "w" : "", "FrogLight"), (code) => {
        journal(`FrogLight s'est fermé (code ${code})`, code ? "w" : "", "");
        if (cible === "desktop") {
            cible = "";
            dire({ t: "statut", statut: "arrete" });
        }
    });
    const pid = processus.get("desktop") ? processus.get("desktop").pid : 0;
    journal(`FrogLight lancé (processus ${pid})`, "", "");
    dire({ t: "desktop", ok: true, pid });
    dire({ t: "statut", statut: "lance" });
}

// ---- L'écran Tests : frog test et froglight --test (lily-tests.mjs). ----

/// Le moteur que FrogLight charge (FROG_ENGINE) : --frog-engine, sinon celui que frog installe (~/.frog/bin).
function moteurFrog() {
    const a = arg("--frog-engine", process.env.FROG_ENGINE || "");
    if (a && fs.existsSync(a)) { return a; }
    const d = path.join(os.homedir(), ".frog", "bin", "Engine.dll");
    return fs.existsSync(d) ? d : "";
}

/// Le pont JS de FrogLight (lilyframe_jsbridge.dll) : --jsbridge, sinon FROG_JSBRIDGE, sinon à côté de froglight.exe.
/// "" quand il n'est nulle part : les tests de bout en bout refusent alors de tourner, plutôt qu'un repli muet.
function pontJs() {
    const a = arg("--jsbridge", process.env.FROG_JSBRIDGE || "");
    if (a && fs.existsSync(a)) { return a; }
    const exe = froglight();
    if (exe) {
        const d = path.join(path.dirname(exe), "lilyframe_jsbridge.dll");
        if (fs.existsSync(d)) { return d; }
    }
    return "";
}

const essais = creerTests({
    PROJET, FROG, dire, journal, lancer, tuer, froglight, moteurFrog, pontJs,
    dossierTravail: () => path.join(os.tmpdir(), "lily-run", path.basename(PROJET) + "-tests"),
});

// ---- L'enregistreur : les gestes dans l'app lancée deviennent des lignes de test (.test.flet). ----

let enregistre = false;
let derniereCible = "";

const chaine = (t) => JSON.stringify(String(t));

/// Le localisateur d'un élément touché, à la façon de Playwright : son rôle et son nom, sinon son texte d'aide,
/// son data-testid ou son texte.
function localisateur(g) {
    const nom = (g.nom || "").trim();
    if (g.role === "textbox") {
        if (g.placeholder) { return `page.getByPlaceholder(${chaine(g.placeholder)})`; }
        if (nom) { return `page.getByLabel(${chaine(nom)})`; }
    }
    if (g.testid) { return `page.getByTestId(${chaine(g.testid)})`; }
    if (g.role && nom) { return `page.getByRole(${chaine(g.role)}, { name: ${chaine(nom)} })`; }
    const texte = (g.texte || nom).trim();
    if (texte) { return `page.getByText(${chaine(texte)})`; }
    if (g.id) { return `page.locator(${chaine("#" + g.id)})`; }
    return "";
}

function geste(g) {
    if (!enregistre) { return; }
    const loc = localisateur(g);
    if (!loc) { return; }
    derniereCible = loc;
    const ligne = g.quoi === "fill" ? `${loc}.fill(${chaine(g.valeur || "")});` : `${loc}.click();`;
    const quoi = (g.nom || g.placeholder || g.texte || g.id || "").trim().slice(0, 40);
    dire({ t: "t-geste", ligne, cible: loc, quoi });
}

function enregistrer(on) {
    enregistre = !!on;
    derniereCible = "";
    if (enregistre && !(cible === "web" && serveurApp)) {
        arreterTout(false);
        cible = "web";
        construire(() => { servirApp(); dire({ t: "t-enr", on: true, app: adresseApp() }); });
        return;
    }
    dire({ t: "t-enr", on: enregistre, app: serveurApp ? adresseApp() : "" });
}

/// Le test enregistré, écrit dans tests/e2e (un nom libre, jamais par-dessus un fichier qui existe).
function sauverEnregistre(nom, texte) {
    const base = String(nom || "parcours").normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase()
        .replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "") || "parcours";
    const dossier = path.join(PROJET, "tests", "e2e");
    fs.mkdirSync(dossier, { recursive: true });
    let f = path.join(dossier, base + ".test.flet");
    for (let i = 2; fs.existsSync(f); i++) { f = path.join(dossier, `${base}-${i}.test.flet`); }
    fs.writeFileSync(f, texte, "utf8");
    const r = path.relative(PROJET, f).replace(/\\/g, "/");
    journal(`Test enregistré : ${r}`, "", "tests");
    dire({ t: "t-sauve", fichier: r });
}

// ---- Les tests : `frog test`, un résultat par test. ----

function tester() {
    dire({ t: "statut-tests", statut: "en-cours" });
    const resultats = [];
    let dernier = null;
    lancer("tests", FROG, ["test"], { cwd: PROJET }, (l) => {
        const ok = /^ok\s+(\S+)\s+›\s+(.+?)\s+\((\d+) ms\)/.exec(l);
        const ko = /^FAIL\s+(\S+)(?:\s+›\s+(.+))?/.exec(l);
        if (ok) {
            resultats.push({ fichier: ok[1], nom: ok[2], ok: true, ms: Number(ok[3]), erreur: "" });
            dernier = null;
        } else if (ko) {
            dernier = { fichier: ko[1], nom: ko[2] || ko[1], ok: false, ms: 0, erreur: "" };
            resultats.push(dernier);
        } else if (dernier && !dernier.erreur && /error/.test(l)) {
            dernier.erreur = l.trim();
        } else if (dernier && dernier.erreur && !dernier.ligne) {
            const o = /-->\s+(.+?):(\d+)/.exec(l);
            if (o) { dernier.ligne = `${o[1].replace(/\\/g, "/")}:${o[2]}`; }
        }
    }, (code) => {
        const passes = resultats.filter((r) => r.ok).length;
        dire({ t: "tests", code, passes, total: resultats.length, resultats });
        journal(`Tests : ${passes} réussis sur ${resultats.length}`, passes === resultats.length ? "" : "e", "");
    });
}

// ---- Le débogueur : `frog debug`, le Debug Adapter Protocol sur stdin/stdout. ----

let dap = null;
let seq = 1;
let attentes = new Map();
let arrets = [];

function dapEnvoyer(command, argumentsDap = {}) {
    return new Promise((ok) => {
        if (!dap || dap.exitCode !== null) {
            ok(null);
            return;
        }
        const s = seq++;
        attentes.set(s, ok);
        const corpsDap = JSON.stringify({ seq: s, type: "request", command, arguments: argumentsDap });
        dap.stdin.write(`Content-Length: ${Buffer.byteLength(corpsDap)}\r\n\r\n${corpsDap}`);
    });
}

let cadrePause;
async function dapArret(evenement) {
    const thread = evenement.body.threadId || 1;
    const pile = await dapEnvoyer("stackTrace", { threadId: thread, startFrame: 0, levels: 20 });
    const frames = (pile && pile.body && pile.body.stackFrames) || [];
    const haut = frames[0];
    let valeurs = [];
    if (haut) {
        const portees = await dapEnvoyer("scopes", { frameId: haut.id });
        for (const p of (portees && portees.body && portees.body.scopes) || []) {
            const v = await dapEnvoyer("variables", { variablesReference: p.variablesReference });
            for (const x of (v && v.body && v.body.variables) || []) {
                let valeur = x.value;
                // Un paramètre `ref` s'affiche « ref » : on demande sa valeur au débogueur, qui la lit à travers le ref.
                if (valeur === "ref") {
                    const lu = await dapEnvoyer("evaluate", { expression: x.name, context: "watch", frameId: haut.id });
                    if (lu && lu.success) { valeur = "ref → " + lu.body.result; }
                }
                valeurs.push({ nom: x.name, valeur, type: x.type || "", portee: p.name });
            }
            if (valeurs.length > 40) { break; }
        }
    }
    cadrePause = haut ? haut.id : undefined;
    const relatif = (f) => f ? path.relative(PROJET, f).replace(/\\/g, "/") : "";
    const fichierHaut = haut && haut.source && haut.source.path;
    let code = "";
    try { code = fichierHaut ? fs.readFileSync(fichierHaut, "utf8").split(/\r?\n/)[haut.line - 1].trim() : ""; } catch {}
    dire({
        t: "pause",
        code,
        raison: evenement.body.reason || "breakpoint",
        thread,
        file: haut ? relatif(haut.source && haut.source.path) : "",
        line: haut ? haut.line : 0,
        pile: frames.map((f) => ({ nom: f.name, file: relatif(f.source && f.source.path), line: f.line })),
        valeurs,
    });
}

function dapMessage(m) {
    if (m.type === "response") {
        const ok = attentes.get(m.request_seq);
        attentes.delete(m.request_seq);
        if (!m.success && m.command !== "disconnect") {
            journal(`Débogueur : ${m.command} refusé (${m.message || ""})`, "w");
        }
        ok && ok(m);
        return;
    }
    if (m.type !== "event") {
        return;
    }
    if (m.event === "output") {
        const texte = (m.body.output || "").replace(/\n$/, "");
        if (texte) {
            // « important » : ce que le débogueur tient à montrer (une condition qui ne s'évalue pas, par exemple).
            const sorte = m.body.category === "stderr" ? "e" : m.body.category === "important" ? "w" : "";
            const source = m.body.category === "console" || m.body.category === "important" ? "frog debug" : path.basename(PROGRAMME);
            for (const l of texte.split("\n")) {
                journal(l, sorte, source);
            }
        }
    } else if (m.event === "breakpoint" && m.body && m.body.breakpoint) {
        // Un point d'arrêt change d'état pendant l'exécution : sa condition ne s'évalue plus (non vérifié, avec la
        // raison), ou s'évalue de nouveau (vérifié).
        const b = m.body.breakpoint;
        // L'événement ne redonne pas toujours la source : le numéro du point, reçu à la pose, la retrouve.
        const connu = idsArrets.get(b.id) || {};
        const fichier = b.source && b.source.path ? relatif(b.source.path) : connu.file || "";
        dire({ t: "arret-change", file: fichier, line: b.line || connu.line || 0, ok: !!b.verified, message: b.message || "" });
    } else if (m.event === "stopped") {
        dapArret(m);
    } else if (m.event === "continued") {
        dire({ t: "reprise" });
    } else if (m.event === "terminated" || m.event === "exited") {
        if (m.event === "exited") {
            journal(`Le programme s'est terminé (code ${m.body.exitCode})`, m.body.exitCode ? "w" : "", "");
        }
        dire({ t: "debug-fin" });
    }
}

const idsArrets = new Map();
function relatif(p) {
    return path.relative(PROJET, p).split(path.sep).join("/");
}
function deboguer(points) {
    idsArrets.clear();
    arrets = points || arrets;
    tuer("debug");
    attentes = new Map();
    seq = 1;
    let tampon = Buffer.alloc(0);
    dap = spawn(FROG, ["debug"], { cwd: PROJET, windowsHide: true });
    processus.set("debug", dap);
    dap.stdout.on("data", (b) => {
        tampon = Buffer.concat([tampon, b]);
        for (;;) {
            const fin = tampon.indexOf("\r\n\r\n");
            if (fin < 0) { return; }
            const tete = tampon.slice(0, fin).toString("ascii");
            const lg = /Content-Length: (\d+)/i.exec(tete);
            if (!lg) { tampon = tampon.slice(fin + 4); continue; }
            const n = Number(lg[1]);
            if (tampon.length < fin + 4 + n) { return; }
            const corpsDap = tampon.slice(fin + 4, fin + 4 + n).toString("utf8");
            tampon = tampon.slice(fin + 4 + n);
            try { dapMessage(JSON.parse(corpsDap)); } catch {}
        }
    });
    dap.stderr.setEncoding("utf8");
    dap.stderr.on("data", (t) => journal(t.trim(), "w", "frog debug"));
    dap.on("error", (e) => journal(`frog debug ne démarre pas : ${e.message}`, "e"));
    dap.on("exit", () => {
        if (processus.get("debug") === dap) { processus.delete("debug"); }
        dire({ t: "debug-fin" });
    });
    (async () => {
        await dapEnvoyer("initialize", { clientID: "lily-run", adapterID: "froglet", linesStartAt1: true, columnsStartAt1: true, pathFormat: "path" });
        const prog = path.join(PROJET, PROGRAMME);
        dapEnvoyer("launch", { program: prog, cwd: PROJET, stopOnEntry: false });
        const parFichier = new Map();
        for (const a of arrets) {
            const f = path.join(PROJET, a.file);
            if (!parFichier.has(f)) { parFichier.set(f, []); }
            parFichier.get(f).push({ line: a.line, condition: a.condition || undefined });
        }
        for (const [f, bps] of parFichier) {
            const r = await dapEnvoyer("setBreakpoints", { source: { path: f }, breakpoints: bps });
            const poses = (r && r.body && r.body.breakpoints) || [];
            poses.forEach((p, k) => { if (p.id !== undefined) { idsArrets.set(p.id, { file: relatif(f), line: p.line || bps[k].line }); } });
            dire({ t: "arrets", file: path.relative(PROJET, f).replace(/\\/g, "/"), poses: poses.map((p) => ({ line: p.line, ok: !!p.verified, message: p.message || "" })) });
        }
        await dapEnvoyer("setExceptionBreakpoints", { filters: [] });
        await dapEnvoyer("configurationDone");
        journal(`frog debug lance ${PROGRAMME} sur ce PC`, "", "");
        dire({ t: "debug-debut", programme: PROGRAMME });
    })();
}

// ---- Les ordres de la page. ----

async function ordre(o) {
    if (typeof o.op === "string" && o.op.startsWith("t-") && essais.ordre(o)) {
        return;
    }
    switch (o.op) {
        case "etat":
            dire(etat());
            rafraichirServices();
            break;
        case "lancer":
            arreterTout(false);
            cible = o.cible === "desktop" ? "desktop" : "web";
            construire(() => (cible === "desktop" ? lancerDesktop() : servirApp()));
            break;
        case "relancer":
            if (cible) {
                const c = cible;
                construire(() => {
                    cible = c;
                    if (c === "desktop") {
                        tuer("desktop");
                        lancerDesktop();
                    } else {
                        pageApp = pagePrincipale();
                        commandesSonde.push({ op: "reload" });
                        journal("Rechargé avec le nouveau build", "", "");
                        dire({ t: "statut", statut: "lance" });
                    }
                });
            }
            break;
        case "arreter":
            arreterTout(true);
            break;
        case "services": {
            // Les services « Sur ce PC » du projet : les sections [local.*] de son lily.connector.toml, en conteneurs.
            const sv = services();
            if (!sv) {
                journal("Ni Docker ni Podman ne répond sur ce PC : pas de services locaux.", "e", "");
                break;
            }
            if (sv.declares(PROJET).length === 0) {
                journal(`${path.basename(PROJET)} ne déclare aucun service [local.*] dans lily.connector.toml.`, "w", "");
                break;
            }
            if (sv.occupe) { break; }
            sv.occupe = true;
            dire({ t: "services-occupe", occupe: true });
            try {
                if (o.on) { await sv.demarrer(PROJET); } else { await sv.arreter(PROJET); }
            } finally {
                sv.occupe = false;
                await rafraichirServices();
            }
            break;
        }
        case "remettre": {
            const sv = services();
            if (!sv || sv.occupe) { break; }
            sv.occupe = true;
            dire({ t: "services-occupe", occupe: true });
            try {
                const r = await sv.remettre(PROJET);
                dire({ t: "remis", resultats: r });
            } finally {
                sv.occupe = false;
                await rafraichirServices();
            }
            break;
        }
        case "lent":
            latence = Math.max(0, Math.min(5000, Number(o.ms) || 0));
            journal(latence ? `Réseau lent : chaque requête de l'app attend ${latence} ms` : "Réseau normal", "", "");
            dire({ t: "lent", ms: latence });
            break;
        case "pick":
            commandesSonde.push({ op: "pick", on: !!o.on });
            break;
        case "eval": {
            const demande = { expr: String(o.expr || ""), portee: String(o.portee || "global") };
            if (processus.has("debug") && o.pause) {
                await evaluerDebug(demande);
            } else if (cible === "web" && serveurApp && hoteEval && hoteEval.exitCode === null) {
                await evaluerWeb(demande);
            } else if (cible === "web" && serveurApp) {
                journal(`La Console Froglet n'est pas prête : relance l'app (build --dev) pour évaluer « ${demande.expr} ».`, "w", "");
            } else {
                journal(`Rien ne tourne pour évaluer « ${demande.expr} » : lance l'app (Web) ou mets le débogueur en pause.`, "w", "");
            }
            break;
        }
        case "ouvrir": {
            const d = typeof o.dossier === "string" ? path.resolve(o.dossier) : "";
            if (!d || !fs.existsSync(path.join(d, "project.pad"))) {
                journal(`Pas de project.pad dans ${o.dossier}`, "e", "");
            } else {
                arreterTout(false);
                PROJET = d;
                currentMode = undefined;
                commandesSonde = commandesSonde.filter(command => command.op !== "project-mode");
                journal(`Projet ouvert : ${path.basename(PROJET)}`, "", "");
                dire(etat());
            }
            break;
        }
        case "t-enr":
            enregistrer(o.on);
            break;
        case "t-verifier":
            if (derniereCible) { dire({ t: "t-geste", ligne: `expect(${derniereCible}).toBeVisible();`, cible: derniereCible, quoi: "verif" }); }
            break;
        case "t-sauver":
            sauverEnregistre(o.nom, o.texte);
            break;
        case "tests":
            tester();
            break;
        case "lire": {
            const f = dansProjet(o.file);
            if (!f || !fs.existsSync(f)) {
                dire({ t: "fichier", file: o.file, texte: "", erreur: `${o.file} : pas dans ${path.basename(PROJET)}` });
            } else {
                dire({ t: "fichier", file: o.file, texte: fs.readFileSync(f, "utf8").replace(/\r\n/g, "\n"), erreur: "" });
            }
            break;
        }
        case "ecrire": {
            const f = dansProjet(o.file);
            if (!f || !fs.existsSync(f)) {
                dire({ t: "ecrit", file: o.file, erreur: `${o.file} : pas dans ${path.basename(PROJET)}` });
            } else {
                fs.writeFileSync(f, o.texte, "utf8");
                dire({ t: "ecrit", file: o.file, erreur: "" });
                if (o.file.endsWith(".design.json")) {
                    verifierDesign();
                } else {
                    journal(`Enregistré : ${o.file}`, "", "");
                }
            }
            break;
        }
        case "theme": {
            // Le thème de l'écran Thèmes, posé en direct sur l'app lancée (ses jetons MOSS, --lf-…), sans recharger.
            themeApp = { vars: o.vars || {}, mode: o.mode || "" };
            commandesSonde.push({ op: "theme", ...themeApp });
            break;
        }
        case "theme-exporter": {
            // Les exports de l'écran Thèmes, écrits dans design/exports, puis relus depuis le disque pour le Studio.
            const base = path.join(PROJET, "design", "exports");
            const relus = [];
            for (const f of Array.isArray(o.fichiers) ? o.fichiers : []) {
                const cible = path.resolve(base, String(f.file || ""));
                if (!cible.startsWith(base + path.sep)) { continue; }
                fs.mkdirSync(path.dirname(cible), { recursive: true });
                fs.writeFileSync(cible, String(f.texte || ""), "utf8");
                relus.push({ file: String(f.file), chemin: path.relative(PROJET, cible).split(path.sep).join("/"), texte: fs.readFileSync(cible, "utf8") });
            }
            journal(`Thème exporté (${o.id}) : ${relus.map((x) => x.chemin).join(", ")}`, "", "");
            dire({ t: "theme-exporte", id: String(o.id || ""), fichiers: relus });
            break;
        }
        case "fichiers":
            dire({ t: "fichiers", liste: lister(PROJET).map((f) => path.relative(PROJET, f).replace(/\\/g, "/")) });
            break;
        case "tracy":
            journal(`frog diagnose ${PROGRAMME} : la logique sous Tracy`, "", "");
            lancer("tracy", FROG, ["diagnose", PROGRAMME], { cwd: PROJET }, (l, err) => journal(l, err ? "w" : "", "Tracy"), (code) => {
                dire({ t: "tracy", code });
            });
            break;
        case "deboguer":
            deboguer(o.arrets || []);
            break;
        case "continuer":
            await dapEnvoyer("continue", { threadId: o.thread || 1 });
            dire({ t: "reprise" });
            break;
        case "pas":
            await dapEnvoyer("next", { threadId: o.thread || 1 });
            break;
        case "entrer":
            await dapEnvoyer("stepIn", { threadId: o.thread || 1 });
            break;
        case "arreter-debug":
            await dapEnvoyer("disconnect", { terminateDebuggee: true });
            tuer("debug");
            break;
        default:
            break;
    }
}

/// Un chemin relatif du projet, sans sortir du projet ; "" sinon.
// ---- Le fichier de design : chaque calque du canevas a son élément dans l'app (les ids de boutique.fletx). ----

const CIBLES_DESIGN = {
    "barre": "#page-commandes > :first-child",
    "indicateurs": "#indicateurs",
    "bouton-exporter": "#exporter",
    "tableau": "#tableau",
    "kpi-0": '[id="kpi-Nouvelles"]',
    "kpi-1": '[id="kpi-À expédier"]',
    "kpi-2": '[id="kpi-Retours"]',
    "kpi-3": '[id="kpi-Chiffre"]',
};

/// Les règles d'un fichier de design (calques retouchés, ordre des indicateurs, éléments libres). Une feuille sans
/// couche (@layer) passe devant celles de MOSS, rangées dans leurs couches.
function feuilleDesign() {
    const dossier = path.join(PROJET, "design");
    let regles = [];
    let fichiers = [];
    try { fichiers = fs.readdirSync(dossier).filter((n) => n.endsWith(".design.json")); } catch { return "/* pas de dossier design */\n"; }
    for (const n of fichiers) {
        let doc;
        try { doc = JSON.parse(fs.readFileSync(path.join(dossier, n), "utf8")); } catch (e) { regles.push(`/* ${n} illisible : ${e.message} */`); continue; }
        const libres = new Set(Array.isArray(doc.libres) ? doc.libres : []);
        if (libres.size) { regles.push("#indicateurs { position: relative; }"); }
        for (const c of Array.isArray(doc.calques) ? doc.calques : []) {
            const sel = CIBLES_DESIGN[c.id];
            if (!sel) { regles.push(`/* ${c.id} : pas d'élément dans l'app */`); continue; }
            const d = [];
            const x = Number(c.x) || 0, y = Number(c.y) || 0, r = Number(c.rotation) || 0;
            if (x || y || r || libres.has(c.id)) { d.push(`transform: translate(${x}px, ${y}px) rotate(${r}deg)`); }
            if (Number(c.largeur) > 0) { d.push(`width: ${Number(c.largeur)}px`, "flex: none", "box-sizing: border-box"); }
            if (Number(c.hauteur) > 0) { d.push(`height: ${Number(c.hauteur)}px`, "box-sizing: border-box"); }
            if (c.opacite !== undefined && Number(c.opacite) !== 100) { d.push(`opacity: ${Number(c.opacite) / 100}`); }
            if (libres.has(c.id)) { d.push("position: absolute", "left: 0", "top: 0", "margin: 0"); }
            if (d.length) { regles.push(`${sel} { ${d.join("; ")}; }`); }
        }
        if (Array.isArray(doc.ordreKpis)) {
            doc.ordreKpis.forEach((k, i) => { const sel = CIBLES_DESIGN["kpi-" + k]; if (sel) { regles.push(`${sel} { order: ${i}; }`); } });
        }
    }
    return `/* lily-run : design/*.design.json du projet, posé sur l'app (relancer pour voir une retouche) */\n${regles.join("\n")}\n`;
}

function dansProjet(rel) {
    if (typeof rel !== "string" || rel === "") { return ""; }
    const f = path.normalize(path.join(PROJET, rel));
    return f.startsWith(PROJET + path.sep) ? f : "";
}

function lister(dossier, motif = /\.(flet|fletx|moss|html|pad)$/) {
    const out = [];
    for (const n of fs.readdirSync(dossier, { withFileTypes: true })) {
        if (n.name.startsWith(".")) { continue; }
        const f = path.join(dossier, n.name);
        if (n.isDirectory()) { out.push(...lister(f, motif)); } else if (motif.test(n.name)) { out.push(f); }
    }
    return out;
}

// ---- Les services « Sur ce PC » (lily-services.mjs). ----

let lesServices = null;
function services() {
    const m = moteur("docker").marche ? "docker" : moteur("podman").marche ? "podman" : "";
    if (!m) { return null; }
    if (!lesServices || lesServices.moteur !== m) {
        lesServices = new Services(m, journal);
    }
    return lesServices;
}

async function rafraichirServices() {
    const sv = services();
    const liste = sv ? await sv.etat(PROJET) : [];
    dire({ t: "services", n: liste.filter((x) => x.etat === "marche").length, liste, occupe: !!(sv && sv.occupe) });
}

function arreterTout(dit) {
    const avant = [...processus.keys()];
    for (const r of avant) {
        tuer(r);
    }
    if (serveurApp) {
        serveurApp.close();
        serveurApp = null;
        avant.push("serveur");
    }
    cible = "";
    arreterSurveillance();
    if (dit) {
        journal(avant.length ? `Arrêté : ${avant.join(", ")}` : "Rien ne tournait", "", "");
        dire({ t: "statut", statut: "arrete" });
    }
}

// ---- Le serveur de contrôle : POST /message, le transport fetch de Froglet. ----

const controle = http.createServer((req, res) => {
    const origine = req.headers.origin || "";
    const entetes = {
        "access-control-allow-origin": origineAdmise(origine) ? origine : ORIGINES[0],
        "access-control-allow-methods": "POST, GET, OPTIONS",
        "access-control-allow-headers": "content-type",
        "cache-control": "no-store",
        vary: "origin",
    };
    // Un site dont le nom pointe sur 127.0.0.1 garde son nom dans Host : il n'entre pas.
    if (!allowedHost(req.headers.host)) {
        res.writeHead(403).end();
        return;
    }
    if (req.method === "OPTIONS") {
        res.writeHead(204, entetes).end();
        return;
    }
    if (req.url.startsWith("/__tests/f?")) {
        essais.servirFichier(req, res, entetes);
        return;
    }
    // Tout ce qui n'est pas /message est l'app elle-même (et sa sonde), servie ici aussi quand elle tourne.
    if (req.url !== "/message" && serveurApp) {
        servirParLeLanceur(req, res);
        return;
    }
    if (origine && !origineAdmise(origine)) {
        res.writeHead(403, entetes).end();
        return;
    }
    if (req.url === "/message" && req.method === "POST") {
        corps(req, async (texte) => {
            let qui = null;
            let reply;
            try {
                const m = JSON.parse(texte);
                if (m.channel === "run") {
                    const o = JSON.parse(m.payload || "{}");
                    qui = lecteurDe(o.client);
                    // Les conteneurs (téléchargement, démarrage, remise) prennent des secondes : la réponse n'attend pas.
                    const long = o.op === "services" || o.op === "remettre";
                    if (o.op === "project-mode") {
                        reply = { t: "project-mode", ticket: o.ticket };
                        try {
                            if (!ORIGINES.includes(origine) || !req.headers["content-type"]?.startsWith("application/json"))
                                throw new Error("origin");
                            const result = projectMode(PROJET, o);
                            Object.assign(reply, result, { saved: o.action === "save" });
                            if (o.action === "save") {
                                currentMode = previewCommand(result);
                                commandesSonde.push(currentMode);
                            }
                        } catch (e) {
                            reply.error = ["endpoint", "limit", "rollout", "occupied", "vault", "conflict", "origin"].includes(e.message)
                                ? e.message : "file";
                        }
                    } else if (o.op === "canvas-locale") {
                        // Keep the draft and acknowledgement private to this request.
                        reply = { t: "canvas-locale", ticket: o.ticket };
                        try {
                            if (!ORIGINES.includes(origine) || !req.headers["content-type"]?.startsWith("application/json"))
                                throw new Error("origin");
                            Object.assign(reply, canvasLocale(PROJET, o));
                        } catch (e) {
                            reply.error = ["duplicate", "locale", "conflict", "text", "origin"].includes(e.message)
                                ? e.message : "file";
                        }
                    } else {
                        const fait = ordre(o).catch((e) => journal(`${o.op} : ${e.message}`, "e"));
                        if (!long) { await fait; }
                    }
                }
            } catch (e) {
                journal(`Ordre illisible : ${e.message}`, "e");
            }
            if (!qui) { qui = lecteurDe(null); }
            const [id, l] = qui;
            const sortie = (l.deja || []).concat(file.filter((x) => x.n > l.n)).map((x) => ["run", JSON.stringify(x.e)]);
            if (reply) sortie.push(["run", JSON.stringify(reply)]);
            l.deja = null;
            l.n = numero;
            // Toujours une réponse : la page sait ainsi que le lanceur est là, et sous quel numéro le relire.
            sortie.push(["run", JSON.stringify({ t: "ok", client: id })]);
            res.writeHead(200, { ...entetes, "content-type": "application/json" });
            res.end(JSON.stringify(sortie));
        });
        return;
    }
    res.writeHead(404, entetes).end();
});

controle.listen(PORT, "127.0.0.1", () => {
    console.log(`lily-run : ${PROJET}`);
    console.log(`lily-run : écoute sur http://127.0.0.1:${PORT}/message, l'app sur ${PORT_APP}`);
});

for (const s of ["SIGINT", "SIGTERM"]) {
    process.on(s, () => { arreterTout(false); process.exit(0); });
}
process.on("exit", () => { for (const r of [...processus.keys()]) { tuer(r); } });

// ---- La sonde injectée dans la page de l'app (Web). ----

const SONDE = `(() => {
  const enabledFor = ${enabledFor.toString()};
  const P = (e) => fetch("/__lily/evt", { method: "POST", body: JSON.stringify(e), keepalive: true }).catch(() => {});
  for (const k of ["log", "info", "warn", "error"]) {
    const o = console[k].bind(console);
    console[k] = (...a) => { o(...a); P({ t: "log", sorte: k, texte: a.map((x) => typeof x === "string" ? x : JSON.stringify(x)).join(" ") }); };
  }
  addEventListener("error", (e) => P({ t: "log", sorte: "error", texte: e.message, source: (e.filename || "").split("/").pop() + ":" + e.lineno }));
  addEventListener("unhandledrejection", (e) => P({ t: "log", sorte: "error", texte: String(e.reason) }));
  let vise = false, survol = null;
  const chemin = (el) => { const r = []; while (el && el.nodeType === 1 && r.length < 14) { r.unshift({ tag: el.tagName.toLowerCase(), id: el.id || "" }); el = el.parentElement; } return r; };
  const infos = (el) => { const b = el.getBoundingClientRect(); return { t: "element", tag: el.tagName.toLowerCase(), id: el.id || "", texte: (el.textContent || "").trim().slice(0, 60), l: Math.round(b.width), h: Math.round(b.height), chemin: chemin(el) }; };
  document.addEventListener("mouseover", (e) => { if (!vise) return; if (survol) survol.style.outline = ""; survol = e.target; survol.style.outline = "2px dashed #e0457b"; }, true);
  document.addEventListener("click", (e) => {
    if (!vise) return;
    e.preventDefault(); e.stopPropagation();
    if (survol) survol.style.outline = "";
    vise = false;
    const el = e.target; el.style.outline = "2px solid #e0457b"; setTimeout(() => { el.style.outline = ""; }, 1600);
    P(infos(el));
  }, true);
  let enr = false, tours = 0;
  const roleDe = (el) => { const t = el.tagName.toLowerCase(), r = el.getAttribute("role"); if (r) return r; if (t === "button") return "button"; if (t === "a") return "link"; if (t === "input" && (el.type === "checkbox" || el.type === "radio")) return el.type; if (t === "input" || t === "textarea") return "textbox"; return ""; };
  const nomDe = (el) => (el.getAttribute("aria-label") || el.innerText || "").trim().replace(/\\s+/g, " ").slice(0, 60);
  document.addEventListener("click", (e) => {
    if (!enr || vise) return;
    const el = e.target.closest("button, a, [role], input, textarea, select, [data-testid]") || e.target;
    const role = roleDe(el);
    if (role === "textbox") return;
    P({ t: "geste", quoi: "click", role, nom: nomDe(el), texte: (el.textContent || "").trim().replace(/\\s+/g, " ").slice(0, 60), testid: el.getAttribute("data-testid") || "", id: el.id || "" });
    const ident = el.id;
    setTimeout(() => {
      const x = (ident && document.getElementById(ident)) || el;
      if (!x.isConnected) return;
      P({ t: "apres", quoi: "click", role: roleDe(x), nom: nomDe(x), texte: (x.textContent || "").trim().replace(/\\s+/g, " ").slice(0, 60), testid: x.getAttribute("data-testid") || "", id: x.id || "" });
    }, 250);
  }, true);
  document.addEventListener("change", (e) => {
    const el = e.target;
    if (!enr || !/^(input|textarea)$/i.test(el.tagName) || el.type === "checkbox" || el.type === "radio") return;
    P({ t: "geste", quoi: "fill", role: "textbox", nom: el.getAttribute("aria-label") || "", placeholder: el.placeholder || "", valeur: el.value, id: el.id || "" });
  }, true);
  const champs = () => [...document.querySelectorAll("input, textarea, select")];
  const garder = () => {
    const e = { y: scrollY, x: scrollX, champs: champs().map((c) => ({ id: c.id, v: c.value, k: c.checked })) };
    sessionStorage.setItem("__lily_etat", JSON.stringify(e));
  };
  const rendre = () => {
    const t = sessionStorage.getItem("__lily_etat");
    if (!t) return;
    sessionStorage.removeItem("__lily_etat");
    const e = JSON.parse(t), cs = champs();
    e.champs.forEach((c, i) => {
      const el = (c.id && document.getElementById(c.id)) || cs[i];
      if (!el) return;
      if (el.type === "checkbox" || el.type === "radio") { el.checked = c.k; } else { el.value = c.v; }
      el.dispatchEvent(new Event("input", { bubbles: true }));
      el.dispatchEvent(new Event("change", { bubbles: true }));
    });
    scrollTo(e.x, e.y);
    P({ t: "garde", champs: e.champs.length, y: e.y });
  };
  const CIBLES = ${JSON.stringify(CIBLES_DESIGN)};
  const geo = () => {
    const b = {};
    for (const [id, sel] of Object.entries(CIBLES)) {
      const el = document.querySelector(sel);
      if (!el) continue;
      const r = el.getBoundingClientRect(), m = new DOMMatrix(getComputedStyle(el).transform);
      b[id] = [r.left + scrollX - m.e, r.top + scrollY - m.f, r.width, r.height];
    }
    P({ t: "geo", vw: innerWidth, vh: innerHeight, boites: b });
  };
  const cmd = async () => {
    try {
      const c = await (await fetch("/__lily/cmd?n=" + (tours++))).json();
      for (const x of c) {
        if (x.op === "pick") { vise = !!x.on; if (!vise && survol) { survol.style.outline = ""; } }
        if (x.op === "feval") {
          const fl = globalThis.froglet;
          if (fl && !fl.__lilyEval) { const s = fl.send; fl.send = (a, b) => (a === "froglet.eval" ? P({ t: "feval", payload: b }) : s(a, b)); fl.__lilyEval = true; }
          if (fl) { fl.message("froglet.eval", x.payload); }
        }
        if (x.op === "reload") { garder(); location.reload(); return; }
        if (x.op === "geo") { geo(); }
        if (x.op === "enr") { enr = !!x.on; }
        if (x.op === "project-mode") {
          window.lilyMode = Object.freeze({ ...x.values, mode: x.mode,
            quickExport: id => enabledFor(id, x.values.rollout) });
          window.dispatchEvent(new CustomEvent("lily-mode", { detail: window.lilyMode }));
        }
        if (x.op === "theme") {
          const s = document.documentElement.style;
          for (const [k, v] of Object.entries(x.vars || {})) { s.setProperty(k, v); }
          if (x.mode) { document.documentElement.setAttribute("data-lily-theme", x.mode); }
          window.__lilyTheme = { quand: Date.now(), mode: x.mode || "", n: Object.keys(x.vars || {}).length };
        }
      }
    } catch (e) {}
    setTimeout(cmd, enr ? 300 : 0);
  };
  cmd();
  addEventListener("load", () => { setTimeout(rendre, 50); setTimeout(geo, 400); P({ t: "page", url: location.pathname, titre: document.title }); });
})();`;
