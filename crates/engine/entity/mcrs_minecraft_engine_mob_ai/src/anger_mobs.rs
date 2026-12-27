use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Message;
use bevy_ecs::message::MessageReader;
use bevy_ecs::query::With;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::SystemParam;
use bevy_ecs::world::EntityWorldMut;
use mcrs_minecraft_core::WorldDifficulty;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion::Contacts;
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
use mcrs_minecraft_mob_ai::TargetCandidates;
use mcrs_minecraft_mob_ai::alert_box;
use mcrs_minecraft_mob_ai::is_valid_target;

use crate::ai_candidates::AiCandidates;
use crate::mind_commands::calm_mob;
use crate::mind_commands::drop_grudge;

type AngryMob = (
    Entity,
    &'static EntityUuid,
    &'static mut Anger,
    &'static AngerDuration,
    &'static AttackTarget,
);

#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub(crate) struct UniversalAngerSpread {
    pub(crate) mob: Entity,
    pub(crate) others_within: Option<f64>,
}

#[derive(SystemParam)]
pub(crate) struct AngryMobs<'w, 's> {
    time: Res<'w, GameTime>,
    mobs: Query<'w, 's, (&'static mut Anger, &'static AngerDuration)>,
    commands: Commands<'w, 's>,
}

impl AngryMobs<'_, '_> {
    fn anger_at_every_player(&mut self, mob: Entity, key: EntityUuid) {
        let Ok(now) = u64::try_from(self.time.0) else {
            return;
        };
        let Ok((mut anger, &duration)) = self.mobs.get_mut(mob) else {
            return;
        };
        anger.set_if_neq(Anger::at_every_player(
            now,
            duration,
            &KeyedStream::new(&key, now),
        ));
        self.commands
            .entity(mob)
            .queue_silenced(|mob: EntityWorldMut| drop_grudge(mob, TargetCause::Anger));
    }
}

pub(crate) fn spread_universal_anger(
    mut spreads: MessageReader<UniversalAngerSpread>,
    candidates: AiCandidates,
    mobs: Query<(&EntityUuid, &EntityType, &Transform), With<Contacts>>,
    mut sorted: Local<Vec<(EntityUuid, UniversalAngerSpread)>>,
    mut angry: AngryMobs,
) {
    sorted.extend(
        spreads
            .read()
            .filter_map(|&spread| Some((*mobs.get(spread.mob).ok()?.0, spread))),
    );
    sorted.sort_unstable_by_key(|(proposer, _)| *proposer);
    for (proposer, UniversalAngerSpread { mob, others_within }) in sorted.drain(..) {
        let Ok((_, &kind, transform)) = mobs.get(mob) else {
            continue;
        };
        angry.anger_at_every_player(mob, proposer);
        let Some(range) = others_within else {
            continue;
        };
        let bounds = alert_box(transform.translation, range);
        candidates.each_of_types(bounds, &[kind], |receiver| {
            if receiver.key != proposer
                && let Some(mob) = candidates.entity(receiver.key)
            {
                angry.anger_at_every_player(mob, receiver.key);
            }
        });
    }
}

pub(crate) fn update_anger(
    time: Res<GameTime>,
    difficulty: Res<WorldDifficulty>,
    rules: Res<GameRules>,
    candidates: AiCandidates,
    mut mobs: Query<AngryMob>,
    mut commands: Commands,
) {
    let Ok(now) = u64::try_from(time.0) else {
        return;
    };
    let difficulty = difficulty.difficulty();
    let forgives = rules.is_on(GameRule::ForgiveDeadPlayers);
    for (mob, key, mut anger, &duration, target) in &mut mobs {
        let stored = target.get();
        if anger.target.is_none() && anger.end_time.is_none() && stored.is_none() {
            continue;
        }
        let Some(bounds) = candidates.bounds(mob) else {
            continue;
        };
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
        let update = next.update(now, senses, duration, &KeyedStream::new(key, now));
        anger.set_if_neq(next);
        if update == AngerUpdate::Stop {
            commands
                .entity(mob)
                .queue(|mob: EntityWorldMut| calm_mob(mob, TargetCause::Anger));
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
