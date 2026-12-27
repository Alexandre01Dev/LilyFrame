# Accueil LilyFrame · performances locales

L’étang et le jeu conservent leurs animations. Les reflets et les tiges restent affichés sans sélecteur. Les nénuphars laissent le texte dégagé sur l’étang. Dans les poids, les feuilles suivent la surface au premier plan. La mesure de cadence ci-dessous précède cette correction. Le jeu prépare son décor et son éclairage dans un worker, garde ses indicateurs à l’entrée dans le cadre et réduit ses surfaces graphiques après éloignement. La hauteur du code avant le jeu est réservée. Au retour, le jeu retrouve son état. Le budget de 150 Mo reste dépassé en mode léger dans les deux langues.

| Page et mode | Mémoire nette en Mio | Transfert cumulé en Kio | Début en i/s | Suite en i/s | Plus long intervalle en ms |
|---|---:|---:|---:|---:|---:|
| Accueil FR · léger | 276 → 345 | 567 → 1400 | 59,5 | 60 | 33 |
| Accueil EN · léger | 276 → 321 | 567 → 1399 | 60 | 60 | 17 |
| Accueil FR · riche | 288 → 326 | 560 → 1393 | 59,5 | 60 | 33 |
| Accueil EN · riche | 279 → 323 | 560 → 1393 | 59,5 | 60 | 33 |
| Accueil FR · fixe | 116 → 150 | 504 → 1247 | 60 | 60 | 17 |
| Accueil EN · fixe | 115 → 151 | 504 → 1246 | 60 | 60 | 17 |

### Protocole et limites

Chrome en profil neuf, fenêtre de 1 366 × 768 à densité 1, Mac Apple M2, aperçu local. Après une page vide, le relevé additionne les mémoires de rendu et du processus graphique indiquées par `top` puis soustrait la référence vide de la même session. Le résultat exclut le reste du navigateur. Les deux valeurs sont relevées 3,2 secondes après la navigation puis au bas de la page, après 2,2 secondes de repos. Elles ne mesurent pas le pic.

Le transfert comprend les octets HTTP observés, en-têtes compris. La cadence mesure les rappels `requestAnimationFrame` pendant le premier défilement, puis le reste du parcours et la stabilisation. Elle ne compte pas les images distinctes produites par chaque scène. Un passage par combinaison. Les petites différences varient avec la charge. Le seuil mémoire de 150 Mo est décimal, soit environ 143 Mio. Les modes léger et riche gardent les animations 3D. Le mode fixe est un repli et ne valide pas le mode léger.

### Défilement à la molette avec processeur ralenti six fois

Ce second parcours utilise de vrais événements de défilement dans Chrome, avec accélération graphique. Il simule un processeur lent sur le Mac. La carte et la mémoire restent celles du Mac. Il manque encore une mesure sur un ancien PC physique.

| Page | Cadence en i/s | Intervalles tardifs | Plus long intervalle en ms | Décalage de mise en page |
|---|---:|---:|---:|---:|
| Accueil FR · léger | 45,4 | 19,5 % | 283,3 | 0,001 |
| Accueil EN · léger | 46,6 | 16,2 % | 250 | 0,001 |

### Refaire les mesures

Avec l’aperçu local actif et Chrome installé sur macOS, depuis le dossier des maquettes dans zsh avec Node 22 ou plus récent, lancer les commandes suivantes. Le dernier contrôle renvoie un code non nul à chaque dépassement.

```sh
essai=$(mktemp -d)
node computer/perf/bench.mjs home:{fr,en}:{light,still,high} computer/page:{fr,en}:{light,still,high} > "$essai/mesures.jsonl"
node computer/perf/limits.mjs < "$essai/mesures.jsonl"
```
