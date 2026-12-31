use crate::race_at;

// Quicksort, 100,000 numbers a round.

fn split(all: &mut [i64]) -> usize {
    let high = all.len() - 1;
    let pivot = all[high];
    let mut i = 0;
    for j in 0..high {
        if all[j] < pivot {
            all.swap(i, j);
            i += 1;
        }
    }
    all.swap(i, high);
    i
}

fn sort(all: &mut [i64]) {
    if all.len() < 2 {
        return;
    }
    let middle = split(all);
    let (low, high) = all.split_at_mut(middle);
    sort(low);
    sort(&mut high[1..]);
}

pub fn work(rounds: i64) -> i64 {
    let (mut seed, mut sum) = (12345i64, 0i64);
    let mut all = vec![0i64; 100_000];
    for round in 0..rounds {
        for value in all.iter_mut() {
            seed = (seed * 1103515245 + 12345) % 2147483648;
            *value = seed;
        }
        sort(&mut all);
        for value in all.iter().step_by(1000) {
            sum = (sum * 31 + value) % 1000000007;
        }
        race_at(round);
    }
    sum
}
