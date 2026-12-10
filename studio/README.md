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
- `plugins/` : cinq modules `[module]`, `runtime = "data"` pour l'instant, chacun avec ses textes dans
  `plugins/<nom>/locales/{fr,en}.json` :

  | Module        | Mode           | Contributions gardées pour l'hôte                         |
  |---------------|----------------|-----------------------------------------------------------|
  | `kassina`     | `kassina.spec` | panneaux `kassina.element`, `kassina.execution`, `kassina.idee` |
  | `lily.design` | `design`       | `presets` (lus par la Bibliothèque)                       |
  | `lily.editor` | `code`         | `editor.languages = ["flet", "fletx", "moss"]`            |
  | `lily.server` | `serveur`      | `data.connectors`, `exporters`                            |
  | `tadpole`     | `cablage`      | —                                                         |

- `src/ecrans.fletx`, à la manière de Kassina : un **rail** à gauche (84 px, sans fond : logo citron vert, un bouton
  par mode construit depuis `railEntries(plugins())` — jamais écrit en dur —, icône au-dessus du libellé, puis Biblio
  et Plugins qui ouvrent Bibliothèque et Modules, puis en bas Réglages et l'avatar) ; une **barre du haut** (60 px,
  sans fond : pilule projet et branche, anneau d'avancement, titre en deux tons, recherche « Ctrl K » qui ouvre la
  palette, Aperçu et Publier) ; des **panneaux de verre** qui flottent (navigation des modules, inspecteur) autour
  d'un espace central sans fond qui montre l'état vide du mode (tant qu'un module n'a pas de composant Froglet) ; et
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
  arrêt sous « moins de mouvement », la rayure pixel).

## Le mode Câblage

Quatre couloirs (spec, frontend, backend, données), dessinés par l'hôte (src/cablagevue.fletx) depuis un graphe JSON
lu et vérifié par src/cablage.flet. Les fils sont les appels, les lectures et les liens « réalise » ; un nœud de code
sans élément de spec est « hors spec ». Clic : l'élément de spec, éclairé et sélectionné. Double clic : `open-file`,
qui passe en mode Code. Le graphe est un jeu d'essai tiré du code du Studio (src/cablage_essai.flet) tant que Tadpole
ne l'exporte pas (docs/decisions.md, D3).

## Lancer

Il faut un `frog` construit avec le MOSS de LilyFrame (`Froglet.Moss`) et `frog x` (Froglet main 68c04379 ou après) :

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

## Ce qui reste à brancher

- **Les composants des modules.** L'hôte sait les montrer : un module Froglet appelle `brancher(module, vue)`
  (ecrans.fletx) et l'espace dessine sa vue pour ses modes à la place de l'état vide (`viewModule`, hote.flet : il
  faut `runtime = "froglet"` et un composant branché). Aucun ne l'est encore : Tadpole et Kassina ne peuvent pas être
  des dépendances de chemin aujourd'hui (docs/decisions.md, D1, liste ce qui leur manque). Les plugins restent
  `runtime = "data"`.
- **Les messages des modules vers l'hôte** passent par `depuisModule(from, message)` (ecrans.fletx, `receive` de
  hote.flet) : `open-file` passe en mode Code et y envoie `open`, `selection-changed` devient la sélection et va aux
  autres modules, `request-overlay` ouvre la fenêtre par le `request` généré. `proposal-ready` et `run-status` sont
  seulement gardés (`heard`).
- **Le cadre des fenêtres.** Le cadre, l'en-tête, la navigation des feuilles, la palette et le voile sont dessinés par
  lily.app avec ses styles générés (classes atomiques en `lf-base`) : `studio.moss` ne peut pas les restyler (ses
  règles de page sont en `lf-elements`, sous toute classe, et MOSS n'a pas `!important`). Ils suivent Nuit et Neutre
  par `data-theme` et le thème `#c3e46a`, mais gardent le rayon de 14 px, le titre de 16 px et un voile sans flou ;
  le rayon 24, le fond à halos et le flou de 6 px demandent que lily.app accepte des styles d'app (fil Froglet).
- **Aperçu et Publier** sont des boutons sans action ; l'anneau d'avancement montre des chiffres de démonstration.
- La Bibliothèque › Combinaison et Modules › Plugins ne sont que des textes ; les rôles sont déclarés mais aucune
  fenêtre n'en dépend encore.
- L'hôte natif de LilyFrame n'est pas essayé : le build vérifié est le web.

## License

LilyFrame Studio comes with the same three licensing options as LilyFrame: AGPL-3.0-only, Community or Enterprise. See
[the licensing options](../LICENSE) and [the exceptions](../LICENSES/EXCLUSIONS.md).
