// What each of CEF's other processes runs (GPU, network, page).
#include <dlfcn.h>
#include <libgen.h>
#include <mach-o/dyld.h>
#include <stdio.h>
#include <string.h>
#include "cef127.h"
int main(int argc, char **argv) {
  char exe[4096], path[4400]; uint32_t n = sizeof exe;
  if (_NSGetExecutablePath(exe, &n)) return 1;
  snprintf(path, sizeof path, "%s/../../../Chromium Embedded Framework.framework/Chromium Embedded Framework", dirname(exe));
  void *lib = dlopen(path, RTLD_LAZY | RTLD_LOCAL | RTLD_FIRST);
  if (!lib) { fprintf(stderr, "%s\n", dlerror()); return 1; }
  CefMainArgs args = {argc, argv};
  return ((int (*)(CefMainArgs *, void *, void *))dlsym(lib, "cef_execute_process"))(&args, NULL, NULL);
}
