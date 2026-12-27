use std::fmt::Display;
use std::time::{Duration, Instant};

const LONGEST: Duration = Duration::from_secs(2);
const TRIES: usize = 3;

pub fn quick<T>(what: impl Display, run: impl Fn() -> T) -> T {
    let mut best = Duration::MAX;
    for _ in 0..TRIES {
        let start = Instant::now();
        let made = run();
        best = best.min(start.elapsed());
        if best < LONGEST {
            return made;
        }
    }
    panic!("took {best:?} at best: {what}");
}
