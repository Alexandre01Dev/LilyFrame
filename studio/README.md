# LilyFrame Studio

There are two programs here. The **editor** (`studio/editor/`, below) opens a real LilyFrame project and edits its
sources. The earlier workspace (`studio/src/`) is described after it.

## The editor

```bash
node studio/tools/editor.mjs studio/exemples/alder-mill --frog <path of the Froglet compiler>
```

It needs Node 22 or later and a self-hosted Froglet compiler, and installs nothing. `--froglight <path>` gives
LilyFrame's engine for the native pictures. The address it prints holds a token, listens on this computer only, and ends
with the program. A project is a folder with a `project.pad` and its pages under `src/`.

What it writes in a project: the sources you change, pictures you choose (`src/pictures/`), `lily.connector.toml` for
services and flows, `spec/` for the brief, and `dist/` with `dist-server/` when you publish. Keys and secrets go to the
system's keychain, the choices of the Studio to its own settings folder.

- `editor/src/core/`: the project as text, and the operations that change it. No page, no browser.
- `editor/src/ui/`: the window. `host.js` speaks to the launcher, `bridge.js` runs inside the page being drawn.
- `tools/editor/`: the launcher: files, builds, flows, services, assistant.
- `locales/editor.{en,fr}.json`: every word of the window.

What works and what does not: `docs/avancement.md`. The look: `DESIGN.md`.

### Its tests

```bash
cd studio/editor && <path of frog> test
```

```bash
LILY_FROG=<path of frog> LILY_CHROME=<path of a headless Chromium> node --test studio/tools/editor-*.test.mjs
```

Without `LILY_FROG` or `LILY_CHROME` the tests that need them are skipped, and say so. On macOS some of the older
`tools/*.test.mjs` fail because the temporary folder is a link: give them its real path, `TMPDIR=/private$TMPDIR`.

## The earlier workspace

## Open a local LilyFrame application

### Insert components from a local project

Use **Add component** in Design to open the inspector. Click a component type to
insert it into the selected section. Drag the type onto a canvas destination or a
section in the inspector to choose the location. Select the inserted element to
edit its label, type, section and optional data source. Use the up and down buttons
or Ctrl+Up and Ctrl+Down on its row. Duplicate and remove act on the selected item.
Undo and redo work until a rebuild. A save compiles the change before writing it.

A project supplies a component catalogue in design/project.json. This minimal
field offers a heading and a shortcut. Labels can also provide labelFr and groupFr.

```json
{
    "id": "headerItems", "type": "blocks", "label": "Components", "group": "Content",
    "slots": [{"id":"top","label":"Header"},{"id":"end","label":"Footer"}],
    "kinds": [{"id":"title","label":"Heading"},{"id":"link","label":"Shortcut","targeted":true}],
    "targets": [{"id":"orders","label":"Orders"}]
}
```

Declare the corresponding list in the Flet source named by the descriptor.

```flet
export record Block {
    id: String, kind: String, slot: String, text: String, target: String
}

export fun headerItems(): List<Block> {
    List<Block> items = [
        Block(id: "title1", kind: "title", slot: "top", text: "Summary", target: ""),
        Block(id: "link1", kind: "link", slot: "end", text: "View orders", target: "orders")
    ];
    return items;
}
```

Use literal strings for all five named arguments. IDs must be unique. Keep comments
and executable expressions outside the list. Studio can replace the content of
the brackets when you save a structural edit. It leaves the surrounding source
untouched. Each field accepts up to 48 components. A label accepts up to 240
characters on one line without dollar signs. For direct navigation in Ribbit, put
each record on its own line. Design opens the saved record or the list declaration
for a new component. Show in Design returns to the component at the caret.

