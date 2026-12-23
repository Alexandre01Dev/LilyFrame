# Avancement du Studio

État au 2026-12-22, sur la branche `studio-redesign-f50a55`. Il parle du nouvel éditeur, `studio/editor/`, qui ouvre un
vrai projet. L'ancien espace de travail (`studio/src/`) est inchangé ; son tableau du 2026-12-10 est ce fichier au
commit `41c166ef`.

Trois mots :

- **fait** : utilisable sur un vrai projet, et vérifié ;
- **en partie** : utilisable, avec la limite écrite à côté ;
- **non** : rien à montrer.

## Face aux critères (docs/studio-spec.md §8)

11 critères faits, 4 en partie, 2 non.

| # | Critère (résumé) | État | Ce qui est vrai |
|---|---|---|---|
| 1 | Ouvrir une page, son arbre, la dessiner en natif | en partie | L'arbre est lu dans la source. Le canevas montre la page construite par `frog`, dessinée par le navigateur. Le moteur natif donne une image à la demande, pas en direct, coupée à la hauteur de l'écran. |
| 2 | Sélection commune au canevas et à l'arbre | fait | Sélection multiple comprise. |
| 3 | Propriétés du registre, canevas à jour | fait | Toutes les propriétés du registre MOSS se cherchent et se règlent. La liste est une copie datée du registre du compilateur ; le compilateur juge chaque valeur. |
| 4 | Insérer, déplacer, changer de parent, supprimer | fait | À la souris dans le canevas et dans l'arbre, avec guides et mesures. La suppression se fait au clavier ou au bouton. |
| 5 | Réécrire la source en gardant sa mise en forme | fait | Seul ce qui change est écrit ; tout annuler rend les fichiers octet pour octet. |
| 6 | Nœuds dynamiques montrés comme tels | fait | Une boucle est un seul élément « 4 fois », une valeur montre son expression, le code s'ouvre dessus. |
| 7 | Code et canevas dans les deux sens | fait | La sélection est gardée. |
| 8 | Annuler et rétablir | fait | Par opérations, avec un historique cliquable. C'est celui de l'éditeur (`core/history.flet`), et non l'`OperationLog` C# que nomme le critère (décision D4). |
| 9 | Changer un jeton partout | fait | Clair et sombre, renommer partout, nombre d'usages. |
| 10 | Points de rupture côte à côte | en partie | Les appareils (`@mobile`, `@tablet`, `@desktop`) et les systèmes (`@ios`, `@windows`…) sont côte à côte et se règlent chacun. Les blocs par largeur (`@medium`) sont dessinés avec un `frog` fait du `main` de Froglet du 2026-12-22 ou d'après (vérifié le 2026-12-23) ; un `frog` plus ancien les laisse tomber, et le Studio le vérifie en démarrant. Ils ne se règlent pas encore côte à côte. |
| 11 | Design, aperçu, navigateur | en partie | Design et aperçu marchent ; l'aperçu s'ouvre dans sa fenêtre du navigateur, servi par le lanceur du Studio. Il n'y a pas de troisième mode servi par `lilyframe serve`. |
| 12 | Proposition de l'IA sur le canevas, morceau par morceau | fait | Dessinée par une vraie construction, gardée en tout ou partie, variantes à comparer, une seule annulation, attribuée au modèle. |
| 13 | Lot invalide refusé entier | fait | Rien n'est écrit ; « Faire corriger » renvoie la réponse et la raison au modèle. |
| 14 | Proposition périmée abandonnée | fait | Dès que la source sous elle change. |
| 15 | Deux Studios sur la même page | non | Deux fenêtres ne se voient pas. Un fichier changé ailleurs est détecté et rien n'est écrasé. |
| 16 | Publier `dist/` avec rapport et accessibilité | en partie | `dist/` est écrit, avec le poids de chaque page et ce qui manque (titres, images, liens, boutons, champs). Le nombre de classes et de styles en ligne n'est pas compté ; le contraste se lit élément par élément. Rien n'est mis en ligne. |
| 17 | Tout dans le navigateur, l'IA par un relais | non | L'éditeur est une page, mais il a besoin de son lanceur sur l'ordinateur. |

## Au-delà des critères

| Sujet | État | Ce qui est vrai |
|---|---|---|
| Blocs, sans code | fait | Les fonctions d'une page et des flux se lisent et se changent en blocs. Un code que les blocs ne savent pas dire reste un bloc de code, intact. |
| Flux, façon n8n | fait | Un flux est une fonction Froglet. Il se lance par une page, à intervalle, à une heure ou à la main ; chaque étape montre ce qu'elle a reçu, son temps ou son erreur. Étapes : requête, programme, SQL, e-mail, mémoire, secret. |
| Serveur et services, façon Coolify | en partie | Postgres, Redis et boîte aux lettres par Docker, programmes du projet, secrets, journal. Essayé avec un faux Docker et de faux serveurs, jamais avec un vrai Postgres. |
| Cahier | fait | Le dossier `spec/` au format de Kassina : demandes, critères, tâches, lien vers le code par `// spec:`. Les preuves de Kassina ne sont pas lues. |
| Tadpole, Kassina | non | Leurs idées sont reprises, leurs programmes ne sont ni installés ni branchés. |
| Assistant | en partie | Claude ou un modèle de l'ordinateur. Essayé avec de faux fournisseurs ; jamais avec un vrai modèle ni une vraie clé. Il change une page à la fois et n'écrit pas de logique (spec §5.2) : il relie à des fonctions et des flux qui existent. |
| Clés et secrets | fait | Dans le trousseau du système, jamais dans le projet. Essayé avec un trousseau remplacé, pas avec celui de macOS. |
| Applications natives | non | Le Studio n'emballe pas d'application. |

## Comment c'est vérifié

- `frog test` dans `studio/editor/` : 9 fichiers sur le cœur de l'éditeur.
- `node --test studio/tools/editor-*.test.mjs` : le lanceur, les flux, l'assistant et le parcours complet dans un vrai
  navigateur (`editor-journey.test.mjs` : ouvrir, changer à la main et par l'IA, annuler, enregistrer, rouvrir, publier).
- Les anciens `studio/*_test.flet` n'appellent pas leurs fonctions : ils passent sans rien vérifier.
- `node --test studio/tools/*.test.mjs`, nouveaux et anciens, le 2026-12-22 : 62 réussis, aucun échec, 12 sautés faute de
  Playwright, de Docker, de Windows ou de `FROG`.
- `lily-debug.test.mjs`, sauté sans `FROG`, échoue avec le `frog` compilé par lui-même : ce compilateur n'a pas de commande
  `debug`. Il concerne l'ancien espace de travail, que cette branche ne change pas.

`studio/README.md` dit comment lancer tout cela.
