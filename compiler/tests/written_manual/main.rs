mod features;
mod instead;
mod limits;
mod links;
mod pages;
mod run;
mod samples;
#[path = "../output/shown.rs"]
#[allow(dead_code)]
mod shown;
mod signatures;
mod works;

mod cost {
    pub fn allocations() -> usize {
        0
    }
}

fn is_writing() -> bool {
    std::env::var_os("LOOM_MANUAL_WRITE").is_some()
}