The application's Flet renderer owns layout, available actions and permissions.
Use data-lily-slot on the containing element and data-lily-block on each child
with its unique ID. Inside a Studio preview with a project-schema element, listen
for the lily-components window event. Read the JSON array of records from
document.documentElement.getAttribute("data-lily-headerItems") using the field ID
as the suffix. Render drafts through the same function as saved content and reject
unrecognized targets. Keep the saved Flet function as the default in the published
app. The preview only passes values, without evaluating project code in Studio.

### Arrange sections in a local project

Declare a field in the project descriptor with a parent ID selector and one entry per
movable child. The children must have stable, unique IDs and share the same parent.

```json
{
    "id": "panelOrder", "type": "order", "property": "order",
    "label": "Panel order", "group": "Layout", "selector": "#board",
    "items": [
        {"id": "history", "label": "History", "selector": "#history"},
        {"id": "alerts", "label": "Alerts", "selector": "#alerts"}
    ]
}
```

Return the sequence from the designated Flet file and build the children in this order.

```flet
export fun panelOrder(): String { return "history,alerts"; }
```

In inspection mode hover over a panel and drag its top handle onto another panel.
In the inspector drag a row, use the arrows or focus the handle and press Ctrl+Up
or Ctrl+Down. Escape cancels a drag. A save compiles the changed declaration.
Ribbit uses the same keys separated by commas without spaces. Use each key once.
Runtime permission checks may omit children without dropping them from the saved list.

### Open a project

Use the project launcher to edit a trusted local project in Design and Code. It starts
a private Studio session and a separate application preview on loopback. Keep the terminal
open, follow its private link, and close with Ctrl+C. Build the application first, including its
generated assets. Provide the MOSS-enabled Frog compiler used by the application.

```powershell
$editor = Join-Path $env:TEMP ("studio-editor-" + [guid]::NewGuid())
& ./studio/tools/build-editor.ps1 -Output $editor -Frog $frog -Graph $graph -Ribbit $ribbit
node studio/tools/open-project.mjs $project "$editor/web" $site "$editor/ribbit" $frog
```

The project has app.flet, project.pad, frog.lock, locales, src and design/project.json.
The version 1 descriptor supplies name, entry (src/index.html), file (src/appearance.flet)
and fields. Each field names an exported zero-argument function returning a String, Int or
Bool literal. Supply id, label, group, type, selector and property. Supported preview properties
include text, placeholder, visible, gap, radius, padding, first and limit. Numbers require min
and max. Select fields require options. The preview bridge only runs on the editor canvas.
For a loading screen, use a select field with property "loading" and an "artwork" object.
Each option maps to "motion" and "still" SVG filenames relative to the entry page.
In the entry HTML wrap the loading picture in <!--lily-loading--> and <!--/lily-loading-->.
Use the motion file in img src and its reduced-motion variant in source srcset.

Ribbit opens app.flet and source files under src, excluding generated files. Saves compile a
fresh candidate and check the content hash before writing a single file. Keep the design
bindings literal and put computation in other functions. Closing the page discards unsaved
drafts. New files, Git operations, language servers and arbitrary visual import of Flet code
are outside this editor. To add Spec beside Design and Code, set LILY_PROJECT_SPEC_ROOT to the
repository containing spec/, LILY_PROJECT_KASSINA to the local frogspawn executable and
LILY_PROJECT_KASSINA_SITE to the site containing embed.html. The first visit to Spec opens
a private Kassina process on its own loopback port. Switching modes preserves the frame.
The paired Kassina launcher and ordinary Studio retain their existing modes.

LilyFrame Studio, the visual builder for LilyFrame documents, lives in this folder. Its specification is
[docs/studio-spec.md](../docs/studio-spec.md). What exists today is the **shell** (V4, « hôte de modules »): a
workspace that never changes page, whose modes come from the modules it carries, written on
[lily.app](../packages/lily.app) exactly as [examples/LilyAppDemo](../examples/LilyAppDemo) is.

## Server environments

