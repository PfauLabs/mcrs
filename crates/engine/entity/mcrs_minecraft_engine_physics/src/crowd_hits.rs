use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_collision_query::CROWD_DAMAGE;
use mcrs_minecraft_damage::DamageSource;
use mcrs_minecraft_damage::Hit;
use mcrs_minecraft_engine_damage::Crowd;
use mcrs_minecraft_engine_damage::HitTarget;
use mcrs_minecraft_engine_damage::PendingHits;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion::CrowdCandidates;
use mcrs_minecraft_engine_entity_motion::Crowding;
use mcrs_minecraft_engine_entity_motion::Expired;
use mcrs_minecraft_entity_key::WriterKey;

pub(crate) fn has_crowds(crowds: Res<CrowdCandidates>) -> bool {
    !crowds.entries().is_empty()
}

pub(crate) fn hit_crowds(
    crowds: Res<CrowdCandidates>,
    expired: Res<Expired>,
    crowding: Res<Crowding>,
    positions: Query<&Transform>,
    mut pending: ResMut<PendingHits>,
) {
    let Some(damage_type) = crowding.damage_type else {
        return;
    };
    let hit = Hit::new(CROWD_DAMAGE, DamageSource::of(damage_type));
    let limit = i64::from(crowding.rules.max_entity_cramming) - 1;
    let gone = expired.entries();
    for candidate in crowds.entries() {
        if gone
            .binary_search_by_key(&candidate.key, |expiry| expiry.key)
            .is_ok()
        {
            continue;
        }
        let Ok(transform) = positions.get(candidate.entity) else {
            continue;
        };
        let crowd = Crowd {
            members: crowds.members(candidate),
            counts: candidate.counts,
            limit,
        };
        let target = HitTarget {
            entity: candidate.entity,
            key: candidate.key,
            position: transform.translation,
        };
        pending.push(
            target,
            WriterKey::Entity { key: candidate.key },
            hit,
            Some(crowd),
        );
    }
}
