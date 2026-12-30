use std::num::NonZeroU32;

use bevy_ecs::prelude::*;
use glam::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_client_player::LocalPlayerAvatar;
use mcrs_minecraft_client_session::{
    AcceptedEntityData, CurrentDimension, InSession, JoinedGame, LocalPlayer, LocalPlayerSpawned,
    insert_entity_form,
};
use mcrs_minecraft_engine_entity::{Passengers, Riding};
use mcrs_minecraft_engine_entity_data::{ReceivedData, ReceivedEntity, ReceivedTarget};
use mcrs_minecraft_engine_mob_attributes::{
    AttributeChanged, AttributeEdit, Attributes, spawn_attributes,
};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_section::LargestEntity;
use mcrs_minecraft_entity::attribute_bases;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_entity_key::{Cause, EntityUuid};
use mcrs_minecraft_entity_kind::kind::insert_kind;
use mcrs_minecraft_entity_kind::{has_kind, is_living};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_value::{EntityScale, ShownHealth};
use mcrs_minecraft_entity_visual::{
    ClientEntity, EntityFormQuery, Equipment, KindData, KindTicks, Living, Motion, OrbTurn,
    PlayerPoseTicks, entity_box, is_simulated,
};
use mcrs_minecraft_entity_visual_frame::{ArmSwing, WardenEvents};
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_motion_state::{Age, BodyState, Rotation, Transform, Velocity};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundAddEntity, ClientboundDamageEvent, ClientboundEntityEvent, ClientboundHurtAnimation,
    ClientboundRemoveEntities, ClientboundRotateHead, ClientboundSetEquipment,
    ClientboundSwingAnimation, ClientboundUpdateAttributes,
};
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_protocol_field::{Hand, SwingAnimationKind, entity_data_index};
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource_id::Id;

use crate::add_entity_data::AddEntityData;
use crate::fuse::{FUSE_INDEX, Fuse};
use crate::item_entity_stack::{ITEM_STACK_INDEX, ItemEntityStack};
use crate::network_entities::NetworkEntities;
use crate::passengers::{on_set_passengers, remember_carried_player};
use crate::receive_movement;
use crate::remembered_vehicle::RememberedVehicle;
use crate::velocity_approach::VelocityApproach;
use mcrs_minecraft_engine_entity_motion::{BodyStart, NoGravity, OrbTarget, insert_motion};

pub const WORLD_LIMIT: f64 = 3.0e7;
pub const DEATH_EVENT: i8 = ClientboundEntityEvent::DIED;

#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct EntityDamaged {
    pub entity: Entity,
    pub damage_type: Id<DamageType>,
    pub cause: Cause,
    pub source_position: Option<DVec3>,
}

fn grow_to_form(
    insert: On<Insert<(KindData, EntityScale)>>,
    entities: Query<(&EntityType, EntityFormQuery)>,
    mut largest: ResMut<LargestEntity>,
) {
    if let Ok((&kind, form)) = entities.get(insert.entity) {
        let bounds = entity_box(kind, form.into(), &KindTicks::LARGEST, DVec3::ZERO);
        let reach = (-bounds.min).max(bounds.max);
        largest.grow(
            2.0 * reach.x.max(reach.z) as f32,
            bounds.max.y as f32,
            -bounds.min.y as f32,
        );
    }
}

pub(crate) fn add_observers(app: &mut bevy_app::App) {
    app.add_observer(grow_to_form);
    app.add_observer(on_add_entity)
        .add_observer(on_remove_entities)
        .add_observer(on_rotate_head)
        .add_observer(on_set_entity_data)
        .add_observer(on_set_equipment)
        .add_observer(on_update_attributes)
        .add_observer(on_damage_event)
        .add_observer(on_hurt_animation)
        .add_observer(on_entity_event)
        .add_observer(on_warden_event)
        .add_observer(on_swing)
        .add_observer(on_enter_dimension)
        .add_observer(on_local_player_spawned)
        .add_observer(on_set_passengers);
    receive_movement::add_observers(app);
}

