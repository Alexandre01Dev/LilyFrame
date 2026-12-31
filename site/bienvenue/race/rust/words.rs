use crate::race_at;
use std::collections::HashMap;

// How many times each word comes, among 5,000.

pub fn work(words: i64) -> i64 {
    let mut times: HashMap<String, i64> = HashMap::new();
    let mut seed: i64 = 12345;
    for i in 0..words {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        let word = format!("frog{}", seed / 65536 % 5000);
        *times.entry(word).or_insert(0) += 1;
        if i % 4096 == 0 { race_at(i); }
    }
    times.iter().map(|(word, n)| n * n * word.len() as i64).sum()
}
