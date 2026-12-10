# Écrit studio/src/catalogue.flet depuis catalogue/ux.json (les 435 presets et les 36 lois du catalogue) et
# catalogue/ui.json (les 93 effets en 12 familles, chacun avec sa description) : les skills de la Bibliothèque.
# Depuis studio/ : py tools/catalogue.py .  (à relancer après chaque changement des JSON)
import json, re, sys, unicodedata
root = sys.argv[1]

def slug(text):
    t = unicodedata.normalize("NFKD", text).encode("ascii", "ignore").decode()
    return re.sub(r"[^a-z0-9]+", "-", t.lower()).strip("-")

def lit(s):
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'

# La vignette d'un preset : un schéma choisi par les mots de son nom et de sa description (le premier qui répond).
FORMES = [
    ("t", r"\bvue en t\b"), ("f", r"\ben f\b"), ("z", r"\ben z\b"), ("md", r"maître|détail|master"),
    ("kanban", r"kanban|colonnes d'état"), ("timeline", r"chrono|frise|historique|journal|fil d'activité|gantt|agenda"),
    ("dash", r"tableau de bord|indicateur|kpi|métrique|statistique"), ("tableau", r"tableau|table|tableur|croisé|comparat"),
    ("etapes", r"étape|pas à pas|assistant|parcours|tunnel|entonnoir|onboarding|visite"),
    ("form", r"formulaire|saisie|champ|connexion|inscription|mot de passe|paiement|recherche avancée|filtre"),
    ("chat", r"chat|message|commentaire|conversation|discussion|assistant ia|vocal|notification|toast"),
    ("galerie", r"galerie|catalogue|vignette|image|photo|maçonnerie|carrousel|vidéo"),
    ("carte", r"carte géo|géograph|plan|itinéraire|graphe|réseau"), ("grille", r"grille|bento|modulaire|tuile"),
    ("cartes", r"carte|cartes|empil|fiche"), ("onglets", r"onglet|segment"),
    ("menu", r"menu|navigation|rail|barre latérale|tiroir|sidebar|moyeu"), ("liste", r"liste|flux|défilement|résultat"),
    ("split", r"split|scind|divis|deux volets|aperçu|éditeur"), ("hero", r"héros|accueil|landing|plein écran|couverture|vide"),
    ("colonnes", r"colonne|article|lecture|texte|centré"),
]
PAR_FAMILLE = {"parcours-de-lecture": "colonnes", "structure-et-navigation": "menu", "densite-et-revelation": "md",
               "mise-en-page": "grille", "pages-de-contenu": "colonnes", "e-commerce": "galerie",
               "saas-et-produit": "dash", "administration-et-donnees": "tableau", "visualisation": "dash",
               "communication-et-social": "chat", "formulaires-et-saisie": "form", "etats-et-micro-interactions": "cartes",
               "mobile-et-gestes": "liste", "outils-de-creation": "split", "profils-d-acces": "colonnes",
               "autres-surfaces": "hero"}

def forme(p, fid):
    text = (p["n"] + " " + p.get("d", "")).lower()
    for f, motif in FORMES:
        if re.search(motif, text):
            return f
    return PAR_FAMILLE.get(fid, "grille")

ux = json.load(open(root + "/catalogue/ux.json", encoding="utf-8"))
ui = json.load(open(root + "/catalogue/ui.json", encoding="utf-8"))
fams, skills = [], []
seen_f = []
for p in ux["presets"]:
    fid = slug(p["f"])
    if fid not in seen_f:
        seen_f.append(fid)
        fams.append(("ux", fid, p["f"], ""))
    skills.append(dict(id=slug(p["n"]), cote="ux", famille=fid, fr=p["n"], en="", forme=forme(p, fid),
                       dit=p.get("d", ""), contexte=p.get("c", ""), groupe="", regle="", seuil=""))
fams.append(("ux", "lois", "Lois UX", "UX laws"))
for l in ux["lois"]:
    skills.append(dict(id="loi-" + re.sub(r"^(loi|effet|regle|seuil|principe)-(de-|du-|des-|d-)?", "", slug(l["n"])), cote="ux", famille="lois", fr=l["n"], en="", forme="loi",
                       dit=l.get("d", ""), contexte="", groupe=l.get("f", ""), regle=l.get("r", ""), seuil=l.get("s", "")))
for fid, fr, en, items in ui["familles"]:
    fams.append(("ui", fid, fr, en))
    for item in items:
        sfr, sen = item[0], item[1]
        dit = item[2] if len(item) > 2 else ""
        skills.append(dict(id="fx-" + slug(sfr), cote="ui", famille=fid, fr=sfr, en=sen, forme=fid, dit=dit, contexte="",
                           groupe="", regle="", seuil=""))
