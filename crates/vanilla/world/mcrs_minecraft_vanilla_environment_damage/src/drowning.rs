use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::query::{QueryData, With};
use bevy_ecs::system::{Commands, Populated, Res, ResMut};
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block::eyes_in_water;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_damage::{DamageSource, Hit};
use mcrs_minecraft_engine_damage::{HitTarget, PendingHits};
use mcrs_minecraft_engine_dimension::InDimension;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_health::Health;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player::PlayerSignal;
use mcrs_minecraft_engine_player_state::PlayerShape;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_key::{EntityUuid, WriterKey};
use mcrs_minecraft_environment_damage::{Air, AirStep, Breath, Lungs};
use mcrs_minecraft_game_mode::{Abilities, PlayerGameMode};
use mcrs_minecraft_mob_effect::ActiveEffects;
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_replication::MobSignal;
use mcrs_minecraft_volume::BlockVolume;
use mcrs_voxel::BlockPos;

use crate::drowning_types::DrowningTypes;

const DROWN_DAMAGE: f32 = 2.0;

#[derive(QueryData)]
pub(crate) struct Breather {
    entity: Entity,
    uuid: &'static EntityUuid,
    transform: &'static Transform,
    shape: PlayerShape,
    dimension: &'static InDimension,
    mode: &'static PlayerGameMode,
    attributes: Option<&'static Attributes>,
    effects: Option<&'static ActiveEffects>,
    air: &'static Air,
    health: Option<&'static Health>,
}

impl BreatherItem<'_, '_> {
    fn lungs(&self, player_breathes_water: bool) -> Lungs {
        Lungs {
            breathes_water: self.effects.is_some_and(ActiveEffects::breathes_water),
            holds_breath: self.effects.is_some_and(ActiveEffects::holds_breath),
            cannot_drown: player_breathes_water || Abilities::new(self.mode.0).invulnerable,
        }
    }

    fn submerged(&self, blocks: &Blocks, world: &WorldView) -> bool {
        let Some(view) = world.get(self.dimension.0) else {
            return false;
        };
        let size = self.shape.dimensions();
        let eye = size.eye(self.transform.translation);
        eyes_in_water(blocks, eye, size.width, |pos| view.block(pos).ok())
            && !view
                .block(BlockPos::from(eye))
                .is_ok_and(|state| blocks.block_index(state) == Some(Block::BubbleColumn.id()))
    }
}

pub(crate) fn tick_player_air(
    players: Populated<Breather, With<Player>>,
    world: WorldView,
    blocks: Res<Blocks>,
    clock: Res<BirthClock>,
    types: Res<DrowningTypes>,
    mut pending: ResMut<PendingHits>,
    mut signals: MessageWriter<PlayerSignal>,
    mut commands: Commands,
) {
    for player in &players {
        if !player.health.is_none_or(Health::has_health) {
            continue;
        }
        let under_water = player.lungs(types.player_breathes_water).under_water();
        let breath = if under_water == Breath::Refill || !player.submerged(&blocks, &world) {
            Breath::Refill
        } else {
            under_water
        };
        let oxygen_bonus = player
            .attributes
            .and_then(|attributes| attributes.instances().value(Attribute::OxygenBonus))
            .unwrap_or(0.0);
        let mut air = *player.air;
        let step = air.breathe(breath, oxygen_bonus, player.uuid, clock.0);
        if air != *player.air {
            commands.entity(player.entity).try_insert(air);
        }
        if step == AirStep::Breathes {
            continue;
        }
        signals.write(PlayerSignal::new(player.entity, MobSignal::Drown));
        if let Some(damage_type) = types.damage_type {
            pending.push(
                HitTarget {
                    entity: player.entity,
                    key: *player.uuid,
                    position: player.transform.translation,
                },
                WriterKey::Entity { key: *player.uuid },
                Hit::new(DROWN_DAMAGE, DamageSource::of(damage_type)),
                None,
            );
        }
    }
}
