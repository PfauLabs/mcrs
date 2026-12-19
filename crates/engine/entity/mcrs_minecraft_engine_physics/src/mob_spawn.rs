use crate::first_looks::first_looks;
use bevy_ecs::message::MessageReader;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use core::mem;
use glam::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_damage::HealthState;
use mcrs_minecraft_engine_damage::InitialHealth;
use mcrs_minecraft_engine_damage::spawn_health;
use mcrs_minecraft_engine_dimension::CellEntityIds;
use mcrs_minecraft_engine_entity_motion::BodyStart;
use mcrs_minecraft_engine_entity_motion::spawn_server_body;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_entity_motion_state::MotionKind;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob::MobChanges;
use mcrs_minecraft_engine_mob::MobIndex;
use mcrs_minecraft_engine_mob::MobSpawnRequest;
use mcrs_minecraft_engine_mob::SpawnSetup;
use mcrs_minecraft_engine_mob::Spawned;
use mcrs_minecraft_engine_mob_attributes::spawn_attributes;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity::EntityTypeData;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::KeyedStream;
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::Category;
use mcrs_minecraft_motion_state::MotionRow;
use mcrs_minecraft_motion_state::TravelState;
use mcrs_minecraft_pose::Dimensions;
use mcrs_minecraft_protocol_field::entity::MobLooks;
use mcrs_minecraft_registries::CurrentRegistries;
use std::collections::VecDeque;

#[derive(Resource, Debug, Default)]
pub(crate) struct WaitingSpawns(VecDeque<MobSpawnRequest>);

pub(crate) fn has_waiting_spawns(waiting: Res<WaitingSpawns>) -> bool {
    !waiting.0.is_empty()
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "the metadata entries move into the `Mob` component of each spawned mob"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(1))]
pub(crate) fn spawn_mob_entities(
    mut commands: Commands,
    mut requests: MessageReader<MobSpawnRequest>,
    clock: Res<BirthClock>,
    registries: Option<Res<CurrentRegistries>>,
    mut ids: ResMut<CellEntityIds>,
    index: Res<MobIndex>,
    mut changes: ResMut<MobChanges>,
    mut waiting: ResMut<WaitingSpawns>,
) {
    let waiting = &mut waiting.0;
    let start = waiting.len();
    waiting.extend(requests.read().cloned());
    let queued = waiting.make_contiguous();
    if let Some(new) = queued.get_mut(start..) {
        new.sort_by_key(|request| request.uuid);
    }
    let kept = drop_repeated_uuids(queued, start);
    waiting.truncate(kept);
    let registries = registries.as_deref().map(|registries| &**registries);
    while let Some(front) = waiting.front() {
        let key = EntityUuid::from_u128(front.uuid);
        if index.get(key).is_some() {
            tracing::warn!(
                uuid = front.uuid,
                "a mob with this UUID exists; the spawn is refused"
            );
            waiting.pop_front();
            continue;
        }
        let entity_type = front.kind.entity_type;
        if EntityTypeData::of(entity_type).is_none() {
            tracing::warn!(
                ?entity_type,
                "this mob type has no type data; the spawn is refused"
            );
            waiting.pop_front();
            continue;
        }
        let Some(id) = ids.allocate() else {
            break;
        };
        let Some(request) = waiting.pop_front() else {
            break;
        };
        let row = mob_row(request.kind);
        let mut start = mob_body(request.position);
        start.body.flags.on_ground = request.extras.on_ground;
        if request.extras.no_ai {
            start.travel = TravelState::Closed;
        }
        let health = mob_health(request.kind);
        let mut looks = match request.setup {
            SpawnSetup::First => {
                first_looks(request.kind, &KeyedStream::new(&key, clock.0), registries)
            }
            SpawnSetup::None => MobLooks::default(),
        };
        looks.no_ai = request.extras.no_ai;
        let mob = Mob {
            looks,
            custom_name: request.extras.custom_name,
            tags: request.extras.tags,
        };
        let mut spawned = commands.spawn_empty();
        if let Some(bases) = request.kind.attribute_bases() {
            spawn_attributes(spawned.reborrow(), AttributeInstances::new(bases));
        }
        spawned.insert((MotionKind(row), MotionId(id), Age::new(0)));
        spawn_server_body(spawned.reborrow(), key, request.kind.entity_type, start);
        spawned.insert(mob);
        let entity = spawned.id();
        spawn_health(spawned.reborrow(), InitialHealth::new(health.health));
        changes.push_spawned(Spawned::new(
            entity,
            id,
            key,
            start.body,
            start.orientation,
            health,
        ));
    }
}

fn drop_repeated_uuids(queued: &mut [MobSpawnRequest], start: usize) -> usize {
    let mut kept = start;
    for next in start..queued.len() {
        let Some(uuid) = queued.get(next).map(|request| request.uuid) else {
            break;
        };
        let earlier = queued.get(..kept).unwrap_or_default();
        let repeated = earlier.last().is_some_and(|last| last.uuid == uuid)
            || earlier
                .get(..start)
                .unwrap_or_default()
                .iter()
                .any(|request| request.uuid == uuid);
        if repeated {
            tracing::warn!(uuid, "a mob with this UUID exists; the spawn is refused");
            continue;
        }
        if let Some([first, .., last]) = queued.get_mut(kept..=next) {
            mem::swap(first, last);
        }
        kept += 1;
    }
    kept
}

#[must_use]
pub fn mob_row(kind: &EntityTypeData) -> MotionRow {
    MotionRow::living(
        Category::Walker,
        Dimensions::scalable(kind.width, kind.height).with_eye_height(kind.eye_height),
    )
}

#[must_use]
pub fn mob_body(position: DVec3) -> BodyStart {
    BodyStart::living(BodyState {
        position,
        ..BodyState::default()
    })
}

#[must_use]
pub fn mob_health(kind: &EntityTypeData) -> HealthState {
    let max_health = kind
        .attribute_bases()
        .and_then(|bases| bases.base(Attribute::MaxHealth))
        .unwrap_or_default();
    HealthState::new(max_health as f32)
}