Open Server → Modes with the local runner connected. Local, Dev, Staging and Production are separate
configurations of the local preview. Saving generates `design/modes/<mode>/.env` and `public.json`.
Use only public HTTP or HTTPS origins. The origin is a setting, never an instruction to contact the host.
Limit is an integer from 1 to 500. The indicator toggle controls the summary. Quick export assigns a
stable percentage of IDs to the flag. The live web preview receives `lily-mode` and exposes
`window.lilyMode.quickExport(id)`. The sample uses the limit and indicators and marks its export button
with the flag. The most recently applied settings last for this runner session. Use Save and apply after
restarting to select a configuration. No remote server is changed.

On Windows, run the following from the repository root with PowerShell 7. Use the same project folder
as the runner. The tool prompts for a secure string and stores the encrypted value under
`%LOCALAPPDATA%\LilyFrame\Vault` using [Windows DPAPI](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.security/convertfrom-securestring).
The reference depends on the absolute project path and environment. The runner checks for the encrypted
file and never retrieves its contents. Use `-Replace` only for intentional rotation. The sample has no
backend that consumes this credential. Never put a secret into a public field.

```powershell
$project = (Resolve-Path studio/exemples/boutique-demo).Path
& ./studio/tools/store-orders-secret.ps1 -Project $project -Mode local
```

Run `node --test studio/tools/project-modes.test.mjs` with `STUDIO_SITE`, `STUDIO_TEST_FROG` and
`playwright-core` for the live test. It uses ports 8766, 8770 and 15173, a disposable vault and a copy
of the example. Connectors come from the generated plugins list. Regenerate it when the installed set changes.

## Editing the Orders canvas in another language

Start `node studio/tools/lily-run.mjs` from the repository root and serve a web build of Studio at
`http://127.0.0.1:8766`. The runner uses the bundled boutique-demo unless you pass `--projet PATH`.
The Design page still models Orders. Choose the language in its format bar, then double-click a label or
select it in the keyboard-accessible list. The French fallback is underlined while the translation is empty.
Confirm with Enter or Save. Escape cancels the draft. The list includes hidden states such as an export in progress.

The runner stores the 21 labels separately in `design/locales/commandes.<language>.json`. French and English
start from the Studio catalogue. Adding a language creates an empty catalogue. Bindings such as customers,
amounts and dates retain their sample data. This editor targets design previews only.
When launched with Kassina you can request a translation of a French label. The configured
model receives one source label and the locale. Review or edit its reply, use the draft,
then save it in the language editor. Closing the dialog preserves any unsaved input.

The Design inspector can also open a draft request with the page, format and selected layer.
Edit this context and describe the desired change before sending it. Kassina uses the project
specification for this request. Review its proposal in Kassina. This does not edit the canvas automatically.

Run `node studio/tools/canvas-locales.mjs check studio/exemples/boutique-demo de` after adding German.
It lists the same missing keys as the editor and exits with status 1 while any are missing.
Run `node --test studio/tools/canvas-locales.test.mjs` with `STUDIO_SITE` pointing to the built site,
`playwright-core` available, and port 8770 free for the isolated browser test.

## Reviewing failing tests with Kassina on Windows

Run Node 22 or later with two trusted, prebuilt web sites and a local project containing both
`project.pad` and `spec/`. The Studio site contains `src/studio.html`, the Kassina site contains
`embed.html`. Use a Kassina version with R171. From the repository root run

```powershell
node studio/tools/with-kassina.mjs $Project $StudioSite $KassinaSite $KassinaCore $Frog
```

The launcher copies just the web builds to a fresh temporary directory. It starts lily-run on
127.0.0.1 port 8770 and Kassina on 127.0.0.1 port 8766. Open the private link printed in the
terminal. It holds a local session token in its fragment. Keep it private. After a reload, open
that link again to reconnect. Ctrl+C stops both services. The temporary builds remain on disk.
The standalone Studio site still works without Kassina.

