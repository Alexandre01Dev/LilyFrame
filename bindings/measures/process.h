/* The clock, and the memory the system counts as this process's own: what it wrote, compressed or swapped pages included
 * ("memory" of the Activity Monitor on macOS, private dirty and swapped pages on Linux). */
#ifndef PROCESS_H
#define PROCESS_H
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#ifdef __APPLE__
#include <libproc.h>
#include <unistd.h>
static double footprint(void) {
    struct rusage_info_v4 info;
    proc_pid_rusage(getpid(), RUSAGE_INFO_V4, (rusage_info_t *)&info);
    return (double)info.ri_phys_footprint / 1e6;
}
#else
static double footprint(void) {
    char line[256];
    double total = 0;
    FILE *file = fopen("/proc/self/smaps_rollup", "r");
    while (file && fgets(line, sizeof line, file)) {
        long kilobytes;
        if (sscanf(line, "Private_Dirty: %ld", &kilobytes) == 1 || sscanf(line, "Swap: %ld", &kilobytes) == 1) total += kilobytes / 1e3;
    }
    if (file) fclose(file);
    return total;
}
#endif

/* Milliseconds. */
static double now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (double)t.tv_sec * 1e3 + (double)t.tv_nsec / 1e6;
}

static int smaller(const void *a, const void *b) {
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}

static void report(double opened, double *change, double *still, int times, double grown, double all) {
    qsort(change, (size_t)times, sizeof *change, smaller);
    qsort(still, (size_t)times, sizeof *still, smaller);
    printf("open %.0f ms, change %.2f ms (95%% under %.2f), still %.3f ms, memory %.1f MB (%.1f in all)\n", opened,
           change[times / 2], change[times * 95 / 100], still[times / 2], grown, all);
}
#endif
