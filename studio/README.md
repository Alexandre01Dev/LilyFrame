# LilyFrame Studio

LilyFrame Studio, the visual builder for LilyFrame documents, lives in this folder. Its specification is
[docs/studio-spec.md](../docs/studio-spec.md). What exists today is the **shell** (V4, « hôte de modules »): a
workspace that never changes page, whose modes come from the modules it carries, written on
[lily.app](../packages/lily.app) exactly as [examples/LilyAppDemo](../examples/LilyAppDemo) is.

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
- `plugins/` : cinq modules `[module]`, chacun avec ses textes dans `plugins/<nom>/locales/{fr,en}.json`. `tadpole` et
  `kassina` sont en `runtime = "froglet"` (6ea9e86c, 992953b5) ; les trois autres restent `runtime = "data"`, et
  l'hôte dessine lui-même leur mode (`brancher` dans ecrans.fletx) :

  | Module        | Runtime   | Mode           | Ce que l'espace montre                                     |
  |---------------|-----------|----------------|------------------------------------------------------------|
  | `kassina`     | `froglet` | `kassina.spec` | l'attente de Kassina (`kassina_attente.fletx`, module `spec`) |
  | `lily.design` | `data`    | `design`       | le canevas du Design (`design.fletx`), `presets` lus par la Bibliothèque |
  | `lily.editor` | `data`    | `code`         | `CodeView` de Tadpole ; `editor.languages = ["flet", "fletx", "moss"]` |
  | `lily.server` | `data`    | `serveur`      | le mode Serveur (`serveur.fletx`) ; `data.connectors`, `exporters` |
  | `tadpole`     | `froglet` | `cablage`      | `TadpoleStudio` (module `studio` du paquet tadpole)         |

- `src/ecrans.fletx`, à la manière de Kassina : un **rail** à gauche (84 px, sans fond : logo citron vert, un bouton
  par mode construit depuis `railEntries(plugins())` — jamais écrit en dur —, icône au-dessus du libellé, puis Biblio
  et Plugins qui ouvrent Bibliothèque et Modules, puis en bas Réglages et l'avatar) ; une **barre du haut** (60 px,
  sans fond : pilule projet et branche, anneau d'avancement, titre en deux tons, recherche « Ctrl K » qui ouvre la
  palette, Aperçu et Publier) ; des **panneaux de verre** qui flottent (navigation du mode, inspecteur qui suit la
  sélection) autour d'un espace central sans fond qui montre le composant branché pour le mode, ou son état vide ; et
  le contenu des trois feuilles, chacune sous un sur-titre en accent et un titre serif. Les couleurs des thèmes
  **Nuit** (sombre, par défaut) et **Neutre** (clair) sont posées sur la racine en propriétés personnalisées
  (`palette`), que `studio.moss` lit par `var()`.
- `src/hote.flet` : l'hôte sans le DOM. Les modes viennent de `plugins()` ; le mode demandé retombe sur le premier
  quand son module a disparu ; la sélection vit dans l'hôte, changer de mode la garde et la renvoie au module du
  nouveau mode (`HostMessage.Focus` puis `HostMessage.Select`) ; le thème (`HostMessage.Theme`, sombre « Nuit » par
  défaut, clair « Neutre ») et la langue (`HostMessage.Locale`) vont à tous les modules. Les messages partent par
  `send` et `broadcast` du modèle généré (gen.model) ; un module branché s'abonne par `listen(id, fun(HostMessage))`
  du même modèle.
- `src/studio.moss` : le style du Studio. Chaque partie est en position fixe au-dessus des cases du shell de lily.app
  (qui gardent leur fond), sur un `fond` qui couvre la fenêtre : halos flous (radial-gradient) et grille de points ;
  l'anneau d'avancement est un conic-gradient. Seules la grille (MOSS n'a pas `background-size`) et les ombres
  composées passent par `var()`. Les **boutons vivants** de Kassina (spec/design.md, e-boutons-vivants) : `btnPrimary`
  (plein), `btnGlass` (verre), `btnQuiet` (discret), `btnIcon` (icône), chacun en sept états (repos, survol, appui,
  focus, chargement, succès, désactivé), forcés par `state:` ou réels ; Lancer rebondit, Valider ondule, Rejeter
  secoue, tout s'arrête sous « moins de mouvement ». La **rayure pixel** (4 px de points en accent en Nuit, rien en
  Neutre) passe sous les titres de zone et sous l'onglet actif du rail. Les fenêtres de lily.app prennent le cadre du
  Studio par `theme { window { … } palette { … } }` dans app.flet.
  Polices : Inter, Instrument Serif, JetBrains Mono, avec Segoe UI, Georgia et Cascadia Mono en repli (aucune n'est
  embarquée). Icônes au trait de 1,7.
