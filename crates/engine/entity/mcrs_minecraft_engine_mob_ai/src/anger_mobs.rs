use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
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
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_mob_ai::Anger;
use mcrs_minecraft_mob_ai::AngerDuration;
use mcrs_minecraft_mob_ai::AngerSenses;
use mcrs_minecraft_mob_ai::AngerUpdate;
use mcrs_minecraft_mob_ai::PlayerFlags;
use mcrs_minecraft_mob_ai::TargetCandidates;
use mcrs_minecraft_mob_ai::valid_target;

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
        Option<&AttackTarget>,
        Option<&mut HitRecord>,
    )>,
    mut requests: MessageWriter<AttackTargetRequest>,
) {
    let Ok(now) = u64::try_from(time.0) else {
        return;
    };
    let difficulty = difficulty.difficulty();
    let forgives = rules.map_or_else(
        || GameRules::default().is_on(GameRule::ForgiveDeadPlayers),
        |rules| rules.is_on(GameRule::ForgiveDeadPlayers),
    );
    for (mob, key, mut anger, &duration, target, hits) in &mut mobs {
        let stored = target.and_then(|target| target.get());
        let calm = *anger == Anger::default() && stored.is_none();
        if calm && difficulty != Difficulty::Peaceful {
            continue;
        }
        let angry_at = anger.target.and_then(|key| candidates.candidate(key));
        let senses = AngerSenses {
            dead_target: angry_at
                .filter(|target| {
                    (target.kind != EntityType::Player || forgives)
                        && !target.flags.contains(PlayerFlags::ALIVE)
                })
                .map(|target| target.key),
            attack_target: valid_target(&candidates, difficulty, stored),
            unreachable_player: angry_at
                .filter(|target| {
                    target.kind == EntityType::Player
                        && target.flags.contains(PlayerFlags::INVULNERABLE)
                })
                .map(|target| target.key),
            difficulty,
        };
        let mut next = *anger;
        let update = next.update(now, senses, duration, &KeyedStream::new(key, now));
        anger.set_if_neq(next);
        if update == AngerUpdate::Keep {
            continue;
        }
        if let Some(mut hits) = hits
            && hits.hurt_by().is_some()
        {
            hits.clear_hurt_by();
        }
        if stored.is_some() {
            requests.write(AttackTargetRequest {
                mob,
                target: None,
                expected: ExpectedTarget::Any,
                cause: TargetCause::Anger,
            });
        }
    }
}
