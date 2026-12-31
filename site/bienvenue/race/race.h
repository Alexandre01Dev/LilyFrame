// The race: three programs that do the same work, in C, in Rust and in Froglet, called by the page (source/bench.fletx).
#ifndef RACE_H
#define RACE_H
#include <stdint.h>

/// Starts a work on a thread of its own. lane: 0 C, 1 Rust, 2 Froglet. work: see pace.h. 0 when its lane is still busy.
int64_t race_begin(int64_t lane, int64_t work, int64_t size);
/// How far it is, from 0 to 1.
double race_place(int64_t lane);
/// How long it took, in milliseconds; below zero while it runs, and when it failed (race_failed).
double race_took(int64_t lane);
int64_t race_failed(int64_t lane);
/// The core it ended on, as the system numbers them.
int64_t race_core(int64_t lane);
/// What it computed.
int64_t race_sum(int64_t lane);
/// The processor and the system, as the machine names them.
const char *race_machine(void);
const char *race_system(void);
#endif