fn on_add_entity(
    event: On<Received<ClientboundAddEntity>>,
    mut entities: ResMut<NetworkEntities>,
    mut remembered: ResMut<RememberedVehicle>,
    mut commands: Commands,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    remembered.forget_id(packet.id.0);
    let client = ClientEntity {
        network_id: packet.id.0,
        uuid: packet.uuid,
    };
    let kind = packet.kind;
    let position = DVec3::new(
        packet.pos.x.clamp(-WORLD_LIMIT, WORLD_LIMIT),
        packet.pos.y,
        packet.pos.z.clamp(-WORLD_LIMIT, WORLD_LIMIT),
    );
    let transform = Transform::from_translation(position).with_rotation(Rotation::new(
        packet.yaw.to_degrees(),
        packet.pitch.to_degrees(),
    ));
    let mut spawned = commands.spawn((
        client,
        kind,
        Motion::new(transform, packet.pos),
        Age::new(0),
        InSession(event.entity),
    ));
    insert_kind(spawned.reborrow(), kind);
    insert_entity_form(spawned.reborrow(), kind);
    let velocity = packet.movement.0;
    if is_simulated(kind) {
        let start = BodyStart::new(BodyState {
            position,
            velocity,
            ..BodyState::default()
        });
        insert_motion(spawned.reborrow(), kind, start);
        match kind {
            EntityType::ExperienceOrb => {
                spawned.insert((OrbTarget::default(), OrbTurn::default()));
            }
            EntityType::Tnt => {
                spawned.insert(Fuse::default());
            }
            EntityType::Item => {
                spawned.insert(ItemEntityStack::default());
            }
            EntityType::FallingBlock => {
                spawned.insert(AddEntityData(packet.data.0));
            }
            _ => {}
        }
    } else {
        spawned.insert(Velocity(velocity));
    }
    spawned.insert(transform);
    if kind == EntityType::Player {
        spawned.insert((PlayerPoseTicks::default(), VelocityApproach::default()));
    }
    if is_living(kind) {
        let head_yaw = match kind {
            EntityType::ArmorStand => packet.yaw,
            _ => packet.head_yaw,
        };
        spawned.insert((Living::new(head_yaw.to_degrees()), Equipment::default()));
        if let Some(bases) = attribute_bases(kind) {
            spawn_attributes(spawned.reborrow(), AttributeInstances::new(bases));
        }
    } else if !has_kind(kind) {
        tracing::debug!(
            kind = kind.as_static_str(),
            "the entity type has no kind; the entity gets no kind component"
        );
    }
    let spawned = spawned.id();
    if let Some(replaced) = entities.insert(client.network_id, spawned) {
        commands.entity(replaced).despawn();
    }
}

fn on_remove_entities(
    event: On<Received<ClientboundRemoveEntities>>,
    mut entities: ResMut<NetworkEntities>,
    riding: Query<&Riding>,
    own_player: Query<Entity, With<LocalPlayer>>,
    mut remembered: ResMut<RememberedVehicle>,
    mut commands: Commands,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    for id in packet.entity_ids {
        if let Some(entity) = entities.remove(id.0) {
            remember_carried_player(entity, id.0, &riding, &own_player, &mut remembered);
            commands.entity(entity).despawn();
        }
    }
}

fn on_enter_dimension(
    _event: On<Insert<CurrentDimension>>,
    mut entities: ResMut<NetworkEntities>,
    mut commands: Commands,
) {
    entities.despawn_all(commands.reborrow());
}

fn on_local_player_spawned(event: On<LocalPlayerSpawned>, mut commands: Commands) {
    commands
        .entity(event.entity)
        .try_remove::<(Riding, Passengers)>();
}

fn on_rotate_head(
    event: On<Received<ClientboundRotateHead>>,
    entities: Res<NetworkEntities>,
    mut living: Query<&mut Living>,
) {
    if let Some(packet) = event.packet()
        && let Some(entity) = entities.get(packet.entity_id.0)
        && let Ok(mut living) = living.get_mut(entity)
    {
        living.head_turn.start(packet.y_head_rot.to_degrees());
    }
}

