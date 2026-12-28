# What the scripts of this folder run: a frog, a FrogLight and the clones that the build reads. Each can be given in the environment.
#
#   LILY_KIT_FROG    the folder of a frog: its env.sh says what it needs around it, and names it FROG
#   PAGE             Froglet's compiler for a page (Site/design/page-compiler/build.sh of Froglet): readers can change the code; PAGE= for none
#   LILY_KIT_LIGHT   the runtime folder of an Unbound Browser, which holds froglight and its script engines
export PATH=/opt/homebrew/bin:$PATH
[[ -n $FROG ]] || . "${LILY_KIT_FROG:-$HOME/build/frog-main-2026-12-27}/env.sh"
LIGHT="${LILY_KIT_LIGHT:-/Applications/Unbound Browser.app/Contents/Resources/runtime}"
RIBBIT="${RIBBIT:-$HOME/develop/ribbit}" LILYFRAME="${LILYFRAME:-$HOME/RiderProjects/LilyFrame}"
PAGE="${PAGE-$HOME/build/froglet-page-2026-12-27}"
