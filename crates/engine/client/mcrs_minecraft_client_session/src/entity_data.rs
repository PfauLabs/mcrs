use bevy::prelude::*;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_client_connection::{ConnectionEnd, close_connection_later};
use mcrs_minecraft_engine_entity_data::{EntityDataAppExt, ReceivedTarget};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_entity_kind::{LivingKind, Tame};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_value::{
    CustomName, FallFlying, FrozenTicks, Invisible, NameVisible, OnFire, PlayerSprinting, ShiftKey,
    Sitting, SleepingPosition, SpinAttacking, Swimming, UsingItem,
};
use mcrs_minecraft_item::Text;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_protocol::{Decode, Packet};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEntityData;
use mcrs_minecraft_protocol_field::WireLookup;
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_protocol_field::entity_data_index as index;
use mcrs_minecraft_registries::{CurrentRegistries, Named};

pub struct EntityDataPlugin;

impl Plugin for EntityDataPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(on_set_entity_data);
        app.received_data(EntityType::ALL)
            .entry(index::SHARED_FLAGS, |value, entity| {
                if let MetaDataValue::Byte(flags) = value {
                    let holds = |bit| flags.cast_unsigned() & bit != 0;
                    entity.set(OnFire(holds(index::SHARED_FLAG_ON_FIRE)));
                    entity.set(ShiftKey(holds(index::SHARED_FLAG_SHIFT)));
                    entity.set(PlayerSprinting(holds(index::SHARED_FLAG_SPRINT)));
                    entity.set(Swimming(holds(index::SHARED_FLAG_SWIMMING)));
                    entity.set(Invisible(holds(index::SHARED_FLAG_INVISIBLE)));
                    entity.set(FallFlying(holds(index::SHARED_FLAG_FALL_FLYING)));
                }
            })
            .entry(index::CUSTOM_NAME, |value, entity| {
                if let MetaDataValue::OptionalText(raw) = value {
                    let name = raw
                        .as_ref()
                        .and_then(|raw| Text::decode(&mut raw.as_bytes()).ok());
                    entity.set(CustomName(name));
                }
            })
            .entry(index::NAME_VISIBLE, |value, entity| {
                if let MetaDataValue::Boolean(visible) = value {
                    entity.set(NameVisible(*visible));
                }
            })
            .entry(index::TICKS_FROZEN, |value, entity| {
                if let MetaDataValue::VarInt(ticks) = value
                    && entity.target() == ReceivedTarget::Own
                {
                    entity.set(FrozenTicks(ticks.0));
                }
            });
        app.received_data(&kinds_that(|kind| LivingKind::of(kind).is_some()))
            .entry(index::LIVING_FLAGS, |value, entity| {
                if let MetaDataValue::Byte(flags) = value {
                    let holds = |bit| flags.cast_unsigned() & bit != 0;
                    entity.set(UsingItem(holds(index::LIVING_FLAG_USING_ITEM)));
                    entity.set(SpinAttacking(holds(index::LIVING_FLAG_SPIN_ATTACK)));
                }
            })
            .entry(index::SLEEPING_POSITION, |value, entity| {
                if let MetaDataValue::OptionalBlockPos(at) = value {
                    entity.set(SleepingPosition(*at));
                }
            });
        app.received_data(&kinds_that(|kind| Tame::of(kind).is_some()))
            .entry(index::TAME_FLAGS, |value, entity| {
                if let MetaDataValue::Byte(flags) = value {
                    let sitting = flags.cast_unsigned() & index::TAME_FLAG_SITTING != 0;
                    entity.set(Sitting(sitting));
                }
            });
    }
}

fn kinds_that(holds: impl Fn(EntityType) -> bool) -> Vec<EntityType> {
    let kinds = EntityType::ALL.iter().copied();
    kinds.filter(|&kind| holds(kind)).collect()
}

#[must_use]
pub fn initial_entity_data() -> impl Bundle {
    (
        (
            OnFire::default(),
            ShiftKey::default(),
            PlayerSprinting::default(),
            Swimming::default(),
            Invisible::default(),
            FallFlying::default(),
        ),
        CustomName::default(),
        NameVisible::default(),
        FrozenTicks::default(),
        UsingItem::default(),
        SpinAttacking::default(),
        SleepingPosition::default(),
    )
}

#[derive(EntityEvent, Debug)]
pub struct AcceptedEntityData {
    pub entity: Entity,
    received: Received<ClientboundSetEntityData<'static>>,
}

impl AcceptedEntityData {
    pub fn packet(&self) -> Option<ClientboundSetEntityData<'_>> {
        self.received.packet()
    }
}

const UNKNOWN_ID: &str = "an id is not an entry of the session registries";

fn on_set_entity_data(
    event: On<Received<ClientboundSetEntityData<'static>>>,
    registries: Option<Res<CurrentRegistries>>,
    table: Option<Res<ItemTable>>,
    blocks: Option<Res<Blocks>>,
    mut commands: Commands,
) {
    let Some(data) = event.packet() else {
        return;
    };
    let unreadable = data.metadata.0.iter().find_map(|entry| match &entry.value {
        MetaDataValue::Text(raw) | MetaDataValue::OptionalText(Some(raw)) => {
            Text::<Named>::decode(&mut raw.as_bytes()).err()
        }
        _ => None,
    });
    if let Some(error) = unreadable {
        refuse(
            commands,
            event.entity,
            format!("a text did not decode: {error}"),
        );
        return;
    }
    let checked = registries
        .as_deref()
        .zip(blocks.as_deref())
        .map(|(registries, blocks)| {
            let lookup = WireLookup::new(registries).with_blocks(blocks);
            match table.as_deref() {
                Some(table) => data
                    .metadata
                    .check(&lookup, &RegistryNames::new(registries, table)),
                None => data.metadata.check(&lookup, &NoNames),
            }
        });
    let cause = match checked {
        Some(Ok(())) => {
            commands.trigger(AcceptedEntityData {
                entity: event.entity,
                received: Received::new(event.entity, event.data().clone()),
            });
            return;
        }
        Some(Err(error)) => format!("{UNKNOWN_ID}: {error}"),
        None => UNKNOWN_ID.to_owned(),
    };
    refuse(commands, event.entity, cause);
}

fn refuse(mut commands: Commands, entity: Entity, cause: String) {
    close_connection_later(
        commands.reborrow(),
        entity,
        ConnectionEnd::PacketError {
            packet: ClientboundSetEntityData::NAME,
            cause,
        },
    );
}
