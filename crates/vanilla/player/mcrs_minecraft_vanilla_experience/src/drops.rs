use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::query::With;
use bevy_ecs::system::{Query, Res};
use glam::DVec3;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_enchantment_key::enchantment_effect_component_type_keys::EnchantmentEffectComponentType;
use mcrs_minecraft_engine_block_update::BlockBroken;
use mcrs_minecraft_engine_damage::Died;
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_player_state::PlayerFileState;
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_key::{BirthSource, EntityUuid, KeyedStream};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_player_holders::EnchantmentEffects;
use mcrs_minecraft_random::legacy::LegacyRandom;

use crate::experience_math::player_death_reward;
use crate::orb::ExperienceSpawnRequest;

pub(crate) fn drop_block_experience(
    mut broken: MessageReader<BlockBroken>,
    blocks: Option<Res<Blocks>>,
    rules: Option<Res<GameRules>>,
    effects: Option<Res<EnchantmentEffects>>,
    clock: Option<Res<BirthClock>>,
    breakers: Query<(Option<&Slots>, Option<&Selected>, Option<&EntityUuid>)>,
    stacks: Option<Stacks>,
    mut spawns: MessageWriter<ExperienceSpawnRequest>,
) {
    let Some(blocks) = blocks.as_deref() else {
        broken.clear();
        return;
    };
    if rules
        .as_deref()
        .is_some_and(|rules| !rules.is_on(GameRule::BlockDrops))
    {
        broken.clear();
        return;
    }
    let tick = clock.map_or(0, |clock| clock.0);
    for harvest in broken.read() {
        if !harvest.harvests {
            continue;
        }
        let Some(provider) = blocks
            .state(harvest.state)
            .experience
            .and_then(|id| blocks.experience_drop(id))
        else {
            continue;
        };
        let breaker_row = breakers.get(harvest.breaker).ok();
        let slots = breaker_row.and_then(|row| row.0);
        let selected = breaker_row.and_then(|row| row.1);
        let breaker_uuid = breaker_row.and_then(|row| row.2);
        let main_hand =
            slots.and_then(|slots| slots.get(usize::from(selected.map_or(0, |slot| slot.0))));
        let silk_touch =
            effects
                .as_deref()
                .zip(stacks.as_ref())
                .is_some_and(|(effects, stacks)| {
                    main_hand
                        .and_then(|stack| stacks.view(stack))
                        .is_some_and(|view| {
                            let enchantments: Option<Enchantments<'_>> = view.get();
                            enchantments.is_some_and(|enchantments| {
                                effects.any_has(
                                    &enchantments,
                                    EnchantmentEffectComponentType::BlockExperience,
                                )
                            })
                        })
                });
        if silk_touch {
            continue;
        }
        let seed_key = breaker_uuid.copied().unwrap_or_default();
        let stream = KeyedStream::new(&seed_key, tick);
        let pos_mix = (u64::from(harvest.at.x.cast_unsigned()) << 40)
            ^ (u64::from(harvest.at.y.cast_unsigned()) << 20)
            ^ u64::from(harvest.at.z.cast_unsigned());
        let seed = ((stream.unit(0) * u64::MAX as f64) as u64) ^ pos_mix;
        let mut rng = LegacyRandom::new(seed);
        let amount = provider.sample(&mut rng);
        if amount <= 0 {
            continue;
        }
        spawns.write(ExperienceSpawnRequest {
            position: DVec3::new(
                f64::from(harvest.at.x) + 0.5,
                f64::from(harvest.at.y) + 0.5,
                f64::from(harvest.at.z) + 0.5,
            ),
            direction: DVec3::ZERO,
            amount,
            source: BirthSource::Block(harvest.at),
            split: true,
        });
    }
}

pub(crate) fn drop_player_experience(
    mut deaths: MessageReader<Died>,
    rules: Option<Res<GameRules>>,
    players: Query<
        (
            &PlayerFileState,
            Option<&EntityUuid>,
            Option<&PlayerGameMode>,
        ),
        With<Player>,
    >,
    mut spawns: MessageWriter<ExperienceSpawnRequest>,
) {
    if rules
        .as_deref()
        .is_some_and(|rules| rules.is_on(GameRule::KeepInventory))
    {
        deaths.clear();
        return;
    }
    for death in deaths.read() {
        let Ok((file_state, uuid, mode)) = players.get(death.target) else {
            continue;
        };
        if mode.is_some_and(|mode| mode.0 == GameMode::Spectator) {
            continue;
        }
        let amount = player_death_reward(file_state.xp_level);
        if amount <= 0 {
            continue;
        }
        spawns.write(ExperienceSpawnRequest {
            position: death.position,
            direction: DVec3::ZERO,
            amount,
            source: BirthSource::Entity(uuid.copied().unwrap_or_default()),
            split: true,
        });
    }
}
