# Démo lily.router

Un routeur et rien d'autre : cinq routes, une garde, des liens et le bouton Retour, dans `src/demo.fletx`.

```
frog install                                # lily.router, par chemin
frog test ../../packages/lily.router        # 25 tests du paquet (VM)
frog build --target web . -o <dossier>      # le site : src/demo.html
```

- `/` et `/docs/{*path}` sont ouverts ; `/docs/guide/routeur` donne `path = "guide/routeur"`.
- `/reservations` et `/reservations/{id:int}` passent par la garde `mustSignIn` de l'app : sans utilisateur, elle
  redirige vers `/login?next=<adresse>`, et le bouton « Se connecter » y renvoie. `/reservations/abc` n'est pas
  une route (`int` refuse les lettres) : la page introuvable s'affiche.
- Le routeur ne connaît ni utilisateur ni rôle : une garde est une fonction `fun(Match): Decision`
  (`Allow`, `Redirect(adresse)` ou `Block`), ajoutée avant `startRouter`.
- L'adresse vit après `#` (mode `Hash`, par défaut) : la page marche depuis un fichier, sur un hébergement statique
  et dans FrogLight. `routerMode(Mode.Path)` prend le vrai chemin (le serveur doit répondre la page à chaque chemin),
  `routerMode(Mode.Memory)` garde l'adresse dans le routeur seul (tests).

`tests/router.spec.ts` parcourt la démo (garde, connexion, paramètres, Retour, page introuvable) dans FrogLight,
le site construit ci-dessus servi par `--site` :

```
froglight --site <dossier> --page src/demo.html --test tests/router.spec.ts
```

Il faut le pont JS (`FROG_JSBRIDGE`) et `FROG_ENGINE`. Les sélecteurs sont préfixés par `main` : le pilote de test
de FrogLight compte aussi les éléments des `<template>` de la page, et `#title` y figure deux fois.
