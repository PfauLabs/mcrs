use bevy_app::{App, Plugin, PreUpdate};
use bevy_ecs::prelude::*;
use mcrs_minecraft_registries::CurrentRegistries;

use mcrs_minecraft_environment::{WorldClock, WorldClocks};

pub struct WorldClockPlugin;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct WorldClockSystems;

impl Plugin for WorldClockPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WorldClocks>().add_systems(
            PreUpdate,
            seed_clocks.run_if(resource_exists_and_changed::<CurrentRegistries>),
        );
    }
}

fn seed_clocks(mut clocks: ResMut<WorldClocks>, registries: Res<CurrentRegistries>) {
    let count = registries
        .registry::<WorldClock>()
        .map_or(0, |registry| registry.values().len());
    if clocks.len() != count {
        clocks.reconcile(count);
    }
}
