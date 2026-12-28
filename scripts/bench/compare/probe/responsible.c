// responsible <pid>: every process macOS holds <pid> responsible for (WebKit's own processes are launchd's children, but
// macOS keeps which application each one works for). Prints: pid, its parent, its path.
#include <dlfcn.h>
#include <libproc.h>
#include <stdio.h>
#include <stdlib.h>
int main(int argc, char **argv) {
  pid_t (*of)(pid_t) = (pid_t (*)(pid_t))dlsym(RTLD_DEFAULT, "responsibility_get_pid_responsible_for_pid");
  if (!of || argc < 2) return 1;
  pid_t want = atoi(argv[1]), all[8192]; int n = proc_listallpids(all, sizeof all); char path[PROC_PIDPATHINFO_MAXSIZE];
  for (int i = 0; i < n; i++) if (of(all[i]) == want) {
    struct proc_bsdshortinfo info = {0}; proc_pidinfo(all[i], PROC_PIDT_SHORTBSDINFO, 0, &info, sizeof info);
    path[0] = 0; proc_pidpath(all[i], path, sizeof path); printf("%d\t%d\t%s\n", all[i], info.pbsi_ppid, path);
  }
  return 0;
}
