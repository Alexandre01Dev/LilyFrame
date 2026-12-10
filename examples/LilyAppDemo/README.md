# Démo lily.app

Une app LilyFrame déclarée dans `app.flet` (`use lily.app;`) : un espace de travail qui ne change jamais de page,
et au-dessus une pile de fenêtres — la feuille **Paramètres** (Compte, Facturation réservée aux admins, Apparence,
Notifications, avec recherche), le dialogue **Confirmer** (rend un `Bool`), le tiroir **Partage** (rôle `membre` et
prédicat Froglet `estProprietaire(projet)`) et la palette **Commandes** (Ctrl+K).

```
frog install --allow-capability fs        # lily.app, par chemin
frog x lily gen                            # app.flet + locales/*.json + src/ -> src/gen (vérifié d'abord)
frog build --target web .. -o <dossier>    # le site : src/demo.html
```

`src/gen` est généré (ne pas l'éditer) mais versionné, pour que la démo se construise sans lancer `lily`.
`lily` refuse d'écrire si quelque chose est faux : rôle inconnu, adresse en double, texte manquant dans une langue
ou aux arguments différents, thème sous le contraste AA, plus de 7 sections (loi de Hick), cible cliquable sous
24 px (Fitts), deux boutons principaux dans un composant (Von Restorff) ; chaque règle UX se lève par
`@allow(ux.hick, reason: "…")`.

Dans les composants, tout est typé : `open(Parametres.Facturation)` (une section inconnue ne compile pas),
`open(Confirmer(message: "…"), fun(oui: Bool): Void { … })`, `signIn("ada", [Role.Membre])`, `t.workspaceFiles(3)`.

`frog x lily check` vérifie sans écrire. `frog x` trouve la commande `lily` dans le dossier de lily.app (dépendance par
chemin) depuis Froglet main 68c04379 ; avec un frog plus ancien, `frog run` sur un fichier qui appelle
`lily.app.main(cli.args())` fait la même chose.

Dans le navigateur, l'adresse de la pile est le fragment de la page : ouvrir Paramètres mène à
`demo.html#/parametres/compte`, le bouton Retour du navigateur ferme la fenêtre du dessus, et un lien (ou un
rechargement) vers `#/parametres/notifications` rouvre la feuille à cette section. Il faut un Froglet qui a
l'historique de std.dom (main 3ca50a21) ; l'hôte natif de LilyFrame ne tient pas encore d'historique, ses fenêtres
s'y ferment comme avant (Échap, ✕, le voile).

## Plugins

Chaque sous-dossier de `plugins/` qui contient un `lily.plugin.toml` est lu par `lily` et fusionné dans l'app :

- `plugins/notes` est un plugin Froglet (`[plugin]`, `runtime = "froglet"`, `module = "plugins.notes"`). Il ajoute :
  - le tiroir **Notes** (`/notes`, réservé au rôle `membre`) ;
  - une section **Notes** dans Paramètres (réservée à `admin`) ;
  - la commande `notes.open` dans la palette.

  Ses composants sont dans `src/plugins/notes.fletx` et ses textes dans `plugins/notes/locales`.

  Son bouton « Voir la facturation » demande la fenêtre à l'hôte (`RequestOverlay`), et la règle de la fenêtre décide : un membre est refusé, un admin la voit.
- `plugins/graphe` est un module de données (`[module]`, `runtime = "data"`). Il apporte un mode, un panneau et une commande vers Paramètres › Apparence.

  Ses clés que lily ne lit pas (`presets`, `canvas.overlays`, `flux.nodes`) sont gardées telles quelles. L'hôte les retrouve dans `plugins()`.

Un plugin passe les mêmes contrôles que l'app :
- ses rôles doivent être ceux de l'app, et chaque rôle qu'il utilise doit être déclaré dans `[permissions] roles` ;
- ses adresses doivent être uniques ;
- ses textes doivent exister dans chaque langue ;
- ses sections doivent aller dans une feuille de l'hôte ;
- ses commandes doivent ouvrir une fenêtre ou une section qui existe ;
- les lois UX s'appliquent à lui aussi.

Une erreur est signalée dans son propre fichier.
