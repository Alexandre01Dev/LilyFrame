#include "../works.h"

// The Mandelbrot set, 1,000 points a row: how many turns each point takes to go away.

int64_t c_shape(int64_t rows) {
    int64_t sum = 0;
    for (int64_t row = 0; row < rows; row++) {
        double y = -1.25 + 2.5 * (double)row / (double)rows;
        for (int64_t column = 0; column < 1000; column++) {
            double x = -2.0 + 2.5 * (double)column / 1000.0, a = 0, b = 0;
            int64_t turns = 0;
            while (turns < 200 && a * a + b * b < 4.0) {
                double next = a * a - b * b + x;
                b = 2.0 * a * b + y;
                a = next;
                turns++;
            }
            sum += turns;
        }
        race_at(row);
    }
    return sum;
}
