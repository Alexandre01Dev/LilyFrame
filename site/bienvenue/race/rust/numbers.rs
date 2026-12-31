use crate::race_at;
use std::collections::HashMap;

// How many times each number comes, among 1,024.

pub fn work(numbers: i64) -> i64 {
    let mut counts: HashMap<i64, i64> = HashMap::new();
    for index in 0..numbers {
        let key = (index * 7) % 1024;
        *counts.entry(key).or_insert(0) += 1;
        if index % 4096 == 0 { race_at(index); }
    }
    let mut checksum: i64 = 0;
    for (key, count) in &counts {
        checksum += key * count;
    }
    checksum + counts.len() as i64
}
