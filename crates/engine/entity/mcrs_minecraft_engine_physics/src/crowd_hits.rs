use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_body_grid::CROWD_DAMAGE;
use mcrs_minecraft_damage::DamageSource;
use mcrs_minecraft_damage::Hit;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_damage::Crowd;
use mcrs_minecraft_engine_damage::HitTarget;
use mcrs_minecraft_engine_damage::PendingHits;
use mcrs_minecraft_engine_damage::time_in_tick;
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_entity_motion::CrowdCandidates;
use mcrs_minecraft_engine_entity_motion::Expired;
use mcrs_minecraft_entity_key::WriterKey;

use crate::crowd_damage_type::CrowdDamageType;
use crate::entity_motion_plugin::push_rules;

pub(crate) fn has_crowds(crowds: Res<CrowdCandidates>) -> bool {
    !crowds.entries().is_empty()
}

pub(crate) fn hit_crowds(
    crowds: Res<CrowdCandidates>,
    expired: Res<Expired>,
    damage_type: Res<CrowdDamageType>,
    time: Option<Res<GameTime>>,
    rules: Option<Res<GameRules>>,
    mut pending: ResMut<PendingHits>,
) {
    let Some(damage_type) = damage_type.0 else {
        return;
    };
    let hit = Hit::new(CROWD_DAMAGE, DamageSource::of(damage_type));
    let limit = i64::from(push_rules(rules.as_deref()).max_entity_cramming) - 1;
    let now = time_in_tick(time.as_deref());
    let gone = expired.entries();
    for candidate in crowds.entries() {
        if gone
            .binary_search_by_key(&candidate.key, |expiry| expiry.key)
            .is_ok()
        {
            continue;
        }
        let crowd = Crowd {
            members: crowds.members(candidate),
            counts: candidate.counts,
            limit,
        };
        let target = HitTarget {
            entity: candidate.entity,
            key: candidate.key,
            position: candidate.position,
        };
        pending.push(
            target,
            WriterKey::Entity { key: candidate.key },
            now,
            hit,
            Some(crowd),
        );
    }
}
