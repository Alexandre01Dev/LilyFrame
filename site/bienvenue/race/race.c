#include "race.h"
#include "works.h"
#include <pthread.h>
#include <pthread/qos.h>
#include <stdatomic.h>
#include <stdio.h>
#include <string.h>
#include <sys/sysctl.h>
#include <time.h>

// Three lanes, a thread each, of the same quality of service. A lane waits for a work, does it, and waits again: in C and in Rust the loop is here, in Froglet
// it is the program itself (froglet/works.flet), as `frog build` makes it. The clock is read here for the three.

typedef struct {
    _Atomic int64_t place; _Atomic int busy;
    pthread_mutex_t lock; pthread_cond_t wakes; int made, asked;
    int32_t work, failed; int64_t size, sum; size_t core; uint64_t from; double took;
} Lane;
static Lane lanes[3] = { [0 ... 2] = { .lock = PTHREAD_MUTEX_INITIALIZER, .wakes = PTHREAD_COND_INITIALIZER } };
static _Thread_local Lane *mine;

static uint64_t now(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW); }
static int64_t bits(double v) { int64_t b; memcpy(&b, &v, sizeof b); return b; }

void race_at(int64_t done) { atomic_store_explicit(&mine->place, done, memory_order_relaxed); }
int64_t race_size(void) { return mine->size; }
int32_t race_next(void) {
    Lane *l = mine;
    pthread_mutex_lock(&l->lock);
    while (!l->asked) pthread_cond_wait(&l->wakes, &l->lock);
    l->asked = 0;
    pthread_mutex_unlock(&l->lock);
    l->from = now();
    return l->work;
}
static void ends(int64_t sum, int32_t failed) {
    Lane *l = mine;
    l->took = (double)(now() - l->from) / 1e6; l->sum = sum; l->failed = failed; pthread_cpu_number_np(&l->core);
    atomic_store_explicit(&l->busy, 0, memory_order_release);
}
void race_done(int64_t sum) { ends(sum, 0); }
void race_gives(double sum) { ends(bits(sum), 0); }

static void *in_c(void *l) {
    for (mine = l;;) {
        int32_t work = race_next();
        int64_t n = race_size();
        race_done(work == 0 ? c_sort(n) : work == 1 ? bits(c_bodies(n)) : work == 2 ? c_trees(n) : work == 3 ? c_words(n) : work == 4 ? c_shape(n) : c_numbers(n));
    }
}
static void *in_rust(void *l) {
    for (mine = l;;) {
        int32_t work = race_next();
        int64_t sum = 0;
        int32_t failed = rust_run(work, race_size(), &sum);
        ends(sum, failed);
    }
}
int frogworks_main(int count, char **words);
static void *in_froglet(void *l) {
    static char *name[] = { "frogworks", NULL };
    mine = l;
    frogworks_main(1, name);
    // (it only comes here when a work failed)
    ends(0, 1);
    pthread_mutex_lock(&mine->lock); mine->made = 0; pthread_mutex_unlock(&mine->lock);
    return NULL;
}

int64_t race_begin(int64_t lane, int64_t work, int64_t size) {
    static void *(*const does[3])(void *) = { in_c, in_rust, in_froglet };
    if (lane < 0 || lane > 2 || work < 0 || work > 5 || size < 1) return 0;
    Lane *l = &lanes[lane];
    if (atomic_exchange(&l->busy, 1)) return 0;
    pthread_mutex_lock(&l->lock);
    l->work = (int32_t)work; l->size = size; l->sum = 0; l->failed = 0; l->took = -1;
    atomic_store(&l->place, 0);
    if (!l->made) {
        pthread_attr_t with; pthread_t thread;
        pthread_attr_init(&with);
        pthread_attr_setdetachstate(&with, PTHREAD_CREATE_DETACHED);
        pthread_attr_setstacksize(&with, 8 << 20);
        pthread_attr_set_qos_class_np(&with, QOS_CLASS_USER_INITIATED, 0);
        l->made = pthread_create(&thread, &with, does[lane], l) == 0;
        pthread_attr_destroy(&with);
    }
    l->asked = l->made;
    if (!l->made) atomic_store(&l->busy, 0);
    pthread_cond_signal(&l->wakes);
    pthread_mutex_unlock(&l->lock);
    return l->asked;
}
double race_place(int64_t lane) {
    Lane *l = &lanes[lane];
    if (!atomic_load_explicit(&l->busy, memory_order_acquire)) return l->took < 0 ? 0 : 1;
    double at = (double)atomic_load_explicit(&l->place, memory_order_relaxed) / (double)l->size;
    return at > 1 ? 1 : at;
}
double race_took(int64_t lane) { return atomic_load_explicit(&lanes[lane].busy, memory_order_acquire) || lanes[lane].failed ? -1 : lanes[lane].took; }
int64_t race_failed(int64_t lane) { return !atomic_load_explicit(&lanes[lane].busy, memory_order_acquire) && lanes[lane].failed; }
int64_t race_core(int64_t lane) { return (int64_t)lanes[lane].core; }
int64_t race_sum(int64_t lane) { return lanes[lane].sum; }

static const char *asked(const char *name, char *into, size_t room) { size_t n = room - 1; if (sysctlbyname(name, into, &n, NULL, 0) != 0) into[0] = 0; return into; }
const char *race_machine(void) { static char name[128]; return asked("machdep.cpu.brand_string", name, sizeof name); }
const char *race_system(void) { static char name[160]; char v[64]; snprintf(name, sizeof name, "macOS %s", asked("kern.osproductversion", v, sizeof v)); return name; }
