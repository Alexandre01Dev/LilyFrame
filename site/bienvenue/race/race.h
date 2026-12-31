// The race: three programs that do the same work, in C, in Rust and in Froglet, called by the page (source/bench.fletx).
#ifndef RACE_H
#define RACE_H
#include <stdint.h>

/// Starts a work on a thread of its own. lane: 0 C, 1 Rust, 2 Froglet. work: see works.h. False when its lane is still busy.
int32_t race_begin(int32_t lane, int32_t work, int64_t size);
/// How far it is, from 0 to 1.
double race_place(int32_t lane);
/// How long it took, in milliseconds; below zero while it runs, and when it failed (race_failed).
double race_took(int32_t lane);
int32_t race_failed(int32_t lane);
/// What it computed.
int64_t race_sum(int32_t lane);
/// The processor and the system, as the machine names them.
const char *race_machine(void);
const char *race_system(void);
#endif
