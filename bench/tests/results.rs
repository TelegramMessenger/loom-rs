use loom_bench::{StackMachine, folder, load};

#[test]
fn every_benchmark_gives_swifts_result() {
    let mut engine = StackMachine::default();
    for benchmark in load(&folder()).unwrap() {
        let outcome = benchmark.run(&mut engine, 0);
        assert_eq!(Some(&outcome.check), benchmark.check.as_ref(), "{}", benchmark.name);
    }
}
