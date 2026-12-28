// launch <program> [arguments…]: becomes that program, which macOS then holds responsible for itself instead of for the
// terminal it was started from. WebKit's processes are thus known as this application's (responsible.c). It takes powers
// away and gives none: what the terminal was allowed no longer applies to the program.
#include <dlfcn.h>
#include <spawn.h>
#include <stdio.h>
#include <string.h>
extern char **environ;
int main(int argc, char **argv) {
  if (argc < 2) return 64;
  posix_spawnattr_t a; posix_spawnattr_init(&a); posix_spawnattr_setflags(&a, POSIX_SPAWN_SETEXEC);
  int (*alone)(posix_spawnattr_t *, int) = (int (*)(posix_spawnattr_t *, int))dlsym(RTLD_DEFAULT, "responsibility_spawnattrs_setdisclaim");
  if (!alone || alone(&a, 1)) { fprintf(stderr, "launch: this macOS does not let a program answer for itself\n"); return 70; }
  int e = posix_spawn(NULL, argv[1], NULL, &a, argv + 1, environ);
  fprintf(stderr, "launch: %s\n", strerror(e)); return 71;
}