With the paired launcher, **Spec** opens the full Kassina project in Studio. Switch to Design
and back to resume the same selection. For a direct link insert `?mode=spec` just before the
fragment in the private URL. Never share that URL. If the panel cannot load, use Retry.
The disconnected checker below reads only the text supplied to it.
To test alongside an open runner, choose an unused loopback port in `STUDIO_TEST_RUNNER_PORT`.
The browser test updates only its temporary build and runs its own fixture on that port.

Run the tests and choose **Explain** or **Fix with Kassina** on a failure. The banner groups failures
in a single request. Edit the preview to remove sensitive details before sending it to the configured
model. Only the displayed text goes into the request, capped at 8,000 characters. Kassina can consult
the project's specification using its own provider. Review the proposal inside Kassina before accepting
or rejecting it. Studio never issues a validation command. A proposal concerns specification changes,
not an automatic patch to the failing program.

For browser integration tests set `STUDIO_SITE`, `KASSINA_SITE`, `KASSINA_CORE`, `KASSINA_FIXTURE`
(Kassina's tests/fixtures/mini directory), and `NODE_PATH` for playwright-core. Run
`node --test studio/tools/test-proposals.test.mjs`. Set `STUDIO_TEST_FROG` to the Frog executable
to exercise the real launcher with an intentionally failing test in an isolated copy. Leave it unset
to exercise both requests, grouping, editing, disconnected mode and an unavailable provider. Both
variants use the real Kassina core and an isolated local model fixture.

## Ce qui existe

- `app.flet` (`use lily.app;`) : l'app **Studio**, rôles `proprietaire` et `membre`, thème `#c3e46a` (le citron vert de Kassina ; lily l'accepte, en clair il descend
  le primaire à L=0,56 pour que le blanc l'atteigne à 4,5:1), locales
  `fr` et `en`, shell `header Entete; sidebar Navigation; main Espace; aside Inspecteur;`, et au-dessus :
  - la feuille **Bibliothèque** `/bibliotheque` (Presets, Lois UX `/bibliotheque/lois-ux`, Combinaison) ;
  - la feuille **Modules** `/modules` (Installés, Plugins) ;
  - la feuille **Paramètres** `/parametres` (Apparence, Raccourcis, Boutons : la planche des boutons vivants) ;
  - la palette **Commandes** (Ctrl+K).

  Tout passe les contrôles de `lily` (Hick, Fitts, Von Restorff, contraste AA, textes dans les deux langues) sans
  aucun `@allow`.
- The manifests in `plugins/` define the modes, connectors and available panels. The host mounts the
  following views in `src/ecrans.fletx`.

  | Module        | Runtime   | Mode           | Ce que l'espace montre                                     |
  |---------------|-----------|----------------|------------------------------------------------------------|
  | `kassina`     | `froglet` | `kassina.spec` | Kassina Markdown and a local hyla report |
  | `lily.design` | `data`    | `design`       | le canevas du Design (`design.fletx`), `presets` lus par la Bibliothèque |
  | `lily.editor` | `data`    | `code`         | `CodeView` de Tadpole ; `editor.languages = ["flet", "fletx", "moss"]` |
  | `lily.server` | `data`    | `serveur`      | le mode Serveur (`serveur.fletx`) ; `data.connectors`, `exporters` |
  | `tadpole`     | `froglet` | `cablage`      | `TadpoleStudio` (module `studio` du paquet tadpole)         |

- Run, Tests and Themes use the local launcher. Start `node studio/tools/lily-run.mjs` from the repository
  root and serve the Studio build at `http://127.0.0.1:8766/src/studio.html`. Use the default example project
  for a trial. The launcher can write files in the selected project, so it answers only pages of this machine. To
  use Studio from another address, name it: `LILY_RUN_ORIGINS=http://192.168.1.20:8766` (several with commas).
- `src/ecrans.fletx` mounts the rail, toolbar, workspace, navigation and inspector. The two panel switches
  in the toolbar let a narrow window keep a useful document area. Escape closes floating panels.
  The root theme properties, canvas colors and layout rules are documented in [DESIGN.md](DESIGN.md).
- `src/hote.flet` : l'hôte sans le DOM. Les modes viennent de `plugins()` ; le mode demandé retombe sur le premier
  quand son module a disparu ; la sélection vit dans l'hôte, changer de mode la garde et la renvoie au module du
  nouveau mode (`HostMessage.Focus` puis `HostMessage.Select`) ; le thème (`HostMessage.Theme`, sombre « Nuit » par
  défaut, clair « Neutre ») et la langue (`HostMessage.Locale`) vont à tous les modules. Les messages partent par
  `send` et `broadcast` du modèle généré (gen.model) ; un module branché s'abonne par `listen(id, fun(HostMessage))`
  du même modèle.
- `src/studio.moss` styles the docked workspace, controls and button examples. Fonts ship in `src/polices`.
- `src/gen/` est écrit par `lily` (ne pas l'éditer) mais versionné, pour que le Studio se construise sans lancer
  `lily`.
- Tests : `hote_test.flet` (les modes viennent des plugins, retirer un dossier de plugin retire son mode sans
  erreur, changer de mode garde la sélection, le thème va à chaque module, les clés gardées se relisent) et
  `fenetres_test.flet` (chaque section de chaque feuille s'ouvre par `openOn(pile, cible)` à son adresse, et se
  rouvre depuis cette adresse), `boutons_test.flet` (chaque sorte de bouton a ses sept états, ses animations et leur
  arrêt sous « moins de mouvement », la rayure pixel), `cablage_test.flet` (couloirs, « hors spec », fils, jeu
  d'essai), `fichiers_test.flet` (les réponses de l'hôte à Tadpole pour les fichiers de la démonstration),
  `skills_test.flet` (côtés, familles, filtres et skills appliqués de la Bibliothèque).

The example canvas, server and publication workflow display `boutique-demo`. The
[historical progress report](docs/avancement.md) predates the launcher, local spec checks and Themes.

## Le mode Spec

Use the working files to paste a Kassina part, its plan and resources. Each tab starts with a short
editable example. Select **Check with hyla** to run the built-in Kassina profile over all three buffers.
Open a location to focus that file and select the reported line in the web editor. Editing invalidates
the previous result. The host selection remains visible in the navigation column.

Drafts disappear on reload. Choose **Download this file** for each Markdown document you want to keep.
The web host in `src/spec-tools.js` creates a local UTF-8 download from the visible editor. No draft is
sent to the launcher or saved automatically. If the browser cannot create a download, the editor selects
the text for manual copying. If the host script is unavailable, select all and copy in each file.
Browsers can silently block downloads, so check the downloads list before closing the page.

To test the built editor, set `STUDIO_SITE` to the web build directory and point `NODE_PATH` to the
existing `playwright-core` installation. Run `node --test tools/spec-tools.test.mjs` from `studio/`.

The checker uses `frogengine.hyla` directly. It does not read files, load proofs or use a custom project
profile. The paired session uses Kassina's own graph, proposals and verification controls.
See `src/spec_check.flet` and `spec_check_test.flet` for the standalone fallback.

## Le mode Design

`src/design.fletx`, sur la page Commandes de boutique-demo. À gauche les pages et les calques, avec la carte Kassina.
Au centre un canevas façon Figma (b0f45d54) : planche sans bord à grille de points, cadres Bureau, Tablette
(834 × 1112) et Mobile (390 × 844), Bureau et Mobile côte à côte en option ; molette, Ctrl + molette et pincement,
Espace + glisser, Ctrl+0, Ctrl +/-, Maj+1, Ajuster au ressort. Sa barre porte les formats, la pastille du skill
appliqué, et les boutons UX et UI qui ouvrent la Bibliothèque à cocher ; « Branché sur » montre la chaîne de
l'élément vers le Câblage. À droite l'inspecteur du calque choisi : Style, Données, Spec, Accès, lois UX à revoir,
changements récents et l'assistant de design (une proposition à valider ou rejeter, rien n'est écrit dans une
source). Un banc de mesure contre les maquettes figées est dans `docs/maquette/banc` (en pause).

## Le mode Serveur

`src/serveur.fletx`, l'architecture de boutique-demo pour Dev, Recette ou Prod (7651e4f2). À gauche les connecteurs
(l'actif suit l'environnement), les migrations, la charge (compteurs qui défilent) et les sauvegardes avec points de
restauration. Au centre quatre couloirs (Front, API, Tâches de fond, Données) reliés par des fils qui se dessinent, le
contrat OrdersRepo et ses réalisations, le déploiement progressif (le canari s'étend), les exports récents, le coût
estimé et les secrets par environnement. L'inspecteur suit le service choisi : taille, prêt à monter en charge,
export de cette partie seule (ajouté aux exports récents et au journal), alertes et journal.

## Les fenêtres Publier et Plugins

- **Publier** (`src/publication.fletx`, efd37990) : le bouton Publier de la barre ouvre une fenêtre. On choisit
  l'environnement (Recette ou Prod) et six cibles (site web, Windows, Android, iOS qui demande un Mac, image Docker de
  l'api, paquet frogpkg de la brique Paiement), on voit les vérifications (tests, migration en attente, secrets),
  puis la chaîne de chaque cible (compiler, tester, empaqueter, envoyer) avec son journal, l'adresse ou le fichier
  produit et l'historique. Le bouton de la barre suit la chaîne (chargement puis coche). **Rien n'est envoyé : la
  chaîne est jouée.**
- **Plugins** (`src/extensions.fletx`, dfd11dbb) : le rail Plugins ouvre « Modules et plugins ». Les cinq modules
  embarqués sont lus dans `studio/plugins` (leur vrai manifeste) ; six plugins d'exemple, marqués comme tels (Stripe,
  Presets e-commerce, Mistral, Langage Froglet, Export Figma, Kanban de tâches), n'existent pas. La fiche du choisi :
  interrupteur, ce qu'il ajoute au Studio, manifeste `lily.plugin.toml`, dépend de / utilisé par, permissions,
  isolation, mises à jour. Désactiver un module embarqué retire son mode du rail.

## Le mode Câblage

Quatre couloirs (spec, frontend, backend, données), dessinés par l'hôte (src/cablagevue.fletx) depuis un graphe JSON
lu et vérifié par src/cablage.flet. Les fils sont les appels, les lectures et les liens « réalise » ; un nœud de code
sans élément de spec est « hors spec ». Clic : l'élément de spec, éclairé et sélectionné. Double clic : `open-file`,
qui passe en mode Code. Le graphe est un jeu d'essai tiré du code du Studio (src/cablage_essai.flet) tant que Tadpole
ne l'exporte pas (docs/decisions.md, D3).

Depuis 6ea9e86c, le paquet tadpole est une dépendance par chemin et l'espace montre `TadpoleStudio` à la place de ce
dessin, qui ne sert plus que si Tadpole n'est pas branché. L'hôte remet ses messages à Tadpole (`fromHost`) et reçoit
les siens (`open-file`, `selection-changed`).

The Wiring toolbar opens Tadpole's Sequence and Schema views. They use the order export and shop
database fixtures in `src/diagrammes.flet`.

## Le mode Code

`CodeView` de Tadpole, branché pour le mode de `lily.editor` (6ea9e86c). `open-file` (double clic dans le Câblage)
y ouvre le fichier. L'hôte répond à Tadpole pour les fichiers de boutique-demo (`src/fichiers.flet`) : `info`,
`text`, et `write`, gardé en mémoire le temps de la page ; les autres questions vont à pond.

## Lancer

Il faut un `frog` construit avec le MOSS de LilyFrame (`Froglet.Moss`) et `frog x` (Froglet main 68c04379 ou après),
et Tadpole (frog-graph 726d2eb, `tadpole/` et `hyla/` extraits ensemble) au chemin que nomme `project.pad` :
`../../tadpole-726d2eb/tadpole/app`, c'est-à-dire à côté du dépôt (voir « Ce qui reste à brancher ») :

```
frog install --allow-capability fs        # lily.app, par chemin
frog x lily gen                            # app.flet + locales + plugins + src -> src/gen (vérifié d'abord)
frog test                                  # hote_test.flet, fenetres_test.flet, boutons_test.flet
frog build --target web -o <dossier>       # le site : <dossier>/src/studio.html
```

Servir `<dossier>` par un serveur statique quelconque et ouvrir `src/studio.html` ; les feuilles ont leur adresse en
fragment (`studio.html#/bibliotheque/presets`), le bouton Retour ferme la fenêtre du dessus.

Retirer un module : supprimer son dossier de `plugins/`, puis `frog x lily gen`. Son onglet et sa ligne dans la barre
latérale disparaissent ; si son mode était actif, l'hôte revient au premier.

## Les panneaux des modules

Un module déclare ses panneaux dans `panels` de son `lily.plugin.toml` ; un module Froglet en branche un par
`brancherPanneau(nom, composant)` (ecrans.fletx). L'inspecteur montre alors une rangée « Sélection · <panneaux du module
actif> » et ouvre le panneau choisi à la place de la fiche. Deux sont branchés, tous deux « Règles » (hyla) :

- `tadpole.regles` (mode Câblage) : `tp.RulesView`, le rapport Règles de Tadpole, hyla sur le graphe que pond donne du
  projet ; un clic sur un lieu ouvre le Code. Cette page ne route aucun canal vers pond : le panneau dit au bout de
  20 s que pond ne répond pas.
- `kassina.regles` shows the local Markdown results. A location opens the relevant buffer.

## Ce qui reste à brancher

- **Tadpole depuis un clone frais.** `project.pad` dépend de `../../tadpole-726d2eb/tadpole/app`, un dossier extrait
  par `git archive HEAD tadpole hyla` de frog-graph qui n'existe que sur la machine de build (`H:/lf-build`) ; Tadpole
  y prend hyla par `../../hyla`. Un clone frais du dépôt ne résout pas
  le Studio. C'est le défaut que D1 voulait éviter (docs/decisions.md) ; il faut un emplacement de Tadpole que tout
  clone peut avoir.
- **Kassina.** Project-backed editing, proof records and the assistant still require the Kassina package.
- **Les données réelles.** Design, Serveur, Publier, la Bibliothèque appliquée et le Code écrivent ou montrent
  boutique-demo ; aucun ne lit le projet ouvert ni n'écrit dans ses sources. Le Câblage par Tadpole attend l'export
  du graphe (D3).
- **Les messages des modules vers l'hôte** passent par `depuisModule(from, message)` (ecrans.fletx, `receive` de
  hote.flet) : `open-file` passe en mode Code et y envoie `open`, `selection-changed` devient la sélection et va aux
  autres modules, `request-overlay` ouvre la fenêtre par le `request` généré. `proposal-ready` et `run-status` sont
  seulement gardés (`heard`).
