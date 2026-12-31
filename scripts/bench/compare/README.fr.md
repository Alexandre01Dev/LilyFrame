# Banc de mesure de LilyFrame

Une page, plusieurs moteurs, les mêmes mesures pour chacun. macOS seulement pour l'instant.

```bash
node bench.mjs --list          # les moteurs trouvés, ceux qui manquent et comment les obtenir
node bench.mjs                 # tout, avec les moteurs présents
node bench.mjs --open v8       # ouvre seulement la fenêtre, pour l'essayer à la main
node bench.mjs --engines v8,electron --only memory,disk --runs 5 --json resultats.json
node bench.mjs --read resultats.json
```

Il faut Node 20 ou plus récent, sans aucun paquet npm. L'outil ne télécharge rien : il nomme les moteurs absents et dit comment les
obtenir. Les moteurs sont LilyFrame (une page en Froglet pur, ou en JavaScript sur V8 ou QuickJS), Electron, Tauri et CEF. La page
est une petite messagerie ; `--page lantern` est une application d'équipe entière (salons, 2 000 messages, recherche, images,
graphique en direct).

## Ce qui est mesuré

| | Comment |
| --- | --- |
| **Mémoire** (`memory`) | 10 s après la première image, tous les processus de l'application, comme macOS les compte (`footprint`), la part graphique à côté. Trois relevés par passage. La page n'est pas modifiée. Sur une puce Apple, le graphique partage la mémoire de la machine : ce n'est pas de la VRAM |
| **Taille** (`disk`) | Les fichiers à livrer, page et bibliothèques de Homebrew comprises. Les programmes sont comptés tels quels : allégez les vôtres avant (`strip`) |
| **Ouverture** (`start`) | Du lancement à la fenêtre dans la liste du système (vue de l'extérieur, pareil pour tous), et à la deuxième image de la page. Le premier lancement n'est pas gardé |
| **Réponse** (`response`) | 30 clics et 30 lettres par passage, chacun jusqu'à l'image qui le montre ; puis 200 messages en 2 s, et l'attente d'une lettre pendant ce temps |
| **À-coups** (`spikes`) | La durée de chaque image, jamais une moyenne : le premier geste de chaque sorte et les suivants, 30 s de défilement (Lantern), des messages pendant la frappe, le thème et la largeur qui changent, et un passage à vide pour le bruit de l'outil. `--long` ajoute dix minutes d'usage léger, avec la mémoire chaque minute |

Les moteurs passent à tour de rôle, dans un ordre qui change. L'outil attend quand la charge de la machine dépasse 8. Il donne la
médiane, le 95e centile (à partir de 20 valeurs), la plus petite et la plus grande valeur. Un passage raté est écrit dans les notes.

## Ce qu'il ne dit pas

- Les douze images de Lantern et quelques-uns de ses mots ont changé le 1er janvier 2027 : une mare à la place des bateaux. Les
  images gardent leur taille, 1600 sur 1067, et leur poids à 3 % près. Les chiffres publiés avant ont été pris avec les premières.
- **La réponse et les à-coups sont lus dans la page**, par un script ajouté de la même façon pour chaque moteur. Il manque donc le
  trajet d'une vraie touche, du clavier à la page, et celui de l'image finie jusqu'à l'écran. Le geste est fait par script. Une
  page en **Froglet pur n'a donc pas ces chiffres** : elle n'exécute aucun JavaScript.
- `--outside` chronomètre de vrais clics et de vraies lettres en regardant la fenêtre, pour tous les moteurs. macOS demande deux
  autorisations pour votre terminal : **Enregistrement de l'écran et de l'audio système** et **Accessibilité**. L'outil le dit et
  ne les demande jamais lui-même. Cette partie n'a pas encore été essayée.
- « Thème et largeur » change la largeur de la page, pas celle de la fenêtre : aucun moyen commun à tous ne redimensionne une
  fenêtre sans autorisation.
- Les images manquées sont comptées par rapport à la fréquence la plus rapide de l'écran. Celui d'un MacBook Pro la fait varier, et
  un moteur peut choisir de dessiner à 60 : sa médiane le montre.
- Une fenêtre recouverte par une autre peut cesser de dessiner : ne touchez pas à la machine pendant la mesure.
- Les processus de WebKit ne sont pas les enfants d'une application Tauri. Deux petits programmes en C (`probe/launch.c`,
  `probe/responsible.c`, construits par clang la première fois) les retrouvent par des fonctions qu'Apple ne documente pas. Sans
  eux, aucun chiffre n'est donné pour la mémoire de Tauri : il serait faux en sa faveur.
- L'hôte CEF est écrit pour CEF 127 (Chromium 127, 2024) et refuse une autre version.

## Ce qu'il laisse derrière lui

Rien ne tourne après lui, même après Ctrl+C ou une erreur : il arrête les processus qu'il a lancés, par leur numéro, et efface son
dossier temporaire. Seul un `kill -9` sur l'outil lui-même peut l'empêcher. Les résultats ne contiennent ni votre nom, ni un chemin, ni
le nom de la machine.

## Windows et Linux

Pas encore écrit. Il faut une autre lecture de la mémoire (octets privés et compteurs graphiques sous Windows, `smaps` et
compteurs DRM sous Linux), une autre liste des fenêtres pour l'ouverture, les noms de fichiers de FrogLight, et des hôtes pour Tauri
(WebView2, WebKitGTK) et CEF. Le chronomètre de la page, les options, les statistiques et le rapport sont les mêmes.

Tests : `node --test test/bench.test.mjs`.
