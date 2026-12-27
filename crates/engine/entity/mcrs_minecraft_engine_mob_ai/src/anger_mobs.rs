use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_damage::HitRecord;
use mcrs_minecraft_engine_mob::AttackTarget;
use mcrs_minecraft_engine_mob::AttackTargetRequest;
use mcrs_minecraft_engine_mob::TargetCause;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_mob_ai::Anger;
use mcrs_minecraft_mob_ai::AngerDuration;
use mcrs_minecraft_mob_ai::AngerUpdate;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_random::legacy::LegacyRandom;

const DURATION: AngerDuration = AngerDuration {
    shortest: 400,
    longest: 780,
};

pub(crate) fn update_anger(
    time: Res<GameTime>,
    seed: Res<WorldSeed>,
    mut mobs: Query<(
        Entity,
        &EntityUuid,
        &mut Anger,
        Option<&AttackTarget>,
        Option<&mut HitRecord>,
    )>,
    mut requests: MessageWriter<AttackTargetRequest>,
) {
    let Ok(now) = u64::try_from(time.0) else {
        return;
    };
    for (mob, key, mut anger, target, hits) in &mut mobs {
        let target = target.and_then(|target| target.get());
        let mut random = LegacyRandom::new(seed.0 ^ key.words()[0] ^ now);
        let mut next = *anger;
        let update = next.update(now, target, DURATION, &mut random);
        anger.set_if_neq(next);
        if update == AngerUpdate::Stop {
            if let Some(mut hits) = hits {
                hits.clear_hurt_by();
            }
            requests.write(AttackTargetRequest {
                mob,
                target: None,
                cause: TargetCause::Anger,
            });
        }
    }
}
