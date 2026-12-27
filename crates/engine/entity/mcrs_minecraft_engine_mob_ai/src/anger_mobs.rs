use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use mcrs_minecraft_core::Difficulty;
use mcrs_minecraft_core::WorldDifficulty;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_damage::HitRecord;
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_mob::AttackTarget;
use mcrs_minecraft_engine_mob::AttackTargetRequest;
use mcrs_minecraft_engine_mob::ExpectedTarget;
use mcrs_minecraft_engine_mob::TargetCause;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::KeyedStream;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_mob_ai::Anger;
use mcrs_minecraft_mob_ai::AngerDuration;
use mcrs_minecraft_mob_ai::AngerSenses;
use mcrs_minecraft_mob_ai::AngerUpdate;
use mcrs_minecraft_mob_ai::TargetCandidates;
use mcrs_minecraft_mob_ai::is_valid_target;

use crate::ai_candidates::AiCandidates;

pub(crate) fn update_anger(
    time: Res<GameTime>,
    difficulty: Res<WorldDifficulty>,
    rules: Option<Res<GameRules>>,
    candidates: AiCandidates,
    mut mobs: Query<(
        Entity,
        &EntityUuid,
        &mut Anger,
        &AngerDuration,
        &AttackTarget,
        Option<&HitRecord>,
    )>,
    mut commands: Commands,
) {
    let Ok(now) = u64::try_from(time.0) else {
        return;
    };
    let difficulty = difficulty.difficulty();
    let forgives = rules.is_none_or(|rules| rules.is_on(GameRule::ForgiveDeadPlayers));
    for (mob, key, mut anger, &duration, target, hits) in &mut mobs {
        let stored = target.get();
        let calm = anger.target.is_none() && anger.end_time.is_none() && stored.is_none();
        if calm && difficulty != Difficulty::Peaceful {
            continue;
        }
        let angry_at = anger.target.and_then(|key| candidates.candidate(key));
        let held = if stored == anger.target {
            angry_at
        } else {
            stored.and_then(|key| candidates.candidate(key))
        };
        let senses = AngerSenses {
            angry_at,
            stored_target: stored,
            attack_target: held
                .filter(|target| is_valid_target(difficulty, target))
                .map(|target| target.key),
            hurt_by: hits.and_then(HitRecord::hurt_by),
            forgive_dead_players: forgives,
            difficulty,
        };
        let mut next = *anger;
        let update = next.update(now, senses, duration, &KeyedStream::new(key, now));
        anger.set_if_neq(next);
        let expected = if update == AngerUpdate::Stop {
            Some(ExpectedTarget::Any)
        } else {
            held.is_none().then_some(ExpectedTarget::Stored(stored))
        };
        if let Some(expected) = expected
            && stored.is_some()
        {
            commands.queue(AttackTargetRequest {
                mob,
                target: None,
                expected,
                cause: TargetCause::Anger,
            });
        }
    }
}