- **Preview** opens Run. **Publish** still simulates the build and delivery pipeline.
- Les six plugins d'exemple de la fenêtre Plugins n'existent pas, et rien n'installe un plugin tiers ; les rôles
  sont déclarés mais aucune fenêtre n'en dépend encore.
- L'hôte natif de LilyFrame n'est pas essayé : le build vérifié est le web.

## License

Include the [SIL Open Font License 1.1 and copyright notices](src/polices/OFL.txt) when distributing the bundled Instrument Serif, Inter or JetBrains Mono fonts.

LilyFrame Studio comes with the same three licensing options as LilyFrame: AGPL-3.0-only, Community or Enterprise. See
[the licensing options](../LICENSE) and [the exceptions](../LICENSES/EXCLUSIONS.md).

## Author pages alongside fixed sections

Enable `"pages": true` on one blocks field. In Design open Add component, then New page.
Rename the page in the inspector and add components. Select a page in Layers or search by
name. To relocate a component, select it and change Section. A targeted `shortcut` can link
to a page. An existing incoming link must be changed before removing its destination.
Duplicating a page copies the children and retargets internal links to the duplicate.

Use a literal record such as
`Block(id: "page1", kind: "page", slot: "pages", text: "Operations", target: "")`.
Set a child's slot to `page1`. Page IDs begin with `page` followed by a nonempty identifier
suffix. Reserve `pages` for the page list. Each page counts toward the field limit of 48.
Keep the page ID stable in Ribbit or update all child and shortcut references together.

