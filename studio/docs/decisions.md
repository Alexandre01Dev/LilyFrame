# Décisions du Studio

Une décision par entrée : la question, ce qui a été choisi, pourquoi, et ce qui reste ailleurs.

## D1 — Brancher Tadpole et Kassina dans les modes (2026-12-10, feat/studio-modules)

**Question.** Les modes Spec (Kassina), Câblage (Tadpole, vue Wires) et Code (éditeur Tadpole) doivent montrer le
composant du module, par une dépendance de chemin dans `studio/project.pad`.

**Constaté.**
- `frog` refuse la dépendance : « The package 'tadpole' … declares no 'version' in its project.pad » (pareil pour
  `frogspawn`). Les deux sont des `project` d'application, sans `version` ni `froglet`.
- Un paquet de chemin résout ses modules depuis sa racine, pas depuis `sources = "src"` : les `include app.store`,
  `model.*`, `views.*` de Tadpole et Kassina ne se lisent que si `app/`, `model/`, `views/`… sont à la racine du paquet.
  `sources` hors du projet est refusé (« must be a relative folder inside the project »).
- Sonde locale, non gardée : avec un `project.pad` versionné et des jonctions vers `src/*`, `WiresView` (Tadpole) et
  `Structure` (Kassina) compilent ensemble dans le Studio. Le langage n'est donc pas l'obstacle : la forme des paquets l'est.
- Les deux vues lisent leurs données par le canal `api` vers leur serveur (pond, `frogspawn serve`) ; le Studio n'a
  pas ce canal : montées telles quelles, elles resteraient vides.
- Aucun n'a de `lily.plugin.toml`, ni n'écoute `HostMessage`, ni n'émet `ModuleMessage`. Tadpole n'exporte que
  `start()` (`applyTheme` est privé) ; la branche tadpole-parity porte du travail non commité.

**Choisi.** Pas de jonction, pas de copie des sources dans studio/ (une copie serait une fourche, une jonction ne se
commite pas et casserait tout clone frais). L'hôte est prêt de son côté : `brancher(module, vue)`, `viewModule`,
`depuisModule` / `receive` (open-file → Code, selection-changed → sélection). Les trois modes gardent l'état vide, les
plugins restent `runtime = "data"`.

**Ce qui manque, par module.**
- Tadpole : `version` et `froglet` dans `project.pad` ; ses sources à la racine du paquet (ou `frog` qui suit
  `sources` pour un paquet de chemin) ; un composant exporté par vue (`WiresView` l'est, l'éditeur de code non) qui
  marche sans `start()` ; `applyTheme` exporté ou un `listen` sur `HostMessage.Theme` ; ses données par une interface
  que l'hôte fournit au lieu du seul canal `api` ; `open-file` émis au double clic ; un `lily.plugin.toml`
  (`runtime = "froglet"`, `module = "…"`) ; un commit propre de tadpole-parity.
- Kassina : les mêmes points de paquet (`version`, `froglet`, racine) ; un composant principal exporté (aujourd'hui
  `start()` monte la page entière) ; `listen` sur theme, locale, select, focus ; `selection-changed` et `open-file`
  émis ; ses données sans `frogspawn serve` ou par l'hôte ; un `lily.plugin.toml`.
