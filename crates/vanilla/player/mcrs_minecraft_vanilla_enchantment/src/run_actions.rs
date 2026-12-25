use bevy_ecs::message::MessageWriter;
use bevy_ecs::system::{Query, ResMut};
use mcrs_minecraft_damage::{DamageSource, Hit};
use mcrs_minecraft_enchantment_effects::PostAttackAction;
use mcrs_minecraft_engine_damage::{HitOrigin, HitTarget, PendingHits};
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_mob_effect::{EffectAction, EffectEdit};
use mcrs_minecraft_entity_key::{Cause, EntityUuid, WriterKey};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_mob_effect::{Effect, EffectDuration, EffectFlags};

use crate::pending_actions::PendingActions;
use crate::tool_wear::PendingWear;

pub(crate) fn run_actions(
    mut pending: ResMut<PendingActions>,
    owners: Query<(&EntityUuid, Option<&PlayerGameMode>)>,
    targets: Query<(&EntityUuid, Option<&Transform>, Option<&Body>)>,
    mut hits: ResMut<PendingHits>,
    mut wear: ResMut<PendingWear>,
    mut edits: MessageWriter<EffectEdit>,
) {
    for queued in pending.drain() {
        match queued.action {
            PostAttackAction::Damage {
                amount,
                damage_type,
            } => {
                let Ok((&owner, mode)) = owners.get(queued.owner) else {
                    continue;
                };
                let Ok((&key, transform, body)) = targets.get(queued.target) else {
                    continue;
                };
                let Some(position) = transform
                    .map(|transform| transform.translation)
                    .or_else(|| body.map(|body| body.state().position))
                else {
                    continue;
                };
                let mut source = DamageSource::of(u32::from(damage_type.number()));
                source.cause = Cause {
                    causing: Some(owner),
                    direct: Some(owner),
                };
                source.by_creative_player = mode.is_some_and(|mode| mode.0 == GameMode::Creative);
                hits.push(
                    HitTarget {
                        entity: queued.target,
                        key,
                        position,
                    },
                    WriterKey::Entity { key: owner },
                    Hit::new(amount, source),
                    HitOrigin::Reaction,
                    None,
                );
            }
            PostAttackAction::Wear { amount } => {
                wear.push(queued.stack, queued.owner, queued.slot, amount);
            }
            PostAttackAction::Status {
                kind,
                duration,
                amplifier,
            } => {
                edits.write(EffectEdit {
                    target: queued.target,
                    action: EffectAction::Add(Effect::new(
                        kind,
                        amplifier,
                        EffectDuration::Ticks(duration),
                        EffectFlags::default(),
                    )),
                });
            }
        }
    }
}