The application renders the menu and page body, including in the standalone build.
Mark links with `data-lily-page-link` and the current heading with `data-lily-page`.
Use the ID for both and for the content region's `data-lily-slot`. In a Studio preview,
listen for `lily-page` and read `data-lily-current` on the document element. An empty
string selects the initial view. Only accept declared destinations. The component
draft still arrives through `lily-components`. Keep both listeners out of normal runs.

## Arrange content inside groups

Add `"container": true` to a kind in the project's blocks catalogue and implement
that layout in the application. Each child uses its parent's ID as its slot. The
list order determines sibling order. Parents can occur after their children. A
container cannot be a targeted control. Reserve the declared root section IDs.

In Design select an item and choose **Group** to pick siblings. The new group
occupies the position of the first chosen item. Change **Type** to switch layouts.
**Ungroup** restores the children in place. **Duplicate** copies descendants and
updates their parent IDs. A copied page also remaps links to itself.

Click a layout to insert it. The next click inserts into the selected group.
Drop on a group name to add a child, or on its top edge to insert before it.
Use **Section** to choose a destination without dragging. **Move out** places
a child directly after its former parent. Ctrl+Up and Ctrl+Down reorder siblings.
Moving or removing a group is one undo operation. Pages and groups share the
48-record limit. Studio rejects cycles, leaf parents and orphaned references.