fn on_set_entity_data(
    event: On<AcceptedEntityData>,
    entities: Res<NetworkEntities>,
    mut query: Query<(
        &EntityType,
        Option<&mut Fuse>,
        Option<&mut ItemEntityStack>,
        Option<&mut NoGravity>,
    )>,
    received: Res<ReceivedData>,
    mut commands: Commands,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let Some(entity) = entities.get(packet.entity_id.0) else {
        return;
    };
    let Ok((&kind, mut fuse, mut stack, mut gravity)) = query.get_mut(entity) else {
        return;
    };
    let entries = &packet.metadata.0;
    received.receive(
        kind,
        entries,
        &mut ReceivedEntity::new(ReceivedTarget::Other, commands.entity(entity)),
    );
    for entry in entries {
        match (
            entry.index,
            &entry.value,
            fuse.as_mut(),
            stack.as_mut(),
            gravity.as_mut(),
        ) {
            (FUSE_INDEX, MetaDataValue::VarInt(ticks), Some(fuse), _, _) => {
                fuse.set_if_neq(Fuse(ticks.0));
            }
            (ITEM_STACK_INDEX, MetaDataValue::Slot(item), _, Some(stack), _) => {
                if stack.0 != *item {
                    stack.0 = item.clone();
                }
            }
            (
                entity_data_index::NO_GRAVITY,
                MetaDataValue::Boolean(no_gravity),
                _,
                _,
                Some(gravity),
            ) => {
                gravity.set_if_neq(NoGravity(*no_gravity));
            }
            _ => {}
        }
    }
}

fn on_set_equipment(
    event: On<Received<ClientboundSetEquipment>>,
    entities: Res<NetworkEntities>,
    table: Option<Res<ItemTable>>,
    registries: Option<Res<CurrentRegistries>>,
    mut equipment: Query<&mut Equipment>,
) {
    if let Some(packet) = event.packet()
        && let (Some(table), Some(registries)) = (table, registries)
        && let Some(entity) = entities.get(packet.entity_id.0)
        && let Ok(mut equipment) = equipment.get_mut(entity)
    {
        let names = RegistryNames::new(&registries, &table);
        for (slot, stack) in packet.slots {
            let held = stack.read(&names).unwrap_or_else(|error| {
                tracing::warn!("an equipment stack does not read: {error}");
                None
            });
            equipment.set(slot, held);
        }
    }
}

fn on_update_attributes(
    event: On<Received<ClientboundUpdateAttributes<'static>>>,
    entities: Res<NetworkEntities>,
    connections: Query<&JoinedGame>,
    living: Query<(), With<Attributes>>,
    mut commands: Commands,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let network_id = packet.entity_id.0;
    let own = connections
        .get(event.entity)
        .is_ok_and(|joined| joined.player_id == network_id);
    if own {
        return;
    }
    let Some(entity) = entities.get(network_id) else {
        return;
    };
    if !living.contains(entity) {
        return;
    }
    for edit in AttributeEdit::replacements(entity, &packet.attributes) {
        match edit {
            Ok(edit) => {
                commands.trigger(edit);
            }
            Err(error) => {
                tracing::warn!(%error, "the server sent an attribute entry that the client skips");
            }
        }
    }
}

pub(crate) fn sync_scale(
    mut changes: MessageReader<AttributeChanged>,
    entities: Query<(&Attributes, Option<&EntityScale>), Without<LocalPlayer>>,
    mut commands: Commands,
) {
    for change in changes.read() {
        if change.attribute != Attribute::Scale {
            continue;
        }
        let Ok((attributes, held)) = entities.get(change.target) else {
            continue;
        };
        if let Some(scale) = attributes.instances().value(Attribute::Scale)
            && held.copied().unwrap_or_default().0 != scale
        {
            commands.entity(change.target).insert(EntityScale(scale));
        }
    }
}

