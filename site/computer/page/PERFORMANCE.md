# Unbound · performances locales

La vue complète conserve la machine et la scène 3D animées, y compris pendant le défilement. Le calcul du modèle a été déplacé dans un worker et le dessin limité à la surface utile. Le cinéma mentionne Three.js. La vidéo reste inchangée. Les sept rubriques et la documentation ont des accès indépendants. Le navigateur de la démo se charge sans clic, y compris au niveau fixe. Les scènes Scalpel, Rendu 3D, Navigateur et Cinéma conservent une définition indépendante des autres scènes, plafonnée à deux fois la densité CSS et à 4,5 millions de pixels. Les mesures portent sur la vue complète. Le budget de 150 Mo en mode léger reste dépassé dans les deux langues.

| Page et mode | Mémoire nette en Mio | Transfert cumulé en Kio | Début en i/s | Suite en i/s | Plus long intervalle en ms |
|---|---:|---:|---:|---:|---:|
| Unbound FR · léger | 474 → 461 | 1333 → 5241 | 60 | 58,5 | 67 |
| Unbound FR · fixe | 199 → 258 | 1228 → 2012 | 60 | 60 | 17 |
| Unbound FR · riche | 634 → 548 | 1333 → 5241 | 59,5 | 58,5 | 67 |
| Unbound EN · léger | 497 → 490 | 1331 → 5234 | 60 | 58,7 | 67 |
| Unbound EN · fixe | 212 → 255 | 1227 → 2005 | 60 | 60 | 17 |
| Unbound EN · riche | 616 → 518 | 1331 → 5234 | 59 | 58,7 | 50 |

### Protocole et limites

Chrome en profil neuf, fenêtre de 1 366 × 768 à densité 1, Mac Apple M2, aperçu local. Après une page vide, le relevé additionne les mémoires de rendu et du processus graphique indiquées par `top` puis soustrait la référence vide de la même session. Le résultat exclut le reste du navigateur. Les deux valeurs sont relevées 3,2 secondes après la navigation puis au bas de la page, après 2,2 secondes de repos. Elles ne mesurent pas le pic.

Le transfert comprend les octets HTTP observés, en-têtes compris. La cadence mesure les rappels `requestAnimationFrame` pendant le premier défilement, puis le reste du parcours et la stabilisation. Elle ne compte pas les images distinctes produites par chaque scène. Un passage par combinaison. Les petites différences varient avec la charge. Le seuil mémoire de 150 Mo est décimal, soit environ 143 Mio. Les modes léger et riche gardent les animations 3D. Le mode fixe est un repli et ne valide pas le mode léger.

### Défilement à la molette avec processeur ralenti six fois

Ce second parcours utilise de vrais événements de défilement dans Chrome, avec accélération graphique. Il simule un processeur lent sur le Mac. La carte et la mémoire restent celles du Mac. Il manque encore une mesure sur un ancien PC physique.

| Page | Cadence en i/s | Intervalles tardifs | Plus long intervalle en ms | Décalage de mise en page |
|---|---:|---:|---:|---:|
| Unbound FR · léger | 38,2 | 20,2 % | 183,3 | 0 |
| Unbound EN · léger | 39,0 | 19 % | 216,6 | 0 |

### Refaire les mesures

Avec l’aperçu local actif et Chrome installé sur macOS, depuis le dossier des maquettes dans zsh avec Node 22 ou plus récent, lancer les commandes suivantes. Le dernier contrôle renvoie un code non nul à chaque dépassement.

```sh
essai=$(mktemp -d)
node computer/perf/bench.mjs home:{fr,en}:{light,still,high} computer/page:{fr,en}:{light,still,high} > "$essai/mesures.jsonl"
node computer/perf/limits.mjs < "$essai/mesures.jsonl"
```
