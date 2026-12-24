use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::lifecycle::Add;
use bevy_ecs::message::MessageReader;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::system::{Commands, Query, Res, ResMut};
use mcrs_minecraft_engine_damage::{DamageSet, Damaged, Health, PendingHits};
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_entity_data::{CustomName, NameVisible};
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_text::IntoText;

/// Shows the health of each mob in its name, and halves the damage of each sweep hit.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HealthNamesPlugin;

impl Plugin for HealthNamesPlugin {
    fn build(&self, app: &mut App) {
        // Mobs and hits belong to a dimension world, so all the systems run there.
        app.add_dimension_plugin(DimensionHealthNamesPlugin);
    }
}

#[derive(Clone, Copy)]
struct DimensionHealthNamesPlugin;

impl Plugin for DimensionHealthNamesPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(name_new_mob).add_systems(
            FixedUpdate,
            (
                halve_sweeps
                    .run_if(hits_wait)
                    .in_set(DamageSet::PacketFilter),
                rename_hurt_mobs
                    .run_if(on_message::<Damaged>)
                    .in_set(DamageSet::Report),
            ),
        );
    }
}

// The spawn inserts `Mob` last, so the mob has its health here, and the name goes into its first packets.
fn name_new_mob(mob: On<Add<Mob>>, healths: Query<&Health>, mut commands: Commands) {
    if let Ok(health) = healths.get(mob.entity) {
        commands
            .entity(mob.entity)
            .insert((health_name(health), NameVisible(true)));
    }
}

// Only a hit renames a mob. A plugin that heals mobs with `HealthRequest`, or lowers their maximum
// health, must insert the name there too.
fn rename_hurt_mobs(
    mut damaged: MessageReader<Damaged>,
    mobs: Query<&Health, With<Mob>>,
    mut commands: Commands,
) {
    for hit in damaged.read() {
        if let Ok(health) = mobs.get(hit.target) {
            // An `insert` is the whole update: each viewer gets the new name in this tick.
            commands.entity(hit.target).insert(health_name(health));
        }
    }
}

fn health_name(health: &Health) -> CustomName {
    CustomName(Some(format!("{:.1} HP", health.state().health).into_text()))
}

// The attribute tells the linter of this repository that the condition fires on an event.
#[cfg_attr(mcrs_lint, mcrs::event_condition)]
fn hits_wait(hits: Res<PendingHits>) -> bool {
    !hits.is_empty()
}

// A sweep hit follows its primary hit. Only the amount changes: the knockback stays.
fn halve_sweeps(mut hits: ResMut<PendingHits>) {
    hits.map_amounts(|request| match request.follows {
        Some(_) => request.hit.amount * 0.5,
        None => request.hit.amount,
    });
}
