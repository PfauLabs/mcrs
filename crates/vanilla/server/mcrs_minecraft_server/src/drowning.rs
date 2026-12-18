use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{Commands, DetectChangesMut, Query, Res, ResMut, Single, With};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::resource_exists;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_collision_shape::FluidKind;
use mcrs_minecraft_collision_table::BlockWorld;
use mcrs_minecraft_collision_world::{block_at, fluid_at};
use mcrs_minecraft_damage::{
    AirSupply, DROWNING_DAMAGE, DamageSource, Hit, Vitals, tick_air_supply,
};
use mcrs_minecraft_engine_block::eye_position;
use mcrs_minecraft_engine_damage::{DamageRequest, DamageSet, PendingHits};
use mcrs_minecraft_engine_dimension::{Dimension, GameRules};
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_mob::PhysicsTables;
use mcrs_minecraft_engine_player_state::PlayerBody;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_engine_tick::{BirthClock, TickSet};
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_key::{EntityUuid, WriterKey, YzxPos, mix};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::rl;

#[derive(Clone, Copy, Debug, Default)]
pub struct DrowningPlugin;

impl Plugin for DrowningPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PendingHits>()
            .add_observer(give_player_air_supply)
            .add_systems(
                FixedUpdate,
                tick_player_drowning
                    .run_if(resource_exists::<PhysicsTables>)
                    .in_set(TickSet::WorldWrite)
                    .after(DamageSet::Collect)
                    .before(DamageSet::Filter),
            );
    }
}

fn give_player_air_supply(add: On<Add<Player>>, mut commands: Commands) {
    commands
        .entity(add.event().entity)
        .insert_if_new(AirSupply::default());
}

fn air_roll(tick: u64, uuid: EntityUuid) -> u8 {
    let [high, low] = uuid.words();
    (mix(tick ^ high ^ low) >> 56) as u8
}

#[expect(
    clippy::too_many_arguments,
    reason = "drowning ticks players against the dimension world, registries, game rules, clock and damage queue"
)]
fn tick_player_drowning(
    dimension: Single<Entity, With<Dimension>>,
    world: WorldView,
    tables: Res<PhysicsTables>,
    rules: Option<Res<GameRules>>,
    registries: Option<Res<CurrentRegistries>>,
    clock: Option<Res<BirthClock>>,
    mut pending: ResMut<PendingHits>,
    mut players: Query<
        (
            Entity,
            &EntityUuid,
            &Transform,
            PlayerBody,
            &PlayerGameMode,
            Option<&AttributeInstances>,
            Option<&Vitals>,
            &mut AirSupply,
        ),
        With<Player>,
    >,
) {
    let Some(blocks) = world.get(*dimension) else {
        return;
    };
    let block_world = BlockWorld {
        blocks: &blocks,
        table: tables.collision(),
    };
    let drowning_enabled = rules
        .as_deref()
        .is_none_or(|rules| rules.is_on(GameRule::DrowningDamage));
    let drown_damage_type = registries
        .as_deref()
        .and_then(|registries| {
            registries.id_of(rl!("minecraft:damage_type"), rl!("minecraft:drown"))
        })
        .map(u32::from);
    let now = clock.as_deref().map_or(0, |clock| clock.0);
    for (entity, uuid, transform, body, mode, attributes, vitals, mut air) in &mut players {
        if vitals.is_some_and(|vitals| !vitals.is_alive()) {
            continue;
        }
        let eye = eye_position(transform.translation, body.dimensions());
        let eye_cell = block_at(eye);
        let eyes_in_water =
            fluid_at(&block_world, tables.collision(), eye_cell).is_some_and(|sample| {
                sample.kind == FluidKind::Water
                    && sample.bubble_column.is_none()
                    && eye.y < f64::from(eye_cell.y) + f64::from(sample.surface_height)
            });
        let oxygen_bonus = attributes
            .and_then(|attributes| attributes.value(Attribute::OxygenBonus))
            .unwrap_or(0.0);
        let respiration_level = oxygen_bonus.clamp(0.0, f64::from(u8::MAX)) as u8;
        let invulnerable = matches!(mode.0, GameMode::Creative | GameMode::Spectator);
        let mut next = *air;
        let should_drown = tick_air_supply(
            &mut next,
            eyes_in_water,
            respiration_level,
            false,
            invulnerable,
            air_roll(now, *uuid),
        );
        air.set_if_neq(next);
        if should_drown
            && drowning_enabled
            && let Some(damage_type) = drown_damage_type
        {
            let sequence = u32::try_from(pending.len()).unwrap_or(u32::MAX);
            pending.push(DamageRequest::new(
                entity,
                Hit::new(DROWNING_DAMAGE, DamageSource::of(damage_type)),
                WriterKey::Block {
                    pos: YzxPos::from(eye_cell),
                },
                now,
                sequence,
            ));
        }
    }
}
