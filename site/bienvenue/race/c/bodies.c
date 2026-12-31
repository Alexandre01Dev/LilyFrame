#include "../works.h"
#include <math.h>

// The sun and four planets pull on one another.

typedef struct { double x, y, z, u, v, w, mass; } Body;

static void step(Body *all, double dt) {
    for (int i = 0; i < 5; i++) {
        Body *a = &all[i];
        for (int j = i + 1; j < 5; j++) {
            Body *b = &all[j];
            double x = a->x - b->x, y = a->y - b->y, z = a->z - b->z;
            double far = x * x + y * y + z * z;
            double pull = dt / (far * sqrt(far));
            a->u -= x * b->mass * pull; a->v -= y * b->mass * pull; a->w -= z * b->mass * pull;
            b->u += x * a->mass * pull; b->v += y * a->mass * pull; b->w += z * a->mass * pull;
        }
    }
    for (int i = 0; i < 5; i++) {
        Body *a = &all[i];
        a->x += dt * a->u; a->y += dt * a->v; a->z += dt * a->w;
    }
}

static double energy(const Body *all) {
    double sum = 0;
    for (int i = 0; i < 5; i++) {
        const Body *a = &all[i];
        sum += 0.5 * a->mass * (a->u * a->u + a->v * a->v + a->w * a->w);
        for (int j = i + 1; j < 5; j++) {
            const Body *b = &all[j];
            double x = a->x - b->x, y = a->y - b->y, z = a->z - b->z;
            sum -= a->mass * b->mass / sqrt(x * x + y * y + z * z);
        }
    }
    return sum;
}

double c_bodies(int64_t steps) {
    Body all[5] = {
        { 0, 0, 0, 0, 0, 0, 40 },
        { 5, -1, 0, 0.5, 2.75, 0, 0.04 },
        { 8, 4, 0.5, -1, 1.75, 0, 0.01 },
        { 12, -15, 0.25, 1, 0.75, 0, 0.002 },
        { 15, -25, 0.125, 1, 0.5, 0, 0.002 },
    };
    for (int64_t i = 0; i < steps; i++) {
        step(all, 0.01);
        if (i % 4096 == 0) race_at(i);
    }
    return energy(all);
}
