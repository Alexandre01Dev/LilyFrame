use crate::race_at;

// The Mandelbrot set, 1,000 points a row: how many turns each point takes to go away.

pub fn work(rows: i64) -> i64 {
    let mut sum = 0;
    for row in 0..rows {
        let y = -1.25 + 2.5 * row as f64 / rows as f64;
        for column in 0..1000 {
            let x = -2.0 + 2.5 * column as f64 / 1000.0;
            let (mut a, mut b, mut turns) = (0.0, 0.0, 0);
            while turns < 200 && a * a + b * b < 4.0 {
                let next = a * a - b * b + x;
                b = 2.0 * a * b + y;
                a = next;
                turns += 1;
            }
            sum += turns;
        }
        race_at(row);
    }
    sum
}
