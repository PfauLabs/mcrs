use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::{entity::Entity, query::With, system::Commands, system::Local, system::Query};
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_entity_data::NoAi;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_entity_value::CustomName;

/// Turns the AI of the pig `Stays` off or on each 200 ticks. Its mind and its goals stay.
pub(crate) struct NapPlugin;

impl Plugin for NapPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(|app: &mut App| {
            app.add_systems(FixedUpdate, nap.run_if(nap_is_due));
        });
    }
}

fn nap_is_due(mut ticks: Local<u8>) -> bool {
    *ticks = (*ticks + 1) % 200;
    *ticks == 0
}

fn nap(mobs: Query<(Entity, &CustomName, Option<&NoAi>), With<Mob>>, mut commands: Commands) {
    for (mob, name, no_ai) in mobs {
        if name.0.as_ref().and_then(|name| name.collapse_to_string()) != Some("Stays") {
            continue;
        }
        let asleep = no_ai == Some(&NoAi(true));
        commands.entity(mob).insert(NoAi(!asleep));
    }
}
