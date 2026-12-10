# Avancement du Studio (plan V4 à V6)

État au 2026-12-10, relevé sur LilyFrame main c1a5bc44. Deux mots, à ne pas confondre :

- **réel** : le Studio agit sur un vrai module ou un vrai fichier (Tadpole embarqué, l'hôte, les manifestes de
  `studio/plugins`) ;
- **maquette sur données de démo** : l'écran est construit et interactif, mais il montre `boutique-demo`, un
  catalogue ou une chaîne jouée ; rien n'est lu dans un projet de l'utilisateur ni écrit dans ses sources.

Les tâches V4 à V6 peuvent continuer d'avancer sur la branche `studio-next` : ce tableau ne compte que ce qui est
fusionné dans main. Ce qui y avance est relevé au fil de ses fusions.

| Tâche | État | Commits (main) | Ce qui est là | Ce qui manque |
|---|---|---|---|---|
| Modules dans les modes | fait, réel | 81dba02c | L'hôte branche un composant par module (`brancher`, `viewModule`) et écoute ses messages (`depuisModule` / `receive`). | Kassina : D1, D2. |
| t-v4-cablage | fait ; réel par Tadpole, jeu d'essai en repli | 7b2a959d, 6ea9e86c | Quatre couloirs, « hors spec », clic vers la spec (7b2a959d, graphe d'essai tiré du code du Studio). Depuis 6ea9e86c, le mode montre `TadpoleStudio` (paquet tadpole par chemin) ; le dessin de l'hôte ne sert que si Tadpole n'est pas branché. | Export du graphe par Tadpole pour un projet (D3) ; la dépendance de chemin (voir plus bas). |
| t-v4-code | partiel | 6ea9e86c | `CodeView` de Tadpole branché pour le mode Code ; `open-file` du Câblage y ouvre le fichier ; l'hôte répond à `info`, `text`, `write` pour les fichiers de boutique-demo (`src/fichiers.flet`, écritures gardées en mémoire le temps de la page). | Les fichiers du projet ouvert, l'écriture sur disque, l'aller-retour vers le canevas. |
| t-v5-presets | fait en maquette | 1fcec0dc, 2a0c89fd | Bibliothèque UX / UI : 435 presets, 36 lois, 93 effets (catalogue `studio/catalogue/{ux,ui}.json`, lu par `src/catalogue.flet`, `src/skills.flet`), recherche, familles, vignettes animées, fenêtre au format de la maquette. | Appliquer un preset à une vraie page `.flet`. |
| t-v5-lois-ux | fait en maquette | 1fcec0dc, 2a0c89fd | Les 36 lois dans la Bibliothèque ; « lois UX à revoir » dans l'inspecteur du Design (page de démo). | Vérification des lois sur un document réel ; corrections proposées par l'IA (D2). |
| t-v5-design | fait en maquette | bcd80303, 88ad5183, b0f45d54 | Pages et calques, canevas façon Figma (pan, zoom, Ajuster, cadres Bureau / Tablette / Mobile), inspecteur Style / Données / Spec / Accès, assistant de design ; banc de mesure contre les maquettes figées (en pause). La page montrée est Commandes de boutique-demo. | Ouvrir un `.flet`, son arbre, l'écriture dans la source (spec §4, §8). |
| t-v5-ia-design | en attente de Kassina | bd7181fa (992953b5) | Le mode Spec montre l'attente « Spec arrive avec Kassina » ; `kassina_attente.fletx` porte les noms du module spec de Kassina (`KassinaSpec`, `fromHost`, `onModuleMessage`, `provide`) ; le plugin kassina est en `runtime = "froglet"`. | Kassina embarquable (D1) ; l'IA passe par Kassina (D2). |
| t-v5-serveur | fait en maquette | 7651e4f2 | Mode Serveur sur boutique-demo : connecteurs, migrations, charge, sauvegardes ; architecture en quatre couloirs (Front, API, Tâches de fond, Données) par environnement ; contrat, canari, coût, secrets ; inspecteur du service. | Un vrai projet, de vrais connecteurs. |
| t-v6-export | maquette | efd37990, 7651e4f2 | Fenêtre Publier (efd37990) : Recette ou Prod, six cibles, vérifications, chaîne compiler / tester / empaqueter / envoyer avec journal. **Rien n'est envoyé : la chaîne est jouée.** Export d'un service seul dans l'inspecteur du mode Serveur (7651e4f2), lui aussi joué. | Brancher la chaîne sur `frog build`, `lilyframe serve` et le rapport par route (spec §7). |
| t-v6-montee-charge | maquette seulement | 7651e4f2 | Compteurs de charge, « prêt à monter en charge » par service, déploiement progressif (canari), dans le mode Serveur. | Tout le réel. |
| t-v6-briques | non trouvé | — | Seulement `src/skills.flet` (les skills de la Bibliothèque) et le paquet frogpkg « Paiement » cité comme cible dans Publier. | La tâche entière. |
| t-v6-plugins | fait ; fenêtre réelle pour les modules embarqués, exemples marqués | dfd11dbb | Fenêtre « Modules et plugins » : les cinq modules embarqués lus dans `studio/plugins` (vrais manifestes), six plugins d'exemple marqués comme tels ; fiche (capacités, manifeste, dépendances, permissions, isolation, mises à jour) ; désactiver un module embarqué retire son mode du rail. | Installer un plugin tiers ; les six exemples n'existent pas. |

