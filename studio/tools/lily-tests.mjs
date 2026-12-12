// L'écran Tests du Studio, côté lanceur : lancer pour de vrai les familles de tests du projet et rendre leurs
// résultats, un par test, avec ce qu'il faut pour les lire (étapes, captures, code, journal).
//
// - Code (unitaires, fonctionnels, intégration, performance) : `frog test`, les fichiers *_test.flet du projet. La
//   famille vient du dossier : tests/integ → intégration, tests/ecrans ou tests/fonc → fonctionnels, tests/perf →
//   performance, le reste → unitaires. Ces tests tournent sur la VM Froglet : ils ne sont pas rattachés à une plateforme.
// - Page (de bout en bout, visuels) : tests/e2e/*.test.flet et tests/visuels/*.test.flet, rejoués par
//   `froglight --test <fichier> --test-reporter jsonl` sur le build web du projet. FrogLight est la plateforme Desktop :
//   chaque résultat porte « desktop », et le compte Desktop est celui des événements PWTEST `end`. Web (Edge), iOS et
//   Android ne sont pas lancés ici : leurs résultats restent « non lancé », jamais inventés.
// - Un test visuel qui échoue (toHaveScreenshot) est rejoué une fois en capturant la page à la place de la
//   comparaison, et la différence avec la référence est dessinée (diff.bmp, les pixels changés en rouge).
//
// Événements envoyés à la page (t-…) : t-debut, t-resultat (un test), t-rapport (les totaux d'un fichier jsonl),
// t-fin, t-erreur, t-auto, t-geste et t-sauve (l'enregistreur, dans lily-run.mjs).
import fs from "node:fs";
import path from "node:path";

const FAMILLES = ["unitaires", "fonctionnels", "integration", "e2e", "visuels", "performance"];

