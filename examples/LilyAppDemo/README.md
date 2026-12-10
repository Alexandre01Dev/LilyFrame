# Démo lily.app

Une app LilyFrame déclarée dans `app.flet` (`use lily.app;`) : un espace de travail qui ne change jamais de page,
et au-dessus une pile de fenêtres — la feuille **Paramètres** (Compte, Facturation réservée aux admins, Apparence,
Notifications, avec recherche), le dialogue **Confirmer** (rend un `Bool`), le tiroir **Partage** (rôle `membre` et
prédicat Froglet `estProprietaire(projet)`) et la palette **Commandes** (Ctrl+K).

```
frog install --allow-capability fs        # lily.app, par chemin
frog run lily.flet --entry run -- gen      # app.flet + locales/*.json + src/ -> src/gen (vérifié d'abord)
frog build --target web .. -o <dossier>    # le site : src/demo.html
```

`src/gen` est généré (ne pas l'éditer) mais versionné, pour que la démo se construise sans lancer `lily`.
`lily` refuse d'écrire si quelque chose est faux : rôle inconnu, adresse en double, texte manquant dans une langue
ou aux arguments différents, thème sous le contraste AA, plus de 7 sections (loi de Hick), cible cliquable sous
24 px (Fitts), deux boutons principaux dans un composant (Von Restorff) ; chaque règle UX se lève par
`@allow(ux.hick, reason: "…")`.

Dans les composants, tout est typé : `open(Parametres.Facturation)` (une section inconnue ne compile pas),
`open(Confirmer(message: "…"), fun(oui: Bool): Void { … })`, `signIn("ada", [Role.Membre])`, `t.workspaceFiles(3)`.

`frog x lily gen` remplacera `lily.flet` quand `frog x` trouvera les commandes d'une dépendance déclarée par chemin
(il ne regarde aujourd'hui que `.frog/packages`).
