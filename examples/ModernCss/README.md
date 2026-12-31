# ModernCss

La carte d'une capture de l'utilisateur, rendue par LilyFrame : `border-shape: polygon(round var(--r), …)` dont les
longueurs viennent de propriétés personnalisées qui se citent (`--r: calc(var(--check) / 2 + var(--gap))`,
`--c: calc(var(--r) * sqrt(2))`), plus des barres dont les hauteurs passent par les fonctions mathématiques de
CSS Values 4, une étoile en `clip-path: polygon(round 8px, …)`, un losange en border-shape à deux formes, une
flèche dont l'ombre suit la forme, les coins de corner-shape (bevel, scoop, notch, squircle, superellipse) et deux
découpes en `clip-path: shape(…)` (vague, ticket), et une même carte dans deux colonnes qui se dispose selon
la largeur de la sienne (`@container col (width > 400px)`, titre en `6cqi`), et trois pastilles en `light-dark()`
selon leur `color-scheme` (`capture-schemes.png` : en haut `--color-scheme light`, en bas `--color-scheme dark`), et trois propriétés `@property` : un angle animé qui fait tourner un carré, une couleur
qui pulse, une longueur héritée calculée chez le parent, et une même règle logique (padding-inline, border-inline-start,
border-start-start-radius…) en ltr, en rtl et en vertical-rl, une carte qui entre depuis son `@starting-style` (glissée et fondue), et des titres en
`text-wrap: balance` et `pretty` à côté des mêmes en remplissage glouton, et l’anchor positioning : une bulle posée sous son bouton
(`anchor(bottom)`, `anchor-size(width)`), une autre retournée au-dessus de son ancre par `position-try-fallbacks:
flip-block` parce qu’en dessous elle sortait du cadre. `capture-d3d11-bas.png` : la page défilée de
800 px (`--scroll 800`), pour ses dernières sections.

Avec [FrogLight 0.0.1](https://lilyframe.dev/froglight/) dans le PATH, à la racine du dépôt :

    froglight --site examples/ModernCss/site --size 900x1200 --capture shot.bmp

`capture-d3d11.png` : le rendu du 2026-12-10 (moteur Direct3D 11). `capture-cpu.png` : le même avec
`FROGLIGHT_RENDERER=cpu`, qui compose désormais les calques masqués (clip-path, border-shape, mask). Seul le glyphe
✓ y manque parfois (repli de police du rendu CPU).