export function creerTests(ctx) {
    const { PROJET, FROG, dire, journal, lancer, tuer, dossierTravail, froglight, moteurFrog, pontJs } = ctx;
    const travail = dossierTravail();
    let enCours = false;
    let encore = false;
    let auto = false;
    let surveillant = null;
    let minuterie = null;
    let siteConstruit = "";
    const servis = new Set();

    const rel = (f) => path.relative(PROJET, f).replace(/\\/g, "/");

    function famille(fichier) {
        const f = "/" + fichier.replace(/\\/g, "/");
        if (/\/tests\/e2e\//.test(f)) { return "e2e"; }
        if (/\/tests\/visuels\//.test(f)) { return "visuels"; }
        if (/\/integ(ration)?\//.test(f)) { return "integration"; }
        if (/\/(ecrans|fonc|fonctionnels)\//.test(f)) { return "fonctionnels"; }
        if (/\/perf(ormance)?\//.test(f)) { return "performance"; }
        return "unitaires";
    }

    function lister(dossier, motif, out = []) {
        if (!fs.existsSync(dossier)) { return out; }
        for (const n of fs.readdirSync(dossier, { withFileTypes: true })) {
            if (n.name.startsWith(".") || n.name === "node_modules" || n.name === "dist") { continue; }
            const f = path.join(dossier, n.name);
            if (n.isDirectory()) { lister(f, motif, out); } else if (motif.test(n.name)) { out.push(f); }
        }
        return out;
    }

    const fichiersPage = () => [
        ...lister(path.join(PROJET, "tests", "e2e"), /\.test\.flet$/),
        ...lister(path.join(PROJET, "tests", "visuels"), /\.test\.flet$/),
    ];

    /// Les étapes d'un test de page, lues dans sa source : chaque instruction de son corps, avec sa ligne.
    function etapesDe(source, nom) {
        const lignes = source.replace(/\r\n/g, "\n").split("\n");
        const out = [];
        let dedans = false, profondeur = 0;
        for (let i = 0; i < lignes.length; i++) {
            const l = lignes[i];
            if (!dedans) {
                const m = /^\s*test\(\s*"((?:[^"\\]|\\.)*)"/.exec(l);
                if (m && JSON.parse(`"${m[1]}"`) === nom) {
                    dedans = true;
                    profondeur = (l.match(/\{/g) || []).length - (l.match(/\}/g) || []).length;
                }
                continue;
            }
            profondeur += (l.match(/\{/g) || []).length - (l.match(/\}/g) || []).length;
            const t = l.trim();
            if (profondeur <= 0 && /^\}/.test(t)) { break; }
            if (t && !t.startsWith("//") && t !== "}" && t !== "});") {
                out.push({ ligne: i + 1, texte: t.replace(/^await\s+/, "").replace(/;$/, "") });
            }
        }
        return out;
    }

    function servir(f) {
        if (f && fs.existsSync(f)) {
            servis.add(path.resolve(f));
            return "/__tests/f?p=" + encodeURIComponent(path.resolve(f));
        }
        return "";
    }

    // ---- frog test ----

    function lancerCode(fichiers, fini) {
        const resultats = [];
        let courant = null;
        let dansPrinted = false;
        const argv = ["test", ...fichiers];
        journal(`frog ${argv.join(" ")}`, "", "tests");
        lancer("tests-code", FROG, argv, { cwd: PROJET }, (l) => {
            const ok = /^ok\s+(\S+)(?:\s+›\s+(.+?))?\s+\((\d+) ms\)\s*$/.exec(l);
            const ko = /^FAIL\s+(\S+)(?:\s+›\s+(.+?))?\s*$/.exec(l);
            if (ok || ko) {
                if (courant) { resultats.push(courant); dire({ t: "t-resultat", r: courant }); }
                const m = ok || ko;
                const fichier = m[1].replace(/\\/g, "/");
                courant = {
                    id: `${fichier}›${m[2] || ""}`, famille: famille(fichier), fichier, nom: m[2] || path.basename(fichier),
                    etat: ok ? "ok" : "echec", ms: ok ? Number(ok[3]) : 0, plat: {}, source: "frog test",
                    message: "", ligne: 0, lieu: "", journal: [l], etapes: [], captures: [], diff: "",
                };
                dansPrinted = false;
                if (ok) { resultats.push(courant); dire({ t: "t-resultat", r: courant }); courant = null; }
                return;
            }
            if (!courant) {
                if (l.trim()) { journal(l.trim(), /^error/.test(l.trim()) ? "e" : "", "tests"); }
                return;
            }
            courant.journal.push(l);
            const e = /^\s*error\s+([A-Z]+\d+):\s*(.*)$/.exec(l);
            if (e && !courant.message) { courant.message = `${e[1]} : ${e[2]}`; return; }
            const o = /-->\s+(.+?):(\d+)(?::\d+)?\s*$/.exec(l);
            if (o && !courant.lieu) {
                courant.lieu = `${o[1].replace(/\\/g, "/")}:${o[2]}`;
                courant.ligne = Number(o[2]);
                return;
            }
            if (/^\s*printed:\s*$/.test(l)) { dansPrinted = true; return; }
            if (dansPrinted) { courant.etapes.push({ ligne: 0, texte: l.trim(), etat: "sortie" }); }
        }, (code) => {
            if (courant) { resultats.push(courant); dire({ t: "t-resultat", r: courant }); courant = null; }
            fini(resultats, code);
        });
    }

    // ---- froglight --test ----

    function construireSite(fini) {
        const site = path.join(travail, "site");
        fs.rmSync(site, { recursive: true, force: true });
        fs.mkdirSync(site, { recursive: true });
        journal("frog build --target web src (pour FrogLight)", "", "tests");
        const lignes = [];
        lancer("tests-build", FROG, ["build", "--target", "web", "src", "-o", site], { cwd: PROJET }, (l) => lignes.push(l), (code) => {
            if (code !== 0) {
                const e = lignes.find((x) => /^error/.test(x.trim())) || `frog build s'est arrêté (code ${code})`;
                dire({ t: "t-erreur", quoi: "build", message: e.trim(), journal: lignes.slice(-30) });
                fini("");
                return;
            }
            siteConstruit = site;
            fini(site);
        });
    }

    function pageDuSite(site) {
        const pages = fs.readdirSync(site).filter((f) => f.endsWith(".html"));
        return pages[0] || "";
    }

    function environnement() {
        const env = { ...process.env };
        if (!env.FROG_ENGINE) {
            const m = moteurFrog();
            if (m) { env.FROG_ENGINE = m; }
        }
        // Le pont JS que FrogLight charge : sans lui, il retombe sur un vieux pont de développement qui ne transmet pas
        // les clics, et la page ne réagit plus. lancerPage refuse de tourner sans pont trouvé.
        const pont = pontJs();
        if (pont) { env.FROG_JSBRIDGE = pont; }
        return env;
    }

    /// Copie tests/ dans le dossier de travail : les captures d'échec que FrogLight écrit à côté du fichier n'atterrissent
    /// pas dans le projet. Une référence écrite au premier passage (toHaveScreenshot) revient dans le projet.
    function copierTests() {
        const de = path.join(PROJET, "tests");
        const vers = path.join(travail, "tests");
        fs.rmSync(vers, { recursive: true, force: true });
        if (fs.existsSync(de)) { fs.cpSync(de, vers, { recursive: true }); }
        return vers;
    }

    function rendreReferences() {
        const vers = path.join(travail, "tests");
        for (const f of lister(vers, /\.(bmp|png)$/)) {
            if (/\.failure\.bmp$|\.actuel\.bmp$|\.diff\.bmp$/.test(f)) { continue; }
            const cible = path.join(PROJET, "tests", path.relative(vers, f));
            if (!fs.existsSync(cible)) {
                fs.mkdirSync(path.dirname(cible), { recursive: true });
                fs.copyFileSync(f, cible);
                journal(`Référence écrite : ${rel(cible)}`, "", "tests");
            }
        }
    }

    function lancerPageFichier(exe, site, copie, original, grep, fini) {
        const source = fs.readFileSync(copie, "utf8");
        const fichier = rel(original);
        const fam = famille(fichier);
        const resultats = [];
        const journalFichier = [];
        let courant = null;
        let echecTexte = null;
        let rapport = null;
        const clore = () => {
            if (!courant) { return; }
            if (courant.etat === "encours" && echecTexte !== null) {
                courant.etat = "echec";
                courant.message = echecTexte.replace(/^.*?\.test\.flet(:\d+)?:\s*/, "");
            }
            if (courant.etat === "encours") { courant.etat = "echec"; courant.message = courant.message || "interrompu"; }
            const lf = courant.ligne;
            courant.etapes = etapesDe(source, courant.nom).map((s) => ({
                ...s, etat: courant.etat === "ok" ? "ok" : lf === 0 ? "?" : s.ligne < lf ? "ok" : s.ligne === lf ? "echec" : "nonjoue",
            }));
            if (courant.etat === "echec" && lf === 0 && /toHaveScreenshot/.test(courant.message)) {
                const s = courant.etapes.find((x) => /toHaveScreenshot/.test(x.texte));
                if (s) {
                    courant.ligne = s.ligne;
                    courant.lieu = `${fichier}:${s.ligne}`;
                    courant.etapes = courant.etapes.map((x) => ({ ...x, etat: x.ligne < s.ligne ? "ok" : x.ligne === s.ligne ? "echec" : "nonjoue" }));
                }
            }
            courant.plat = { desktop: courant.etat };
            resultats.push(courant);
            courant = null;
            echecTexte = null;
        };
        const argv = ["--site", site, "--page", pageDuSite(site), "--test", copie, "--test-reporter", "jsonl"];
        if (grep) { argv.push("--test-grep", grep); }
        journal(`froglight --test ${fichier}${grep ? ` --test-grep "${grep}"` : ""}`, "", "tests");
        let attendTexte = false;
        lancer("tests-page", exe, argv, { cwd: travail, env: environnement() }, (l) => {
            const ev = /^PWTEST (\{.*\})\s*$/.exec(l);
            if (ev) {
                let e;
                try { e = JSON.parse(ev[1]); } catch { return; }
                if (e.event === "begin") {
                    clore();
                    courant = {
                        id: `${fichier}›${e.name}`, famille: fam, fichier, nom: e.name, etat: "encours", ms: 0, plat: {},
                        source: "froglight --test", message: "", ligne: 0, lieu: "", journal: [], etapes: [], captures: [], diff: "",
                    };
                } else if (e.event === "pass" && courant) {
                    courant.etat = "ok";
                    courant.ms = Math.round(e.ms || 0);
                } else if (e.event === "fail" && courant) {
                    courant.etat = "echec";
                    courant.ms = Math.round(e.ms || 0);
                    courant.ligne = e.line || 0;
                    courant.lieu = e.line ? `${fichier}:${e.line}` : "";
                    courant.message = e.message || "";
                    // FrogLight écrit la capture juste après l'événement : elle est servie dès qu'elle existe.
                    if (e.screenshot) {
                        servis.add(path.resolve(e.screenshot));
                        courant.captures.push({ nom: "Au moment de l'échec", url: "/__tests/f?p=" + encodeURIComponent(path.resolve(e.screenshot)) });
                    }
                } else if (e.event === "attachment" && courant) {
                    const c = servir(e.path);
                    if (c) { courant.captures.push({ nom: path.basename(e.path), url: c }); }
                } else if (e.event === "end") {
                    clore();
                    rapport = { fichier, passed: e.passed || 0, failed: e.failed || 0, total: e.total || 0 };
                }
                return;
            }
            if (courant) { courant.journal.push(l); } else { journalFichier.push(l); }
            if (attendTexte && courant) { echecTexte = l.trim(); attendTexte = false; return; }
            if (/^\s+ÉCHEC\s+/.test(l)) { attendTexte = true; }
        }, (code) => {
            clore();
            if (!rapport) {
                dire({ t: "t-erreur", quoi: "froglight", fichier, message: `froglight s'est arrêté (code ${code}) sans rapport jsonl`, journal: journalFichier.slice(-30) });
            }
            fini(resultats, rapport);
        });
    }

    // ---- Le diff visuel ----

    function lireBmp(f) {
        const b = fs.readFileSync(f);
        if (b.toString("ascii", 0, 2) !== "BM") { throw new Error(`${path.basename(f)} : pas un BMP`); }
        const off = b.readUInt32LE(10), l = b.readInt32LE(18), hh = b.readInt32LE(22), bpp = b.readUInt16LE(28);
        const h = Math.abs(hh), oct = bpp / 8, pas = Math.ceil((l * oct) / 4) * 4;
        const px = Buffer.alloc(l * h * 3);
        for (let y = 0; y < h; y++) {
            const sy = hh > 0 ? h - 1 - y : y;
            for (let x = 0; x < l; x++) {
                const s = off + sy * pas + x * oct, d = (y * l + x) * 3;
                px[d] = b[s + 2]; px[d + 1] = b[s + 1]; px[d + 2] = b[s];
            }
        }
        return { l, h, px };
    }

    function ecrireBmp(f, l, h, px) {
        const pas = Math.ceil((l * 3) / 4) * 4, taille = 54 + pas * h;
        const b = Buffer.alloc(taille);
        b.write("BM", 0, "ascii"); b.writeUInt32LE(taille, 2); b.writeUInt32LE(54, 10); b.writeUInt32LE(40, 14);
        b.writeInt32LE(l, 18); b.writeInt32LE(-h, 22); b.writeUInt16LE(1, 26); b.writeUInt16LE(24, 28); b.writeUInt32LE(pas * h, 34);
        for (let y = 0; y < h; y++) {
            for (let x = 0; x < l; x++) {
                const s = (y * l + x) * 3, d = 54 + y * pas + x * 3;
                b[d] = px[s + 2]; b[d + 1] = px[s + 1]; b[d + 2] = px[s];
            }
        }
        fs.writeFileSync(f, b);
    }

    /// Les pixels qui diffèrent en rouge sur la référence estompée ; leur nombre.
    function dessinerDiff(reference, actuel, sortieDiff) {
        const a = lireBmp(reference), b = lireBmp(actuel);
        const l = Math.min(a.l, b.l), h = Math.min(a.h, b.h);
        const px = Buffer.alloc(l * h * 3);
        const changes = [];
        let n = 0;
        for (let y = 0; y < h; y++) {
            for (let x = 0; x < l; x++) {
                const ia = (y * a.l + x) * 3, ib = (y * b.l + x) * 3, d = (y * l + x) * 3;
                const diff = Math.abs(a.px[ia] - b.px[ib]) + Math.abs(a.px[ia + 1] - b.px[ib + 1]) + Math.abs(a.px[ia + 2] - b.px[ib + 2]);
                if (diff > 24) {
                    n++;
                    changes.push(x, y);
                }
                const g = Math.round((a.px[ia] + a.px[ia + 1] + a.px[ia + 2]) / 3 * 0.35 + 150);
                px[d] = g; px[d + 1] = g; px[d + 2] = g;
            }
        }
        // Chaque pixel changé est entouré d'un carré rouge de 9 px : un seul pixel reste visible en vignette.
        for (let k = 0; k < changes.length; k += 2) {
            const cx = changes[k], cy = changes[k + 1];
            for (let y = Math.max(0, cy - 4); y <= Math.min(h - 1, cy + 4); y++) {
                for (let x = Math.max(0, cx - 4); x <= Math.min(l - 1, cx + 4); x++) {
                    const d = (y * l + x) * 3;
                    px[d] = 255; px[d + 1] = 30; px[d + 2] = 60;
                }
            }
        }
        ecrireBmp(sortieDiff, l, h, px);
        return { n, taille: a.l === b.l && a.h === b.h ? "" : `${a.l}×${a.h} contre ${b.l}×${b.h}` };
    }

    /// Rejoue un test visuel échoué en capturant la page à la place de la comparaison, puis dessine la différence.
    function diffVisuel(exe, site, copie, r, fini) {
        const etape = r.etapes.find((e) => /toHaveScreenshot/.test(e.texte));
        const m = /toHaveScreenshot\(\s*"([^"]+)"/.exec(etape ? etape.texte : r.message);
        if (!m) { fini(); return; }
        const reference = path.isAbsolute(m[1]) ? m[1] : path.join(path.dirname(copie), m[1]);
        const actuel = reference.replace(/\.(bmp|png)$/i, "") + ".actuel.bmp";
        const source = fs.readFileSync(copie, "utf8").replace(
            /expect\(\s*page\s*\)\s*\.toHaveScreenshot\(\s*"([^"]+)"\s*\)/g,
            (_, f) => `page.screenshot({ path: ${JSON.stringify(path.isAbsolute(f) ? f.replace(/\.(bmp|png)$/i, "") + ".actuel.bmp" : actuel)} })`,
        );
        const rejeu = copie.replace(/\.test\.flet$/, ".rejeu.test.flet");
        fs.writeFileSync(rejeu, source);
        fs.rmSync(actuel, { force: true });
        const argv = ["--site", site, "--page", pageDuSite(site), "--test", rejeu, "--test-reporter", "jsonl", "--test-grep", r.nom];
        lancer("tests-diff", exe, argv, { cwd: travail, env: environnement() }, () => {}, () => {
            try {
                if (fs.existsSync(reference) && fs.existsSync(actuel)) {
                    const sortieDiff = reference.replace(/\.(bmp|png)$/i, "") + ".diff.bmp";
                    const d = dessinerDiff(reference, actuel, sortieDiff);
                    r.pixels = d.n;
                    // FrogLight tolère 0,1 % de pixels différents ; l'écran Tests compare aussi au pixel près.
                    if (r.etat === "ok" && (d.n > 0 || d.taille)) {
                        r.etat = "echec";
                        r.plat = { desktop: "echec" };
                        r.message = `toHaveScreenshot(${m[1]}) : ${d.n} pixels différents (FrogLight tolère 0,1 %, l'écran Tests compare au pixel près)`;
                        if (etape) {
                            r.ligne = etape.ligne;
                            r.lieu = `${r.fichier}:${etape.ligne}`;
                            r.etapes = r.etapes.map((x) => ({ ...x, etat: x.ligne < etape.ligne ? "ok" : x.ligne === etape.ligne ? "echec" : "nonjoue" }));
                        }
                    }
                    if (r.etat === "ok") {
                        r.captures = [{ nom: "Référence", url: servir(reference) }, ...r.captures];
                        fs.rmSync(sortieDiff, { force: true });
                        fini();
                        return;
                    }
                    r.captures = [
                        { nom: `Différence : ${d.n} pixels`, url: servir(sortieDiff) },
                        { nom: "Référence", url: servir(reference) },
                        { nom: "Obtenu", url: servir(actuel) },
                        ...r.captures,
                    ];
                    r.diff = servir(sortieDiff);
                    if (d.taille) { r.message += ` (tailles ${d.taille})`; }
                }
            } catch (e) {
                r.journal.push(`diff : ${e.message}`);
            }
            fini();
        });
    }

    function lancerPage(fichiers, grep, fini) {
        const exe = froglight();
        if (!exe) {
            dire({ t: "t-erreur", quoi: "froglight", message: "FrogLight introuvable : lancer lily-run avec --froglight <chemin de froglight.exe>" });
            fini([], []);
            return;
        }
        if (fichiers.length === 0) { fini([], []); return; }
        if (!pontJs()) {
            dire({ t: "t-erreur", quoi: "pont", message: "Pont JS de FrogLight introuvable (lilyframe_jsbridge.dll) : lancer lily-run avec --jsbridge <chemin>, définir FROG_JSBRIDGE, ou le poser à côté de froglight.exe. Sans lui, les clics n'arrivent pas à la page : les tests de bout en bout ne sont pas lancés." });
            journal("Tests de bout en bout refusés : pont JS de FrogLight introuvable", "e", "tests");
            fini([], []);
            return;
        }
        construireSite((site) => {
            if (!site) { fini([], []); return; }
            const vers = copierTests();
            const tous = [], rapports = [];
            const suivant = (i) => {
                if (i >= fichiers.length) {
                    rendreReferences();
                    fini(tous, rapports);
                    return;
                }
                const original = fichiers[i];
                const copie = path.join(vers, path.relative(path.join(PROJET, "tests"), original));
                lancerPageFichier(exe, site, copie, original, grep, (resultats, rapport) => {
                    if (rapport) {
                        rapports.push(rapport);
                        dire({ t: "t-rapport", plateforme: "desktop", ...rapport });
                    }
                    const visuels = resultats.filter((r) => r.etapes.some((e) => /toHaveScreenshot/.test(e.texte))
                        && (r.etat === "ok" || /toHaveScreenshot/.test(r.message)));
                    const fin = () => {
                        for (const r of resultats) { dire({ t: "t-resultat", r }); }
                        tous.push(...resultats);
                        suivant(i + 1);
                    };
                    const diffSuivant = (k) => {
                        if (k >= visuels.length) { fin(); return; }
                        diffVisuel(exe, site, copie, visuels[k], () => diffSuivant(k + 1));
                    };
                    diffSuivant(0);
                });
            };
            suivant(0);
        });
    }

    // ---- Tout tester, un test, à chaque sauvegarde ----

    function toutTester(pourquoi) {
        if (enCours) { encore = true; return; }
        enCours = true;
        const debut = Date.now();
        const page = fichiersPage();
        dire({ t: "t-debut", pourquoi: pourquoi || "", familles: FAMILLES, fichiersPage: page.map(rel) });
        lancerCode([], (code, codeSortie) => {
            lancerPage(page, "", (pageRes, rapports) => {
                const tous = [...code, ...pageRes];
                const ok = tous.filter((r) => r.etat === "ok").length;
                const desktop = pageRes.length;
                const rap = rapports.reduce((s, r) => s + r.total, 0);
                dire({
                    t: "t-fin", passes: ok, echecs: tous.length - ok, total: tous.length, ms: Date.now() - debut,
                    parPlateforme: { desktop, web: 0, ios: 0, android: 0 }, rapportJsonl: { desktop: rap },
                    codeSortie,
                });
                journal(`Tests : ${ok} réussis sur ${tous.length} (frog test ${code.length}, FrogLight ${pageRes.length})`, ok === tous.length ? "" : "e", "tests");
                enCours = false;
                if (encore) { encore = false; toutTester("sauvegarde"); }
            });
        });
    }

    function unTest(fichier, nom) {
        const f = path.normalize(path.join(PROJET, fichier || ""));
        if (!f.startsWith(PROJET + path.sep) || !fs.existsSync(f) || enCours) { return; }
        enCours = true;
        const fini = () => { enCours = false; dire({ t: "t-fin-un", fichier, nom }); };
        if (/\.test\.flet$/.test(f)) {
            lancerPage([f], nom || "", () => fini());
        } else {
            lancerCode([fichier], () => fini());
        }
    }

    function regler(on) {
        auto = !!on;
        if (surveillant) { surveillant.close(); surveillant = null; }
        if (auto) {
            surveillant = fs.watch(PROJET, { recursive: true }, (_, nom) => {
                if (!nom || !/\.(flet|fletx|moss)$/.test(nom) || /(^|[\\/])(dist|src[\\/]gen)[\\/]/.test(nom)) { return; }
                clearTimeout(minuterie);
                minuterie = setTimeout(() => {
                    journal(`Sauvegarde : ${nom.replace(/\\/g, "/")}, les tests repartent`, "", "tests");
                    toutTester("sauvegarde");
                }, 700);
            });
        }
        dire({ t: "t-auto", on: auto });
    }

    function servirFichier(req, res, entetes) {
        const u = new URL(req.url, "http://127.0.0.1");
        const f = path.resolve(u.searchParams.get("p") || "");
        if (!servis.has(f) || !fs.existsSync(f)) {
            res.writeHead(404, entetes).end();
            return;
        }
        const type = f.endsWith(".png") ? "image/png" : f.endsWith(".bmp") ? "image/bmp" : "application/octet-stream";
        res.writeHead(200, { ...entetes, "content-type": type, "cache-control": "no-store" });
        res.end(fs.readFileSync(f));
    }

    function arreter() {
        for (const r of ["tests-code", "tests-build", "tests-page", "tests-diff"]) { tuer(r); }
        if (surveillant) { surveillant.close(); surveillant = null; }
        enCours = false;
    }

    return {
        ordre(o) {
            switch (o.op) {
                case "t-tout": toutTester(""); return true;
                case "t-un": unTest(o.fichier, o.nom); return true;
                case "t-auto": regler(o.on); return true;
                case "t-arreter": arreter(); dire({ t: "t-fin", annule: true }); return true;
                default: return false;
            }
        },
        servirFichier,
        arreter,
        etat: () => ({ auto, enCours, froglight: froglight(), pont: pontJs() }),
    };
}