Autres fusions du Studio : coquille 96ecd8d0 et coque des maquettes 5bac00cb ; l'adresse ouvre un mode et `?theme=`
force le thème 79bcf0f8 ; boutons vivants et rayure pixel 5e166e75 ; panneaux par mode et inspecteur par sélection
73fdc2fb, 256edcd8, Tadpole par un chemin relatif 55c2c0bd ; manques du Studio dans lily.app (thèmes par variante,
cadre des fenêtres, `send` / `broadcast`, `openOn`, dégradés MOSS) 6c77fabe ; MOSS : une feuille sans variante sort
aussi dans ses couches `@layer` 5340ef92. La variante factice de `kassina_attente.moss` est déjà retirée (d5fc3183,
dans b0f45d54) ; elle ne doit pas revenir tant que le `frog` qui construit le Studio embarque un LilyFrame ≥ 5340ef92.

## Face aux critères MVP (docs/studio-spec.md §8)

Aucun des 17 critères n'est atteint au sens de la spec : il n'y a pas de canevas sur un `.flet`, pas d'aller-retour
vers la source, pas d'`OperationLog`, pas de collaboration, pas de propositions d'IA. Ce qui est fusionné, ce sont des
maquettes sur données de démo.

| # | Critère (résumé) | État | Ce qui existe |
|---|---|---|---|
| 1 | Ouvrir un `.flet`, son arbre, le rendre sur le canevas en natif | non | Canevas du Design sur la page de démo, build web seulement. |
| 2 | Sélection canevas et arbre synchronisées | maquette | Calques et canevas du Design choisissent le même calque, sur la démo. |
| 3 | Propriétés Tier 1 éditables, générées depuis le registre, canevas à jour | maquette | Inspecteur Style / Données / Spec / Accès écrit à la main, pas depuis le registre. |
| 4 | Insérer, déplacer, réparenter, supprimer par glisser, avec aimantation | non | — |
| 5 | Chaque édition réécrite dans la source en gardant la mise en forme | non | — |
| 6 | Nœuds dynamiques montrés comme tels, Code ouvert à leur expression | non | `open-file fichier:ligne` ouvre le Code depuis le Câblage, pas depuis le canevas. |
| 7 | Édition dans le Code rechargée dans le canevas sans perdre la sélection | non | L'éditeur écrit en mémoire (`fichiers.flet`), le canevas ne relit rien. |
| 8 | Annuler / rétablir par `OperationLog` | non | — |
| 9 | Éditer un jeton et voir chaque usage changer | non | — |
| 10 | Trois points de rupture côte à côte, édition par point de rupture | maquette | Bureau / Tablette / Mobile, Bureau et Mobile côte à côte ; pas d'édition par point de rupture. |
| 11 | Aperçu Design, Preview et Browser (`lilyframe serve`) | non | Le bouton Aperçu de la barre n'a pas d'action. |
| 12 | Proposition d'agent en fantôme, accepter / rejeter par morceau, une `CompositeOperation` | maquette | Assistant de design avec une proposition à valider ou rejeter, sur la démo ; rien n'est appliqué au document. |
| 13 | Lot invalide rejeté entier, diagnostic renvoyé au modèle | non | — |
| 14 | Proposition périmée invalidée | non | — |
| 15 | Deux Studios sur la même page, présence et annulation par auteur | non | — |
| 16 | Publier `dist/` avec le rapport par route et l'accessibilité | maquette | Fenêtre Publier : chaîne jouée, rien n'est construit ni envoyé. |
| 17 | Tout dans le build navigateur, l'agent par un proxy | non | Le build web existe ; il n'y a pas d'agent (D2). |

## Points ouverts

- **Le Studio ne se résout pas depuis un clone frais.** `studio/project.pad` dépend de
  `tadpole { path = "../../tadpole-1012c87/tadpole/app" }`, un dossier extrait qui n'existe que sous `H:/lf-build`.
  Cela contredit D1 (« une jonction … casserait tout clone frais » : un chemin hors du dépôt fait de même). Il faut un
  emplacement de Tadpole que tout clone peut avoir (sous-module, paquet publié, ou chemin documenté).
- Kassina n'est toujours pas embarquable (D1) ; le mode Spec attend.
- Le bouton Aperçu de la barre du haut est sans action ; l'anneau d'avancement montre des chiffres fixes.
