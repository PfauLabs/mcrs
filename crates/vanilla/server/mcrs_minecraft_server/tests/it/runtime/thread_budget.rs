use std::num::NonZeroUsize;

use mcrs_minecraft_server::MinecraftServerPlugins;

#[test]
fn the_thread_budget_sizes_the_one_background_pool() {
    for budget in [1, 3, 64] {
        let budget = NonZeroUsize::new(budget).unwrap();
        let plugins = MinecraftServerPlugins::default().with_thread_budget(budget);
        assert_eq!(
            plugins.core.background_threads,
            Some(budget),
            "generation, light and the store encoder share one pool of the whole budget"
        );
    }
}
