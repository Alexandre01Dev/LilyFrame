#include "../works.h"
#include <stdlib.h>

// Quicksort, 100,000 numbers a round.

static int64_t split(int64_t *all, int64_t low, int64_t high) {
    int64_t pivot = all[high], i = low;
    for (int64_t j = low; j < high; j++) {
        if (all[j] < pivot) {
            int64_t kept = all[i];
            all[i] = all[j];
            all[j] = kept;
            i++;
        }
    }
    int64_t last = all[i];
    all[i] = all[high];
    all[high] = last;
    return i;
}

static void sort(int64_t *all, int64_t low, int64_t high) {
    if (low >= high) return;
    int64_t middle = split(all, low, high);
    sort(all, low, middle - 1);
    sort(all, middle + 1, high);
}

int64_t c_sort(int64_t rounds) {
    int64_t seed = 12345, sum = 0;
    int64_t *all = malloc(100000 * sizeof *all);
    for (int64_t round = 0; round < rounds; round++) {
        for (int64_t i = 0; i < 100000; i++) {
            seed = (seed * 1103515245 + 12345) % 2147483648;
            all[i] = seed;
        }
        sort(all, 0, 99999);
        for (int64_t i = 0; i < 100000; i += 1000)
            sum = (sum * 31 + all[i]) % 1000000007;
        race_at(round);
    }
    free(all);
    return sum;
}
