#!/bin/sh
# The C compiler that build.sh gives to `frog build`. What frog compiles is left as it is (-fno-common: a name without a value would be shared with the page's own
# library); where it would link the program, the same objects are joined in one (-r), which shows its main alone.
for a in "$@"; do case "$a" in -S|-E|-v|--version|-dumpmachine) exec /usr/bin/clang "$@";; -c) exec /usr/bin/clang -fno-common "$@";; esac; done
for a in "$@"; do shift; case "$a" in -l*|-Wl,*) ;; *) set -- "$@" "$a";; esac; done
exec /usr/bin/clang -r -nostdlib -Wl,-alias,_main,_frogworks_main -Wl,-exported_symbol,_frogworks_main "$@"
