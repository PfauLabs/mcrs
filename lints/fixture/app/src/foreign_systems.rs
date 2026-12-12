use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_ecs::prelude::*;
use fixture_sets::Enabled;

#[cfg_attr(mcrs_lint, expect(mcrs::alloc_in_tick, reason = "fixture"))]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(1))]
pub fn register_allocating(app: &mut App) {
    app.add_systems(
        FixedUpdate,
        fixture_systems::allocates.run_if(resource_exists::<Enabled>),
    );
}

#[cfg_attr(
    mcrs_lint,
    expect(mcrs::alloc_in_tick, mcrs::alloc_site_count, reason = "fixture")
)]
pub fn register_allocating_without_count(app: &mut App) {
    app.add_systems(
        FixedUpdate,
        fixture_systems::allocates_unstated.run_if(resource_exists::<Enabled>),
    );
}

#[cfg_attr(mcrs_lint, expect(mcrs::blocking_in_system, reason = "fixture"))]
pub fn register_sleeping(app: &mut App) {
    app.add_systems(
        FixedUpdate,
        fixture_systems::sleeps.run_if(resource_exists::<Enabled>),
    );
}

#[cfg_attr(mcrs_lint, expect(mcrs::per_frame_insert_resource, reason = "fixture"))]
pub fn register_inserting(app: &mut App) {
    app.add_systems(
        FixedUpdate,
        fixture_systems::inserts.run_if(resource_exists::<Enabled>),
    );
}

#[cfg_attr(mcrs_lint, expect(mcrs::marker_toggle, reason = "fixture"))]
pub fn register_toggling(app: &mut App) {
    app.add_systems(
        FixedUpdate,
        fixture_systems::toggles.run_if(resource_exists::<Enabled>),
    );
}

#[cfg_attr(mcrs_lint, expect(mcrs::exclusive_system, reason = "fixture"))]
pub fn register_exclusive(app: &mut App) {
    app.add_systems(
        FixedUpdate,
        fixture_systems::exclusive.run_if(resource_exists::<Enabled>),
    );
}

pub fn register_quiet(app: &mut App) {
    app.add_systems(
        FixedUpdate,
        fixture_systems::quiet.run_if(resource_exists::<Enabled>),
    );
}
