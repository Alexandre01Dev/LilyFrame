# Moteurs JS de LilyFrame : QuickJS, V8, JavaScriptCore, Static Hermes (mesures du 2026-12-09)

Branche `lily/js-engines-jsc-hermes` (worktree `lf-wt/js-engines`), ponts compilés depuis le même commit pour les quatre moteurs. FrogLight du 2026-12-06 (celui de Scalpel v4), Direct3D 11, RX 7800 XT. `LFJS_BUDGET_MS=0` et `LFJS_MEMORY_MB=0` pour tous, comme le lanceur VsCompiled. Médianes de 5 passes (Scalpel) et de 3 passes (VsCompiled). Outil : `C:\lf-build\js-engines\bench\run.cjs`, qui lit `FROGLIGHT_TRACE_TIMES`.

Comment lire les colonnes :
- **Prêt** : fin de la dernière image chargée (scripts ou style/mise en page de 2 ms ou plus) après l'ouverture, en ms depuis le lancement.
- **Clic** : du clic scripté à la fin de la dernière image chargée qu'il provoque, en ms. Entre parenthèses, la part des scripts (moteur JS et appels au DOM natif), puis celle de la vue (style et mise en page).
- **Mémoire** : working set / octets privés du processus à la fin, en Mo.

## Scalpel : version JS sur 4 moteurs contre Scalpel v4 natif

Même séquence : ouverture, clic sur « Dark », clic sur « Light », puis « Show a Tracy example » (le travail JS le plus lourd de la page). Sans droit `froglet-native`, la version JS affiche le lecteur de rapports ; la version native (`.fletx` et MOSS, `--grant froglet-native,system`) liste les processus de la machine. Les écrans ne sont donc pas identiques : seuls les clics de thème se comparent directement.

| | Prêt | Clic Dark | Clic Light | Exemple Tracy | Mémoire |
|---|---|---|---|---|---|
| QuickJS | 457 | 83 (29 / 10) | 93 (35 / 7) | 982 (592 / 79) | 26 / 86 |
| V8 | 503 | 80 (28 / 10) | 74 (28 / 6) | **595** (207 / 66) | 27 / 107 |
| JavaScriptCore | 623 | 96 (31 / 10) | 89 (32 / 8) | 854 (300 / 81) | 45 / 462 |
| Static Hermes | 893 | 110 (29 / 12) | 87 (32 / 7) | 1660 (467 / 79) | 23 / 157 |
| Scalpel v4 natif | 1453 (liste des processus : 745 ms) | 183 (67 / 21) | 191 (71 / 20) | n/a | 45 / 71 |

## VsCompiled (version native, FrogLight) sur les 4 moteurs

Dossier de test de 3 fichiers, `--folder-access limited`, l'hôte d'extensions de VsCompiled. Séquence : ouverture, clic sur Recherche, Explorateur, Extensions, Explorateur.

| | Prêt (dont scripts) | Recherche | Explorateur | Extensions | Explorateur | Mémoire |
|---|---|---|---|---|---|---|
| QuickJS | 3512 (1723) | 517 (37 / 11) | 310 (4 / 13) | 363 (96 / 9) | 220 (5 / 15) | 172 / 208 |
| V8 | **2099** (1425) | 394 (36 / 11) | 217 (5 / 9) | 220 (37 / 9) | 232 (2 / 14) | 133 / 375 |
| JavaScriptCore | 3167 (2375) | **266** (18 / 12) | 234 (3 / 12) | 248 (34 / 7) | 197 (3 / 10) | 247 / 1181 |
| Static Hermes | 6668 (6216) | 374 (32 / 11) | 300 (12 / 11) | 927 (132 / 8) | 232 (5 / 11) | 110 / 1331 |

## Ce qu'on en retient

- **Le moteur JS n'explique pas le lag des clics.** Dans VsCompiled, un clic coûte 200 à 500 ms, mais les scripts n'en prennent que 2 à 130 ms et le style/mise en page environ 10 ms. L'image la plus longue d'un clic dure 110 à 290 ms hors scripts et hors vue (dessin, présentation, étapes) : c'est là qu'il faut chercher, avec le fil sur le DOM.
- **V8 reste le meilleur choix général** : démarrage de VsCompiled le plus court (2,1 s contre 3,5 s pour QuickJS) et travail JS lourd le plus rapide (Tracy : 595 ms contre 982 ms pour QuickJS).
- **JavaScriptCore** est proche de V8 sur les clics, plus lent au démarrage (compilation à chaud), et consomme beaucoup plus de mémoire privée (462 Mo sur Scalpel, 1,2 Go sur VsCompiled).
- **Static Hermes** (sans JIT, compilation paresseuse depuis la source) est le plus lent sur le code chaud et au démarrage de VsCompiled (6,7 s). Son intérêt viendrait du bytecode précompilé, que le pont ne gère pas encore.
- **QuickJS** a le working set le plus petit mais un démarrage 1,7 fois plus long que V8 sur VsCompiled.
- **Scalpel v4 natif** démarre plus lentement que la version JS, mais c'est la lecture des processus (745 ms) et un écran plus riche, pas le moteur. Ses clics de thème coûtent 180 ms parce que l'écran a beaucoup plus de lignes.

## Limites connues des ponts JSC et Hermes

- Pas encore : iframes (realms), pont wasm, cache de bytecode, limite mémoire.
- Hermes : pas de budget de temps (l'ABI C n'en a pas), pas de JIT sous Windows.
- JSC : les microtâches passent à la fin de l'appel de l'hôte (JSC les vide quand le verrou du VM est rendu).
- Les liaisons d'import des modules ES sont des copies, pas des liaisons vivantes.
- Le `froglight.exe` de `.tools\lilyframe-next` (2026-11-25) refuse `--grant` : `launch.ps1 -Js jsc|hermes` demande un FrogLight plus récent (`-Tools`).

## VS Code desktop classique (2026-12-10)

VS Code 1.149.0 (Electron), profil neuf réchauffé par un premier lancement, même dossier, mêmes clics que VsCompiled. Les clics ont été pilotés par Playwright et mesurés dans la page, de l'entrée à la dernière image longue (Long Animation Frames) ou à la deuxième image après le clic. Le démarrage a été mesuré sans le lanceur de Playwright, avec les marques `code/*` de VS Code. Pendant ces mesures, la machine était chargée par d'autres compilations (rustc, clang), et les démarrages variaient du simple au triple. Ils ont donc été pris en alternance avec VsCompiled, et seul le meilleur des 3 compte.

| | Démarrage (meilleur de 3) | Recherche | Explorateur | Explorateur (2e) | Mémoire |
|---|---|---|---|---|---|
| VS Code desktop | workbench 3,1 s, extensions 3,4 s | 76 | 29 | 41 | 9 à 11 processus, ~1,35 Go privés au total |
| VsCompiled V8 | 3,8 s (2,1 s la veille, machine calme) | 394 | 217 | 232 | 1 processus, 290 à 375 Mo privés |
| VsCompiled QuickJS | 2,9 s (3,5 s la veille) | 517 | 310 | 220 | 1 processus, ~200 Mo privés |

Le clic sur Extensions n'est pas comparable. VS Code interroge la galerie (1,8 s jusqu'à la dernière image longue, première image à 180 ms), alors que le banc VsCompiled ne donnait pas de réseau.

À retenir : le démarrage est du même ordre. VsCompiled prend 4 à 5 fois moins de mémoire. En revanche, ses clics sont 5 à 8 fois plus lents que dans VS Code, et ce n'est pas le moteur JS (voir plus haut) : c'est le rendu et la présentation de FrogLight.
