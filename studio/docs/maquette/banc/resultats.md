# Banc Studio contre les maquettes figées

Rendu 1440 × 900, deviceScaleFactor 1, Edge, mouvement réduit, polices chargées puis 1200 ms.
« Strict » compte les pixels qui diffèrent ; « tolérant » applique le seuil YIQ 0,1 (l'anticrénelage) ; SSIM en %.
Outils : `studio-banc.mjs` (mesure et image de diff), `textes.mjs` (chaque texte : position, taille, police, couleur).

## Design, thème Nuit (référence `ref/design.html`, SHA c8df3a4a…)

| Passe | Strict | Tolérant | SSIM | Écarts de texte |
|---|---|---|---|---|
| avant (2026-12-10) | 62,459 % | 14,735 % | 58,969 % | 144 |
| p1 : DOM et styles de la maquette, icônes au trait | 46,668 % | 15,249 % | 66,516 % | 142 |
| p3 : polices livrées (Inter, Instrument Serif, JetBrains Mono) | 43,925 % | 13,740 % | 71,663 % | 95 |
| p4 : blocs sans flex (en-tête de page, détail) | 27,313 % | 6,074 % | 79,430 % | 94 |
| p5 : boutons UX/UI, « Voir dans le câblage », 2 UX + 3 UI appliqués | 27,153 % | 5,888 % | 79,895 % | 89 |

En pause depuis le 2026-12-10 : la référence Design change (canevas façon Figma qui remplit la zone, puis
maquettes simplifiées). Le Câblage, Neutre et les autres écrans attendent les nouvelles références.
