// The six works in C, and those in Rust.
#ifndef WORKS_H
#define WORKS_H
#include "pace.h"
int64_t c_sort(int64_t rounds), c_trees(int64_t rounds), c_words(int64_t words), c_shape(int64_t rows), c_numbers(int64_t numbers);
double c_bodies(int64_t steps);
/// 0, or 1 when it failed: a panic is caught on the Rust side.
int32_t rust_run(int32_t work, int64_t size, int64_t *sum);
#endif