fn on_damage_event(
    event: On<Received<ClientboundDamageEvent>>,
    entities: Res<NetworkEntities>,
    connections: Query<&JoinedGame>,
    own_player: Query<Entity, With<LocalPlayer>>,
    avatar: Query<Entity, With<LocalPlayerAvatar>>,
    clients: Query<&ClientEntity>,
    registries: Option<Res<CurrentRegistries>>,
    mut living: Query<&mut Living>,
    mut damaged: MessageWriter<EntityDamaged>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let network_id = packet.entity_id.0;
    let own = connections
        .get(event.entity)
        .is_ok_and(|joined| joined.player_id == network_id);
    let (entity, drawn) = if own {
        (own_player.single().ok(), avatar.single().ok())
    } else {
        let entity = entities.get(network_id);
        (entity, entity)
    };
    if let Some(drawn) = drawn
        && let Ok(mut living) = living.get_mut(drawn)
    {
        living.hurt();
        living.walk.hurt();
    }
    let (Some(entity), Some(types), Ok(wire)) = (
        entity,
        registries
            .as_ref()
            .and_then(|registries| registries.entries::<DamageType>()),
        u16::try_from(packet.damage_type.0),
    ) else {
        return;
    };
    let Some(damage_type) = Id::checked(wire, types.len()) else {
        return;
    };
    let uuid_of = |shifted_id: i32| {
        let network_id = shifted_id.checked_sub(1)?;
        let entity = entities.get(network_id)?;
        let client = clients.get(entity).ok()?;
        Some(EntityUuid(client.uuid))
    };
    damaged.write(EntityDamaged {
        entity,
        damage_type,
        cause: Cause {
            causing: uuid_of(packet.cause_entity_id.0),
            direct: uuid_of(packet.direct_entity_id.0),
        },
        source_position: packet.source_position,
    });
}

fn on_hurt_animation(
    event: On<Received<ClientboundHurtAnimation>>,
    entities: Res<NetworkEntities>,
    connections: Query<&JoinedGame>,
    avatar: Query<Entity, With<LocalPlayerAvatar>>,
    mut living: Query<&mut Living>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let network_id = packet.entity_id.0;
    let own = connections
        .get(event.entity)
        .is_ok_and(|joined| joined.player_id == network_id);
    let drawn = if own {
        avatar.single().ok()
    } else {
        entities.get(network_id)
    };
    if let Some(drawn) = drawn
        && let Ok(mut living) = living.get_mut(drawn)
    {
        living.hurt();
    }
}

fn on_entity_event(
    event: On<Received<ClientboundEntityEvent>>,
    entities: Res<NetworkEntities>,
    living: Query<(), With<Living>>,
    mut commands: Commands,
) {
    if let Some(packet) = event.packet()
        && packet.entity_status == DEATH_EVENT
        && let Some(entity) = entities.get(packet.entity_id)
        && living.contains(entity)
    {
        commands.entity(entity).insert(ShownHealth(0.0));
    }
}

fn on_warden_event(
    event: On<Received<ClientboundEntityEvent>>,
    entities: Res<NetworkEntities>,
    clients: Query<(&EntityType, &Age)>,
    mut commands: Commands,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let field: fn(&mut WardenEvents) -> &mut Option<u32> = match packet.entity_status {
        ClientboundEntityEvent::WARDEN_VIBRATION => |events| &mut events.vibration,
        ClientboundEntityEvent::WARDEN_SONIC_BOOM => |events| &mut events.sonic_boom,
        _ => return,
    };
    if let Some(entity) = entities.get(packet.entity_id)
        && let Ok((&EntityType::Warden, age)) = clients.get(entity)
    {
        let start = age.next();
        commands
            .entity(entity)
            .entry::<WardenEvents>()
            .or_default()
            .and_modify(move |mut events| *field(&mut events) = Some(start));
    }
}

fn on_swing(
    event: On<Received<ClientboundSwingAnimation>>,
    entities: Res<NetworkEntities>,
    living: Query<&Age, (With<Living>, Without<LocalPlayer>)>,
    mut commands: Commands,
) {
    if let Some(packet) = event.packet()
        && packet.hand == Hand::Main
        && packet.animation != SwingAnimationKind::None
        && let Some(duration) = u32::try_from(packet.duration.0)
            .ok()
            .and_then(NonZeroU32::new)
        && let Some(entity) = entities.get(packet.entity_id.0)
        && let Ok(age) = living.get(entity)
    {
        commands.entity(entity).insert(ArmSwing {
            start: age.next(),
            duration,
        });
    }
}