ids = [s["id"] for s in skills]
dups = sorted({i for i in ids if ids.count(i) > 1})
assert not dups, "ids en double : " + ", ".join(dups)

out = ["/// Les skills de la Bibliothèque : UX (les 435 presets de mise en page et les 36 lois UX du catalogue) et UI (les 93",
       "/// effets de style en 12 familles). Écrit par tools/catalogue.py depuis catalogue/ux.json et catalogue/ui.json : ne",
       "/// pas éditer à la main. Le catalogue UX n'a que le français : `en` est vide, et le nom français sert.", "",
       "/// Une famille de skills : son côté (\"ux\" ou \"ui\"), son id, son nom en français et en anglais.",
       "export record Famille { cote: String, id: String, fr: String, en: String }", "",
       "/// Un skill : son id, son côté, sa famille, son nom, sa forme (le schéma de sa vignette : une mise en page pour un",
       "/// preset, la famille pour un effet, \"loi\" pour une loi), ce qu'il dit, son contexte d'emploi, et pour une loi son",
       "/// groupe, sa règle de mesure et son seuil.",
       "export record Skill { id: String, cote: String, famille: String, fr: String, en: String, forme: String, dit: String,",
       "    contexte: String, groupe: String, regle: String, seuil: String }", "",
       "export fun familles(): List<Famille> {", "    List<Famille> out = [];"]
for c, fid, fr, en in fams:
    out.append(f"    out.add(Famille(cote: {lit(c)}, id: {lit(fid)}, fr: {lit(fr)}, en: {lit(en)}));")
# Le catalogue tient en texte, lu une fois : un champ par « ¦ », un skill par « ¶ », par paquets de 60 (des centaines
# d'appels à Skill(...) dépassent ce que le build web sait typer).
CHAMPS = ["id", "cote", "famille", "fr", "en", "forme", "dit", "contexte", "groupe", "regle", "seuil"]
for sk in skills:
    for k in CHAMPS:
        assert "¦" not in sk[k] and "¶" not in sk[k], sk["id"]
paquets = [skills[i:i + 60] for i in range(0, len(skills), 60)]
out += ["    return out;", "}", "",
        "/// Le catalogue, lu une fois puis gardé.", "var lu: List<Skill> = [];", "",
        "export fun skills(): List<Skill> {", "    if (lu.length == 0) {"]
for i in range(len(paquets)):
    out.append(f"        lire(paquet{i}(), lu);")
out += ["    }", "    return lu;", "}", "",
        "/// Les champs d'une ligne, coupés aux « ¦ ».", "fun champs(ligne: String): List<String> {",
        "    List<String> out = [];", "    String reste = ligne;", "    while (reste.contains(\"¦\")) {",
        "        Int at = reste.indexOf(\"¦\");", "        out.add(reste.substring(0, at));",
        "        reste = reste.substring(at + 1, reste.length - at - 1);", "    }", "    out.add(reste);", "    return out;", "}", "",
        "fun lire(texte: String, out: List<Skill>) {", "    String reste = texte;", "    while (reste != \"\") {",
        "        Int at = reste.indexOf(\"¶\");", "        String ligne = if (at < 0) reste else reste.substring(0, at);",
        "        reste = if (at < 0) \"\" else reste.substring(at + 1, reste.length - at - 1);",
        "        List<String> c = champs(ligne);",
        "        out.add(Skill(id: c[0], cote: c[1], famille: c[2], fr: c[3], en: c[4], forme: c[5], dit: c[6], contexte: c[7],",
        "            groupe: c[8], regle: c[9], seuil: c[10]));", "    }", "}", ""]
for i, paquet in enumerate(paquets):
    lignes = ["¦".join(sk[k] for k in CHAMPS) for sk in paquet]
    out += [f"fun paquet{i}(): String {{", "    return " + lit("¶".join(lignes)) + ";", "}", ""]
open(root + "/src/catalogue.flet", "w", encoding="utf-8", newline="\n").write("\n".join(out))
import collections
print(len(fams), "familles,", sum(1 for s in skills if s["cote"] == "ux" and s["forme"] != "loi"), "presets,",
      sum(1 for s in skills if s["forme"] == "loi"), "lois,", sum(1 for s in skills if s["cote"] == "ui"), "effets ;",
      dict(collections.Counter(s["forme"] for s in skills if s["cote"] == "ux")))
