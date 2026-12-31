# Kits

For each language, one archive that holds the adapter, the two native libraries, the licences and one small program with a page and a
button that calls it. A stranger needs nothing else of ours: no repository, no Rust, no frog. `frog embed --for python` puts one in place.

```sh
bash bindings/build.sh                            # the libraries, in bindings/lib (or LIBRARIES=<folder>, from native/release.sh)
bash bindings/kits/build.sh [c python …]          # the archives, and frog-extension.json, in bindings/kits/out
bash bindings/kits/check.sh bindings/kits/out     # each one tried in an empty folder, with an empty home, without network
```

`check.sh` runs the first line of commands of each kit's README as it is. Swift's and Java's open a window: they are compiled, and run
with `WINDOWS=1`. The archives are for macOS on Apple silicon, the only system tried. Nothing is published by these scripts.
