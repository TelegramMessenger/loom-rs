use loom_bench::{Engine, RegisterMachine, StackMachine, folder, load};

#[test]
fn every_benchmark_gives_its_known_result() {
    let mut engines: [Box<dyn Engine>; 2] = [Box::new(StackMachine::default()), Box::new(RegisterMachine::default())];
    for benchmark in load(&folder()).unwrap() {
        for engine in &mut engines {
            let outcome = benchmark.run(engine.as_mut(), 0);
            assert_eq!(Some(&outcome.check), benchmark.check.as_ref(), "{} on {}", benchmark.name, engine.name());
        }
    }
}
