use crate::race_at;

// A tree of 65,535 leaves and forks, made, counted, and given back to the system, a round.

struct Tree { left: Option<Box<Tree>>, right: Option<Box<Tree>> }

fn grow(depth: i32) -> Box<Tree> {
    if depth == 0 {
        return Box::new(Tree { left: None, right: None });
    }
    Box::new(Tree { left: Some(grow(depth - 1)), right: Some(grow(depth - 1)) })
}

fn count(tree: &Option<Box<Tree>>) -> i64 {
    match tree {
        Some(tree) => 1 + count(&tree.left) + count(&tree.right),
        None => 0,
    }
}

pub fn work(rounds: i64) -> i64 {
    let mut sum = 0;
    for round in 0..rounds {
        let tree = Some(grow(15));
        sum += count(&tree);
        drop(tree);
        race_at(round);
    }
    sum
}
