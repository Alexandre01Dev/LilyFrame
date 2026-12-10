# LilyFrame Studio

LilyFrame Studio, the visual builder for LilyFrame documents, lives in this folder. Its specification is
[docs/studio-spec.md](../docs/studio-spec.md). What exists today is the **shell** (V4, « hôte de modules »): a
workspace that never changes page, whose modes come from the modules it carries, written on
[lily.app](../packages/lily.app) exactly as [examples/LilyAppDemo](../examples/LilyAppDemo) is.

## Ce qui existe

- `app.flet` (`use lily.app;`) : l'app **Studio**, rôles `proprietaire` et `membre`, thème vert `#2c6248`, locales
  `fr` et `en`, shell `header Entete; sidebar Navigation; main Espace; aside Inspecteur;`, et au-dessus :
  - la feuille **Bibliothèque** `/bibliotheque` (Presets, Lois UX `/bibliotheque/lois-ux`, Combinaison) ;
  - la feuille **Modules** `/modules` (Installés, Plugins) ;
  - la feuille **Paramètres** `/parametres` (Apparence, Raccourcis) ;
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

- `src/ecrans.fletx` : l'en-tête (logo, « LilyFrame Studio », un onglet par mode construit depuis `plugins()` —
  jamais écrit en dur —, l'onglet actif souligné de 2 px ; à droite quatre boutons icône de 44 px qui ouvrent
  Bibliothèque, Modules, Paramètres et la palette), la barre latérale (les modules installés ; un clic choisit leur
  mode), l'espace (le panneau du mode actif : tant qu'un module n'a pas de composant Froglet, un état vide — icône
  dans une tuile, « <Module> sera branché ici », une ligne d'explication —, jamais une zone blanche), l'inspecteur
  (la sélection, trois éléments `e-…` de démonstration, le mode actif et le dernier message envoyé aux modules), et
  le contenu des trois feuilles.
- `src/hote.flet` : l'hôte sans le DOM. Les modes viennent de `plugins()` ; le mode demandé retombe sur le premier
  quand son module a disparu ; la sélection vit dans l'hôte, changer de mode la garde et la renvoie au module du
  nouveau mode (`HostMessage.Focus` puis `HostMessage.Select`) ; le thème (`HostMessage.Theme`, clair « Atelier »,
  sombre « Graphite ») et la langue (`HostMessage.Locale`) vont à tous les modules. Un module branché s'abonne par
  `listen(hote, id, fun(HostMessage): Void)`.
- `src/studio.moss` : le style du Studio (page `#f6f8f7`, barre latérale `#edf1ef`, cartes blanches bordées
  `#d6ddd9` au rayon de 14 px, texte `#1d2b24` / `#56635c`, accent `#2c6248` ; sombre : page `#171717`, cartes
  `#232323`, texte `#ebebe7`, accent `#d5be8b`), icônes au trait de 1,6.
- `src/gen/` est écrit par `lily` (ne pas l'éditer) mais versionné, pour que le Studio se construise sans lancer
  `lily`.
- Tests : `hote_test.flet` (les modes viennent des plugins, retirer un dossier de plugin retire son mode sans
  erreur, changer de mode garde la sélection, le thème va à chaque module, les clés gardées se relisent) et
  `fenetres_test.flet` (chaque section de chaque feuille s'ouvre par son nom typé à son adresse, et se rouvre depuis
  cette adresse).

## Lancer

Il faut un `frog` construit avec le MOSS de LilyFrame (`Froglet.Moss`) et `frog x` (Froglet main 68c04379 ou après) :

```
frog install --allow-capability fs        # lily.app, par chemin
frog x lily gen                            # app.flet + locales + plugins + src -> src/gen (vérifié d'abord)
frog test                                  # hote_test.flet, fenetres_test.flet
frog build --target web -o <dossier>       # le site : <dossier>/src/studio.html
```

Servir `<dossier>` par un serveur statique quelconque et ouvrir `src/studio.html` ; les feuilles ont leur adresse en
fragment (`studio.html#/bibliotheque/presets`), le bouton Retour ferme la fenêtre du dessus.

Retirer un module : supprimer son dossier de `plugins/`, puis `frog x lily gen`. Son onglet et sa ligne dans la barre
latérale disparaissent ; si son mode était actif, l'hôte revient au premier.

## Ce qui reste à brancher

- **Les composants des modules.** Aucun module n'a encore de code : leurs modes affichent l'état vide. Un module
  Froglet (`[plugin]`, `runtime = "froglet"`, `module = "…"`) apportera son panneau ; il restera à dire dans `Espace`
  quel composant dessiner pour quel mode, et à l'abonner aux messages de l'hôte avec `listen`.
- **Les messages des modules vers l'hôte** (`ModuleMessage` : `SelectionChanged`, `OpenFile`…) : seul
  `RequestOverlay` est traité, par le `request` que lily génère.
- **Le thème Graphite des fenêtres.** lily.app dérive le sombre de la même couleur que le clair (`#2c6248`) : les
  feuilles et la palette, dessinées par lily.app, restent vert sombre en Graphite, alors que les parties du Studio
  suivent le neutre `#171717` / or `#d5be8b`.
- La Bibliothèque › Combinaison et Modules › Plugins ne sont que des textes ; les rôles sont déclarés mais aucune
  fenêtre n'en dépend encore.
- L'hôte natif de LilyFrame n'est pas essayé : le build vérifié est le web.

## License

LilyFrame Studio comes with the same three licensing options as LilyFrame: AGPL-3.0-only, Community or Enterprise. See
[the licensing options](../LICENSE) and [the exceptions](../LICENSES/EXCLUSIONS.md).
