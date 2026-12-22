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

**Suite (2026-12-10).** Les modules sont branchés : Tadpole et Kassina sont des plugins `runtime = "froglet"` ;
le paquet tadpole est une dépendance par chemin et donne `TadpoleStudio` au Câblage et `CodeView` au Code (6ea9e86c) ;
Kassina est branché sur une attente aux mêmes noms que son module spec (992953b5). Réserve : `project.pad` pointe vers
`../../tadpole-1012c87/tadpole/app`, qui n'existe que sous `H:/lf-build` ; un clone frais ne résout donc pas le Studio,
ce que le choix ci-dessus voulait justement éviter. Point ouvert.

## D2 — L'IA du Studio passe par Kassina (2026-12-10, consigne d'Alexandre relayée)

**Question.** Comment le Studio appelle-t-il l'IA (IA de design, corrections des lois UX, briques) ?

**Choisi.** Le Studio n'écrit aucune couche IA : pas de client de fournisseur, pas de liste de modèles, pas de clés
dans studio/. Toute demande IA part vers le module Kassina comme une proposition d'ensemble ; la réponse revient en
`proposal-ready`. Kassina parle à son cœur et à ses fournisseurs (Claude Code par ACP, Vibe, OpenCode, LM Studio,
Ollama, Gemini), alignés sur ceux d'InTrain. La section IA des Paramètres montera `KassinaReglagesModeles`.

**En attendant que Kassina soit embarquable** (D1) : l'hôte garde le contrat (une demande vers le module IA, l'état
« aucun modèle connecté » avec un bouton vers ces réglages) et un faux module de test. Rien d'autre.

## D3 — Le Câblage dessiné par l'hôte, sur un graphe au format de Tadpole (2026-12-10, feat/studio-cablage)

**Question.** Le mode Câblage montre quatre couloirs (spec, frontend, backend, données) dont les fils sont les appels
et lectures que Tadpole tire du code, plus les liens « réalise » de la spec. Tadpole n'est pas embarquable (D1), et
sa vue Wires montre un fichier ou un symbole, pas des couloirs.

**Choisi.** L'hôte dessine les couloirs (src/cablagevue.fletx) à partir d'un graphe JSON qu'il lit et vérifie
(src/cablage.flet) : `{"nodes": [{id, lane, label, kind, file, line, spec?}], "wires": [{from, to, kind}]}`, `kind`
∈ call | read | realise. C'est la forme que Tadpole doit exporter ; elle reprend `WNode` (file, line, kind) et y ajoute
le couloir et l'élément de spec. Le graphe montré est un jeu d'essai tiré du code du Studio lui-même
(src/cablage_essai.flet), dont un test vérifie que chaque ligne déclare bien son nœud ; un bandeau le dit sur la page.

- Un clic sur un nœud de code éclaire son élément de spec et en fait la sélection de l'hôte (les modules la
  reçoivent) ; un nœud sans spec porte « hors spec » (bordure pointillée, compteur en haut).
- Un double clic envoie `open-file fichier:ligne` comme Tadpole le ferait : l'hôte passe en mode Code (t-v4-code).
- Les liens « réalise » restent discrets tant qu'aucun nœud n'est choisi : un par nœud, ils couvriraient tout.

**Ce qui manque à Tadpole.** Une commande (`pond wires --json` ou une op du canal `api`) qui exporte ce graphe pour
un projet : couloir de chaque nœud (front = .fletx et vues, back = .flet hors modèle, données = stores, fichiers,
tables), appels et lectures, et le lien vers l'élément de spec (lu dans la spec Kassina, `realise`). Puis l'envoi au
Studio par l'hôte (message ou composant), à la place du jeu d'essai.

## D4 — Un éditeur neuf, sur le texte du projet (2026-12-22, studio-redesign)

**Question.** L'espace de travail de `studio/src` montre des données d'essai. Faut-il le brancher, ou repartir ?

**Choisi.** Un projet neuf, `studio/editor/`, sans dépendance. Le document est le texte du projet lui-même : un nœud est
un morceau de la source, une opération est une liste de changements de texte, annuler applique l'inverse. L'historique
est donc celui de l'éditeur (`core/history.flet`), pas l'`OperationLog` C# : aucun C# n'est nécessaire. L'ancien espace de
travail reste en place, inchangé.

**Reste ailleurs.** Retirer l'ancien espace de travail est une décision du propriétaire.

## D5 — Un flux est une fonction Froglet (2026-12-22, studio-redesign)

**Question.** Où vivent les blocs et les flux façon n8n : dans un format à part, ou dans le code ?

**Choisi.** Dans le code. Un flux est la fonction de `src/flows/<nom>.flet`, déclarée dans `lily.connector.toml`
(`[flow.<nom>]`, avec ce qui le lance). Blocs, fils et code sont trois vues du même texte. Ce que les blocs ne savent pas
dire reste un bloc de code. Les places dans la vue en fils viennent du code et ne sont pas gardées.

**Reste ailleurs.** `std.http` ne s'exécute pas avec le `frog` compilé par lui-même : les flux tournent dans un petit
serveur Node que la publication écrit à côté du site (`dist-server/`).

## D6 — Tadpole et Kassina : leurs idées et leurs formats, pas leurs programmes (2026-12-22, studio-redesign)

**Choisi.** Le cahier lit et écrit le dossier `spec/` au format de Kassina, et le code cite une demande par
`// spec: <id>`. La vue en fils reprend l'idée de Tadpole. Aucun des deux n'est requis (D1 dit ce qui empêche de les
embarquer).

**Reste ailleurs.** Les preuves de Kassina, et les appels que Tadpole tire de tout un projet.

## D7 — L'assistant passe par les opérations de l'éditeur (2026-12-22, studio-redesign ; remplace D2 pour l'éditeur)

**Choisi.** Le lanceur parle au modèle, l'éditeur juge la réponse. Une réponse est un lot d'opérations typées, refusé en
entier s'il contient une faute, construit pour de vrai avant d'être montré. L'appel à Claude est fait en HTTP simple, sans
le SDK : une dépendance demande l'accord du propriétaire. L'assistant n'écrit pas de logique (spec §5.2) : il relie un
élément à une fonction ou à un flux qui existe.
