use mcrs_minecraft_entity_kind::{
    ClientMotion, LivingKind, TrackingRange, TracksVelocity, UpdateInterval,
};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol_field::entity::MobLooks;
use mcrs_minecraft_replication::{MobSpawn, MobState, SpawnLook};
use uuid::Uuid;

pub(crate) fn mob_spawn(entity_type: EntityType, state: MobState) -> MobSpawn {
    MobSpawn {
        entity_type,
        tracking_range: TrackingRange::of(entity_type),
        update_interval: UpdateInterval::of(entity_type),
        tracks_velocity: TracksVelocity::of(entity_type),
        client_motion: ClientMotion::of(entity_type),
        living: LivingKind::of(entity_type).is_some(),
        uuid: Uuid::nil(),
        state,
        look: SpawnLook::Mob(MobLooks::default()),
        entries: Vec::new(),
    }
}