- `src/gen/` est écrit par `lily` (ne pas l'éditer) mais versionné, pour que le Studio se construise sans lancer
  `lily`.
- Tests : `hote_test.flet` (les modes viennent des plugins, retirer un dossier de plugin retire son mode sans
  erreur, changer de mode garde la sélection, le thème va à chaque module, les clés gardées se relisent) et
  `fenetres_test.flet` (chaque section de chaque feuille s'ouvre par `openOn(pile, cible)` à son adresse, et se
  rouvre depuis cette adresse), `boutons_test.flet` (chaque sorte de bouton a ses sept états, ses animations et leur
  arrêt sous « moins de mouvement », la rayure pixel), `cablage_test.flet` (couloirs, « hors spec », fils, jeu
  d'essai), `fichiers_test.flet` (les réponses de l'hôte à Tadpole pour les fichiers de la démonstration),
  `skills_test.flet` (côtés, familles, filtres et skills appliqués de la Bibliothèque).

Tout ce qui suit, sauf le Câblage et le Code par Tadpole, est une **maquette sur données de démo** : les écrans
montrent le projet `boutique-demo` et ne lisent ni n'écrivent les sources d'un projet. L'état par tâche et face aux
critères MVP de la spec est dans [docs/avancement.md](docs/avancement.md).

## Le mode Spec

Le mode de Kassina. Tant que Kassina n'est pas une dépendance de `project.pad` (docs/decisions.md, D1), l'espace
montre une attente (« Spec arrive avec Kassina », `src/kassina_attente.fletx`) qui garde le dernier élément choisi par
l'hôte. Le branchement est déjà celui de Tadpole et porte les noms du module spec de Kassina (`KassinaSpec`,
`fromHost`, `onModuleMessage`, `provide`) : le jour venu, `include kassina.spec as ka;` et la dépendance suffisent
(992953b5).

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
- `kassina.regles` (mode Spec) : `ka.KassinaRegles`, l'attente de Kassina tant que son paquet n'est pas une dépendance
  (la fenêtre `kassina.regles` de Kassina montre déjà les problèmes de hyla sur la spec).

## Ce qui reste à brancher

- **Tadpole depuis un clone frais.** `project.pad` dépend de `../../tadpole-726d2eb/tadpole/app`, un dossier extrait
  par `git archive HEAD tadpole hyla` de frog-graph qui n'existe que sur la machine de build (`H:/lf-build`) ; Tadpole
  y prend hyla par `../../hyla`. Un clone frais du dépôt ne résout pas
  le Studio. C'est le défaut que D1 voulait éviter (docs/decisions.md) ; il faut un emplacement de Tadpole que tout
  clone peut avoir.
- **Kassina.** Le mode Spec montre une attente ; le paquet kassina n'est pas encore embarquable (D1, ce qui lui
  manque) et l'IA du Studio passera par lui (D2).
- **Les données réelles.** Design, Serveur, Publier, la Bibliothèque appliquée et le Code écrivent ou montrent
  boutique-demo ; aucun ne lit le projet ouvert ni n'écrit dans ses sources. Le Câblage par Tadpole attend l'export
  du graphe (D3).
- **Les messages des modules vers l'hôte** passent par `depuisModule(from, message)` (ecrans.fletx, `receive` de
  hote.flet) : `open-file` passe en mode Code et y envoie `open`, `selection-changed` devient la sélection et va aux
  autres modules, `request-overlay` ouvre la fenêtre par le `request` généré. `proposal-ready` et `run-status` sont
  seulement gardés (`heard`).
- **Le cadre des fenêtres.** Le cadre, l'en-tête, la navigation des feuilles, la palette et le voile sont dessinés par
  lily.app avec ses styles générés (classes atomiques en `lf-base`) : `studio.moss` ne peut pas les restyler (ses
  règles de page sont en `lf-elements`, sous toute classe, et MOSS n'a pas `!important`). Ils suivent Nuit et Neutre
  par `data-theme` et le thème `#c3e46a`, mais gardent le rayon de 14 px, le titre de 16 px et un voile sans flou ;
  le rayon 24, le fond à halos et le flou de 6 px demandent que lily.app accepte des styles d'app (fil Froglet).
- **Aperçu** : le bouton de la barre du haut n'a toujours pas d'action (l'aperçu du Design est dans son canevas).
  **Publier** ouvre sa fenêtre mais joue la chaîne sans rien construire ni envoyer. L'anneau d'avancement montre des
  chiffres de démonstration.
- Les six plugins d'exemple de la fenêtre Plugins n'existent pas, et rien n'installe un plugin tiers ; les rôles
  sont déclarés mais aucune fenêtre n'en dépend encore.
- L'hôte natif de LilyFrame n'est pas essayé : le build vérifié est le web.

## License

LilyFrame Studio comes with the same three licensing options as LilyFrame: AGPL-3.0-only, Community or Enterprise. See
[the licensing options](../LICENSE) and [the exceptions](../LICENSES/EXCLUSIONS.md).
