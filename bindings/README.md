# LilyFrame in other languages, toolkits and engines

One native library shows a LilyFrame page in any application: [`lilyframe_embed.h`](../native/lilyframe-embed/include/lilyframe_embed.h)
is its whole interface. Each folder here is a thin adapter over it, with a short README and an example that shows [`page/`](page).
What each one does, what was run and what was not: [`docs/embedding.md`](../docs/embedding.md).

`bash bindings/build.sh` builds the library and puts it in `bindings/lib/`, with the one that runs the pages' scripts. Every
adapter looks for it in this order: the path it is given, `$LILYFRAME_EMBED` (the library's file), beside itself, `bindings/lib/`.