## Connected project web export

In a source project, save your changes and choose Export next to Preview.
The dialog shows the project's module and the local Studio plugin catalog.
Only public identifiers, versions, runtimes and modes are read. The catalog
does not install plugins or add them to the app.

Set widget to true on a non-container kind to group it under Dashboard. Set
webFiles in design/project.json to an array of output paths. Include
froglet-page.js, src/index.html and src/index.js. Add only flat src assets
(CSS, SVG, PNG, ICO, WOFF2 or *-LICENSE.txt). The compiler supplies the entry
and runtime. Supporting assets may come from the trusted launch build.
Reopen the project after changing these assets or the project schema.

Each export compiles the saved project in a fresh directory, writes a new
dist/web-* directory with a root redirect and reports a SHA-256 digest.
Serve that directory over HTTP. The four latest results can be tested locally
while Studio is open. Hosting and installation are separate operations.
Run node --test studio/tools/project-delivery.test.mjs to check the contract.

## Inspect backend code

The launcher can explicitly pass the application's `design/backend.json` as its
last argument after Frog. A list such as
`[{"label":"Server","file":"backend/main.flet"}]` opts into a read-only Server
view. File paths are relative to the application folder's parent. Review this
manifest before opting in. It allows up to 64 Flet or FletX sources, each at most
1 MiB. Linked files, directory traversal, absolute paths and unknown identifiers
are rejected. Only the authenticated project session can request a listed ID.
Changes to a file appear on refresh. Relaunch to change the list. An unavailable
manifest leaves the editor usable without the Server view.

The Server view inspects source only. The project still owns its runtime and
service controls. The Plugins and Settings panels are available alongside the
existing Spec, Design and Code modes.
