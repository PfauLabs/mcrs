use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::query::{QueryData, With, Without};
use bevy_ecs::system::{Populated, Res, ResMut};
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block::eyes_in_water;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_damage::{Air, AirStep, Breath, DamageSource, Hit, Lungs};
use mcrs_minecraft_engine_damage::{Dying, HitOrigin, HitTarget, PendingHits};
use mcrs_minecraft_engine_dimension::InDimension;
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player::PlayerSignal;
use mcrs_minecraft_engine_player_state::PlayerBody;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_key::{EntityUuid, WriterKey};
use mcrs_minecraft_game_mode::{Abilities, PlayerGameMode};
use mcrs_minecraft_mob_effect::ActiveEffects;
use mcrs_minecraft_replication::MobSignal;
use mcrs_minecraft_volume::BlockVolume;
use mcrs_voxel::BlockPos;

use crate::drowning_types::DrowningTypes;

const DROWN_DAMAGE: f32 = 2.0;

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct Breather {
    entity: Entity,
    uuid: &'static EntityUuid,
    transform: &'static Transform,
    body: PlayerBody,
    dimension: &'static InDimension,
    mode: &'static PlayerGameMode,
    attributes: Option<&'static Attributes>,
    effects: Option<&'static ActiveEffects>,
    air: &'static mut Air,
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
        let body = self.body.dimensions();
        let eye = body.eye(self.transform.translation);
        eyes_in_water(blocks, eye, body.width, |pos| view.block(pos).ok())
            && !view
                .block(BlockPos::from(eye))
                .is_ok_and(|state| blocks.block_index(state) == Some(Block::BubbleColumn.id()))
    }
}

pub(crate) fn tick_player_air(
    mut players: Populated<Breather, (With<Player>, Without<Dying>)>,
    world: WorldView,
    blocks: Res<Blocks>,
    clock: Res<BirthClock>,
    types: Res<DrowningTypes>,
    mut pending: ResMut<PendingHits>,
    mut signals: MessageWriter<PlayerSignal>,
) {
    for mut player in &mut players {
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
        player.air.set_if_neq(air);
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
                HitOrigin::Other,
                None,
            );
        }
    }
}
