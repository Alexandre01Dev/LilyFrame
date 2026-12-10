# Essais Edge du Studio

Ces essais pilotent le Studio construit (`frog build --target web -o H:\lf-build\studio-next`) dans Edge, comme
un utilisateur.

1. Lancer `node serve-studio.mjs`. Il sert `RACINE` (par défaut `H:\lf-build`) sur `127.0.0.2:8766`, une origine que
   `lily-run.mjs` admet.
2. Lancer `node dfig.js`, avec `NODE_PATH` qui mène à playwright-core (ici `H:\lf-build\pw-tools\node_modules`) :
   il vérifie le Design façon Figma (12 vérifications).

Les captures vont dans `CAPTURES`.

N'utilisez pas `python -m http.server` pour ces essais : sa file d'attente ne garde que 5 connexions. Au chargement
à froid, le Studio en ouvre une quinzaine d'un coup, et Windows refuse les suivantes. La page reste alors vide,
environ un passage sur cinq.

Chaque vérification attend l'état réel plutôt qu'un délai : le Studio rend au tour suivant d'un clic, pas pendant
le clic.
