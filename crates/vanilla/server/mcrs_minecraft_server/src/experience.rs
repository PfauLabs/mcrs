use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Entity, Query, Res, With};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::on_message;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_engine_block::BlockSimulationSet;
use mcrs_minecraft_engine_block_update::BlockBroken;
use mcrs_minecraft_engine_damage::{DamageSet, Died};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_player_state::PlayerFileState;
use mcrs_minecraft_engine_tick::{BirthClock, TickSet};
use mcrs_minecraft_entity_key::{EntityUuid, mix};

#[derive(Clone, Copy, Debug, Default)]
pub struct ExperienceAwardsPlugin;

impl Plugin for ExperienceAwardsPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<BlockBroken>()
            .add_message::<Died>()
            .add_systems(
                FixedUpdate,
                (
                    award_mob_kill_experience.run_if(on_message::<Died>),
                    award_block_break_experience.run_if(on_message::<BlockBroken>),
                )
                    .chain()
                    .in_set(TickSet::WorldWrite)
                    .after(BlockSimulationSet)
                    .after(DamageSet::Apply)
                    .before(DamageSet::Report),
            );
    }
}

fn sample_inclusive(min: i32, max: i32, seed: u64) -> i32 {
    if max <= min {
        return min.max(0);
    }
    let span = (max - min) as u64 + 1;
    min + (mix(seed) % span) as i32
}

fn award_block_break_experience(
    mut broken: MessageReader<BlockBroken>,
    blocks: Option<Res<Blocks>>,
    clock: Option<Res<BirthClock>>,
    mut players: Query<&mut PlayerFileState, With<Player>>,
) {
    let Some(blocks) = blocks else {
        return;
    };
    let tick = clock.map_or(0, |c| c.0);
    for event in broken.read() {
        if !event.harvests {
            continue;
        }
        let Some(exp_id) = blocks.0.state(event.state).experience else {
            continue;
        };
        let Some(provider) = blocks.0.experience_drop(exp_id) else {
            continue;
        };
        let (min, max) = provider.bounds();
        let seed = tick
            ^ ((event.at.x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
            ^ ((event.at.y as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9))
            ^ ((event.at.z as u64).wrapping_mul(0x94D0_49BB_1331_11EB));
        let points = sample_inclusive(min, max, seed);
        if points > 0
            && let Ok(mut state) = players.get_mut(event.breaker)
        {
            state.give_experience_points(points);
        }
    }
}

fn award_mob_kill_experience(
    mut deaths: MessageReader<Died>,
    mobs: Query<&Mob>,
    clock: Option<Res<BirthClock>>,
    mut players: Query<(Entity, &EntityUuid, &mut PlayerFileState), With<Player>>,
) {
    let tick = clock.map_or(0, |c| c.0);
    for death in deaths.read() {
        let Ok(mob) = mobs.get(death.target) else {
            continue;
        };
        let Some(killer_uuid) = death.source.cause.causing.or(death.source.cause.direct) else {
            continue;
        };
        let seed = tick ^ death.target.to_bits() ^ (mob.kind.entity_type as u64);
        let points = if mob.kind.baby_scale.is_some() {
            sample_inclusive(1, 3, seed)
        } else {
            5
        };
        for (_, uuid, mut state) in &mut players {
            if *uuid == killer_uuid {
                state.give_experience_points(points);
                break;
            }
        }
    }
}
