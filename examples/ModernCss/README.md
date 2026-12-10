# ModernCss

La carte d'une capture de l'utilisateur, rendue par LilyFrame : `border-shape: polygon(round var(--r), …)` dont les
longueurs viennent de propriétés personnalisées qui se citent (`--r: calc(var(--check) / 2 + var(--gap))`,
`--c: calc(var(--r) * sqrt(2))`), plus des barres dont les hauteurs passent par les fonctions mathématiques de
CSS Values 4 et une étoile en `clip-path: polygon(round 8px, …)`.

    FROG_ENGINE=<Engine.dll> native/froglight/target/release/froglight --site examples/ModernCss/site --size 900x760 --capture shot.bmp

`capture-d3d11.png` : le rendu du 2026-12-10 (moteur Direct3D 11). Le moteur CPU de FrogLight (`FROGLIGHT_RENDERER=cpu`)
ne dessine pas encore les calques masqués : la forme y apparaît en blanc, comme tout clip-path.
