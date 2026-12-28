use crate::first_setup::FirstSetup;
use crate::first_setup::first_setup;
use bevy_ecs::message::MessageReader;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Local;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use glam::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_engine_dimension::EntityIdCounter;
use mcrs_minecraft_engine_entity_data::CustomName;
use mcrs_minecraft_engine_entity_data::NoAi;
use mcrs_minecraft_engine_entity_motion::BodyStart;
use mcrs_minecraft_engine_entity_motion::spawn_server_entity;
use mcrs_minecraft_engine_entity_motion_replication::NetworkIds;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_mob::EntityIndex;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob::MobSpawnRequest;
use mcrs_minecraft_engine_mob::MobSpawned;
use mcrs_minecraft_engine_mob::SpawnSetup;
use mcrs_minecraft_engine_mob_attributes::spawn_attributes;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity::attribute_bases;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_attribute::InstanceEdit;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::KeyedStream;
use mcrs_minecraft_entity_kind::{has_kind, is_mob};
use mcrs_minecraft_item::Text;
use mcrs_minecraft_motion_state::BodyState;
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
        if !has_kind(entity_type) {
            tracing::warn!(
                ?entity_type,
                "this mob type has no kind; the spawn is refused"
            );
            continue;
        }
        if !is_mob(entity_type) {
            tracing::warn!(?entity_type, "this type is not a mob; the spawn is refused");
            continue;
        }
        let id = ids.allocate(|id| network_ids.as_ref().is_some_and(|live| live.is_live(id)));
        let mut start = mob_start(request.position);
        start.body.flags.on_ground = request.extras.on_ground;
        let mut instances = attribute_bases(entity_type).map(AttributeInstances::new);
        let setup = match request.setup {
            SpawnSetup::First => {
                first_setup(entity_type, &KeyedStream::new(&key, clock.0), registries)
            }
            SpawnSetup::None => FirstSetup::default(),
        };
        if let Some(instances) = &mut instances
            && let Some(modifier) = setup.follow_range
            && let Err(error) =
                instances.apply(Attribute::FollowRange, &InstanceEdit::Put(modifier))
        {
            tracing::warn!(?entity_type, ?error, "the follow range bonus is refused");
        }
        let mob = Mob {
            looks: setup.looks,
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
