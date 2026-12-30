use crate::first_looks::FirstSetup;
use crate::first_looks::first_looks;
use bevy_ecs::message::MessageReader;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Local;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use glam::DVec3;
use mcrs_minecraft_engine_dimension::EntityIdCounter;
use mcrs_minecraft_engine_entity::EntityIndex;
use mcrs_minecraft_engine_entity_data::NoAi;
use mcrs_minecraft_engine_entity_motion::BodyStart;
use mcrs_minecraft_engine_entity_motion::spawn_server_entity;
use mcrs_minecraft_engine_entity_motion_replication::NetworkIds;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob::MobSpawnRequest;
use mcrs_minecraft_engine_mob::MobSpawned;
use mcrs_minecraft_engine_mob::SpawnSetup;
use mcrs_minecraft_engine_mob_attributes::spawn_attributes;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity::attribute_bases;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::KeyedStream;
use mcrs_minecraft_entity_value::CustomName;
use mcrs_minecraft_item::Text;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_registries::CurrentRegistries;

pub(crate) fn spawn_mob_entities(
    mut commands: Commands,
    mut requests: MessageReader<MobSpawnRequest>,
    clock: Res<BirthClock>,
    registries: Option<Res<CurrentRegistries>>,
    mut ids: ResMut<EntityIdCounter>,
    network_ids: Option<Res<NetworkIds>>,
    index: Res<EntityIndex>,
    mut spawned_mobs: MessageWriter<MobSpawned>,
    mut batch: Local<Vec<MobSpawnRequest>>,
) {
    batch.clear();
    batch.extend(requests.read().cloned());
    batch.sort_by_key(|request| request.uuid);
    batch.dedup_by(|next, kept| {
        let repeated = next.uuid == kept.uuid;
        if repeated {
            tracing::warn!(
                uuid = next.uuid,
                "an entity with this UUID exists; the spawn is refused"
            );
        }
        repeated
    });
    let registries = registries.as_deref().map(|registries| &**registries);
    for request in batch.drain(..) {
        let key = EntityUuid::from_u128(request.uuid);
        if index.get(key).is_some() {
            tracing::warn!(
                uuid = request.uuid,
                "an entity with this UUID exists; the spawn is refused"
            );
            continue;
        }
        let entity_type = request.entity_type;
        if !MobSpawnRequest::accepts(entity_type) {
            tracing::warn!(?entity_type, "this type is not a mob; the spawn is refused");
            continue;
        }
        if !(request.position.is_finite() && request.velocity.0.is_finite()) {
            tracing::warn!(
                uuid = request.uuid,
                "the position or the velocity is not finite; the spawn is refused"
            );
            continue;
        }
        let id = ids.allocate(|id| network_ids.as_ref().is_some_and(|live| live.is_live(id)));
        let mut start = mob_start(request.position);
        start.body.flags.on_ground = request.extras.on_ground;
        start.body.velocity = request.velocity.0;
        start.orientation =
            OrientationState::facing(request.rotation.yaw(), request.rotation.pitch());
        let instances = attribute_bases(entity_type).map(AttributeInstances::new);
        let setup = match request.setup {
            SpawnSetup::First => {
                first_looks(entity_type, &KeyedStream::new(&key, clock.0), registries)
            }
            SpawnSetup::None => FirstSetup::default(),
        };
        let mut looks = setup.looks;
        looks.type_entries.extend(request.extras.looks.type_entries);
        let mob = Mob {
            looks,
            tags: request.extras.tags,
        };
        let mut spawned = commands.spawn_empty();
        if let Some(instances) = instances {
            spawn_attributes(spawned.reborrow(), instances);
        }
        spawned.insert(MotionId(id));
        if request.extras.no_ai {
            spawned.insert(NoAi(true));
        }
        if let Some(left_handed) = setup.left_handed {
            spawned.insert(left_handed);
        }
        spawn_server_entity(spawned.reborrow(), key, entity_type, start);
        spawned.insert((
            mob,
            request.extras.death_loot,
            CustomName(request.extras.custom_name.map(Text::text)),
        ));
        spawned_mobs.write(MobSpawned {
            entity: spawned.id(),
        });
    }
}

#[must_use]
pub fn mob_start(position: DVec3) -> BodyStart {
    BodyStart::new(BodyState {
        position,
        ..BodyState::default()
    })
}
