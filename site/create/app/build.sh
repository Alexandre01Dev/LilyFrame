#!/bin/zsh
# Compiles the task list that this page shows, in both languages: zsh site/create/app/build.sh. FROG=<path> for another frog.
# Each folder holds what the command of the page needs, and what it writes: tasks/ and out/.
A=${0:A:h}
cp $A/en/tasks/tasks.moss $A/fr/tasks/tasks.moss
for l in en fr; do (cd $A/$l && nice -n 10 ${FROG:-$HOME/.local/share/unbound-web/runtime/froglet/bin/frog} build --target web tasks/tasks.fletx -o out) || exit 1; done
