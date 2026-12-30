use bevy_app::{App, FixedUpdate};
use bevy_ecs::entity::Entity;
use bevy_ecs::schedule::IntoScheduleConfigs;
use mcrs_minecraft_engine_health::{Health, HealthPlugin, InitialHealth, spawn_health};
use mcrs_minecraft_engine_tick::TickSet;

pub(crate) fn app() -> App {
    let mut app = App::new();
    app.configure_sets(
        FixedUpdate,
        (
            TickSet::ClientInput,
            TickSet::Decide,
            TickSet::Simulate,
            TickSet::WorldWrite,
            TickSet::Project,
        )
            .chain(),
    );
    app.add_plugins(HealthPlugin);
    app
}

pub(crate) fn living(app: &mut App, health: f32) -> Entity {
    let entity = app.world_mut().spawn_empty().id();
    with_health(app, entity, health);
    entity
}

pub(crate) fn with_health(app: &mut App, entity: Entity, health: f32) {
    with_initial_health(app, entity, InitialHealth::new(health));
}

pub(crate) fn with_initial_health(app: &mut App, entity: Entity, initial: InitialHealth) {
    let world = app.world_mut();
    spawn_health(world.commands().entity(entity), initial);
    world.flush();
}

pub(crate) fn tick(app: &mut App) {
    app.world_mut().run_schedule(FixedUpdate);
}

pub(crate) fn health(app: &App, entity: Entity) -> Option<f32> {
    app.world()
        .get::<Health>(entity)
        .map(|health| health.state().health)
}
