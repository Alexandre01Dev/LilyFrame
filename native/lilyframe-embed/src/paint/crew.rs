//! Work shared between threads that live as long as it does.

use std::sync::{Mutex, PoisonError};

/// Does each job once, on as many threads as there are states (this one among them), each with a state of its own. A thread
/// the system does not give is done without: the others do its share.
pub fn share_out<S: Send, T: Send>(states: &mut [S], jobs: Vec<T>, work: impl Fn(&mut S, T) + Sync) {
    let count = jobs.len();
    let jobs = Mutex::new(jobs.into_iter());
    let labour = |state: &mut S| {
        loop {
            let job = jobs.lock().unwrap_or_else(PoisonError::into_inner).next();
            let Some(job) = job else { return };
            work(state, job);
        }
    };
    let Some((own, others)) = states.split_first_mut() else { return };
    std::thread::scope(|scope| {
        for state in others.iter_mut().take(count.saturating_sub(1)) {
            let _ = std::thread::Builder::new().name("lilyframe paint".into()).spawn_scoped(scope, || labour(state));
        }
        labour(own);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_job_is_done_once() {
        for threads in [1, 3, 8] {
            let mut sums = vec![0u32; threads];
            share_out(&mut sums, (1..=100).collect(), |sum, job: u32| *sum += job);
            assert_eq!(sums.iter().sum::<u32>(), 5050);
        }
    }
}
