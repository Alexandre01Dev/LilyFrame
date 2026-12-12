# Démo lily.router

Un routeur et rien d'autre : cinq routes, une garde, des liens et le bouton Retour. Les vues sont dans
`src/views.fletx` ; `src/demo.fletx` les montre dans un navigateur, `src/demo.native.fletx` dans l'hôte natif de
LilyFrame (la même page sans `App`, qu'une bibliothèque C ne peut pas exporter).

```
frog install                                # lily.router, par chemin
frog test ../../packages/lily.router        # 25 tests du paquet (VM)
frog build --target web . -o <dossier>      # le site pour un navigateur : src/demo.html
frog build --lib src/demo.fletx --shared    # la logique en C pour FrogLight : dist/demo.html et dist/.lily/froglet/demo.dll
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

`tests/router.spec.ts` parcourt la démo dans FrogLight (garde, connexion, paramètres, Retour, page introuvable), sur
la logique compilée en C ou sur le site web :

```
froglight --site dist --page demo.html --grant froglet-native --test tests/router.spec.ts
froglight --site <dossier web> --page src/demo.html --test tests/router.spec.ts
```

Il faut `FROG_ENGINE`, et pour le site web le pont JS (`FROG_JSBRIDGE`).

## Sur chaque backend

Le paquet est vérifié sur la VM (`frog test`), l'IL et le C (`frog run <fichier>_test.flet --il|--native --entry
<test>`), le build web dans Edge, et la démo dans FrogLight avec sa logique en C comme en JavaScript. Deux défauts
du backend C de frog 0.1.2 sont contournés dans le paquet : les chaînes de std.json ne s'y lient pas (un caractère
hors ASCII est fait par `fromUtf8`, et par std.json sur le web seulement, avec `@platform(web)`), et il n'affecte pas
encore un élément d'une liste de records par son indice. Un troisième reste : `frog run --native` ne lie pas
std.dom, donc `router_test.flet` ne tourne en C que par la démo, compilée en bibliothèque.
