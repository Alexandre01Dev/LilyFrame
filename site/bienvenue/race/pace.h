// What a program of the race is asked, and what it says.
#ifndef PACE_H
#define PACE_H
#include <stdint.h>
/// How far it is, once in a while: one store, the same function for the three.
void race_at(int64_t done);
/// The next work, once there is one: 0 sort, 1 bodies, 2 trees, 3 words, 4 shape, 5 numbers. The clock starts as it returns, and stops at race_done.
int32_t race_next(void);
int64_t race_size(void);
void race_done(int64_t sum);
void race_gives(double sum);
#endif
