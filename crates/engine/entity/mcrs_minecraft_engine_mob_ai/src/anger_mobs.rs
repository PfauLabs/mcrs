use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::query::Or;
use bevy_ecs::query::With;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use mcrs_minecraft_core::WorldDifficulty;
use mcrs_minecraft_damage::HurtBy;
use mcrs_minecraft_engine_bus::GameTime;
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
use mcrs_minecraft_mob_ai::remembers_hurt_by;

use crate::ai_candidates::AiCandidates;

type Grudging = Or<(With<Anger>, With<HurtBy>)>;

type AngryMob = (
    &'static mut Anger,
    &'static AngerDuration,
    &'static AttackTarget,
);

pub(crate) fn update_anger(
    time: Res<GameTime>,
    difficulty: Res<WorldDifficulty>,
    rules: Option<Res<GameRules>>,
    candidates: AiCandidates,
    mut mobs: Query<(Entity, &EntityUuid, Option<AngryMob>, Option<&HurtBy>), Grudging>,
    mut commands: Commands,
) {
    let Ok(now) = u64::try_from(time.0) else {
        return;
    };
    let next_think = now.saturating_add(1);
    let difficulty = difficulty.difficulty();
    let forgives = rules.is_none_or(|rules| rules.is_on(GameRule::ForgiveDeadPlayers));
    for (mob, key, angry, hurt_by) in &mut mobs {
        let mut update = AngerUpdate::Keep;
        if let Some((mut anger, &duration, target)) = angry
            && let stored = target.get()
            && (anger.target.is_some() || anger.end_time.is_some() || stored.is_some())
            && let Some(bounds) = candidates.bounds(mob)
        {
            let angry_at = anger.target.and_then(|key| candidates.candidate(key));
            let held = if stored == anger.target {
                angry_at
            } else {
                stored.and_then(|key| candidates.candidate(key))
            };
            let senses = AngerSenses {
                bounds,
                angry_at,
                attack_target: held
                    .filter(|target| is_valid_target(difficulty, target))
                    .map(|target| target.key),
                forgive_dead_players: forgives,
                difficulty,
            };
            let mut next = *anger;
            update = next.update(now, senses, duration, &KeyedStream::new(key, now));
            anger.set_if_neq(next);
            if update == AngerUpdate::Stop && stored.is_some() {
                commands.queue(AttackTargetRequest {
                    mob,
                    target: None,
                    expected: ExpectedTarget::Any,
                    cause: TargetCause::Anger,
                });
            }
        }
        if let Some(&hit) = hurt_by
            && (update == AngerUpdate::Stop
                || !remembers_hurt_by(hit, candidates.candidate(hit.attacker).as_ref(), next_think))
        {
            commands.entity(mob).remove::<HurtBy>();
        }
    }
}

pub(crate) fn holds_a_target(mobs: Query<&AttackTarget>) -> bool {
    mobs.iter().any(|target| target.get().is_some())
}

pub(crate) fn drop_lost_targets(
    difficulty: Res<WorldDifficulty>,
    candidates: AiCandidates,
    mobs: Query<(Entity, &AttackTarget)>,
    mut commands: Commands,
) {
    let difficulty = difficulty.difficulty();
    for (mob, target) in &mobs {
        let stored = target.get();
        let lost = stored.is_some_and(|key| {
            !candidates
                .candidate(key)
                .is_some_and(|target| is_valid_target(difficulty, &target))
        });
        if lost {
            commands.queue(AttackTargetRequest {
                mob,
                target: None,
                expected: ExpectedTarget::Stored(stored),
                cause: TargetCause::Lost,
            });
        }
    }
}
