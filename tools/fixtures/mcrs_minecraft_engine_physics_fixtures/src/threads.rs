use bevy_tasks::ComputeTaskPool;
use bevy_tasks::TaskPoolBuilder;

pub fn use_threads(threads: usize) {
    ComputeTaskPool::get_or_init(|| TaskPoolBuilder::new().num_threads(threads).build());
    assert_eq!(
        ComputeTaskPool::get().thread_num(),
        threads,
        "each test runs in its own process, so it sets the size of the pool"
    );
}

pub fn use_bench_threads(default: usize) -> usize {
    let threads = std::env::var("MCRS_BENCH_THREADS")
        .ok()
        .and_then(|threads| threads.parse().ok())
        .unwrap_or(default);
    use_threads(threads);
    threads
}
