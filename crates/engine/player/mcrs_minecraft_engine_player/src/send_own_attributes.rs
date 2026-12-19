use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::system::{Local, Query, ResMut};
use bevy_ecs::world::Ref;
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_engine_mob_attributes::{AttributeChanged, Attributes};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_entity_attribute::AttributeSnapshot;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundUpdateAttributes;
use mcrs_minecraft_replication::{AttributeState, PlayerData};

use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, send_own_entity_state};
use mcrs_minecraft_engine_player_state::player_network_id;
use mcrs_minecraft_engine_shared::{OpLevelAnnounced, Replicated, TileEvents};

type OwnPlayers<'w, 's> = Query<
    'w,
    's,
    (
        Ref<'static, Attributes>,
        &'static Owner,
        Option<&'static Replicated>,
    ),
>;

pub(crate) fn send_own_attributes(
    mut changes: MessageReader<AttributeChanged>,
    mut announced: MessageReader<OpLevelAnnounced>,
    players: OwnPlayers,
    mut writer: MessageWriter<OutboundPlayerPacket>,
    mut events: Option<ResMut<TileEvents>>,
    mut owed: Local<Vec<(Entity, Attribute)>>,
) {
    owed.clear();
    for change in changes.read() {
        if change.attribute.definition().syncable && players.contains(change.target) {
            owed.push((change.target, change.attribute));
        }
    }
    owed.sort_unstable();
    owed.dedup();
    if let Some(events) = events.as_deref_mut() {
        publish_changes(&owed, &players, events);
    }
    for announcement in announced.read() {
        let Ok((attributes, ..)) = players.get(announcement.player) else {
            continue;
        };
        if !attributes.is_added() {
            continue;
        }
        for instance in attributes.instances().set().instances() {
            if instance.attribute().definition().syncable {
                owed.push((announcement.player, instance.attribute()));
            }
        }
    }
    owed.sort_unstable();
    owed.dedup();
    for entries in owed.chunk_by(|left, right| left.0 == right.0) {
        let Some(&(player, _)) = entries.first() else {
            continue;
        };
        let Ok((attributes, &Owner(session), _)) = players.get(player) else {
            continue;
        };
        let instances = attributes.instances();
        let snapshots: Vec<AttributeSnapshot<'_>> = entries
            .iter()
            .filter_map(|&(_, attribute)| instances.snapshot(attribute))
            .collect();
        if snapshots.is_empty() {
            continue;
        }
        let packet = ClientboundUpdateAttributes {
            entity_id: VarInt(player_network_id(session)),
            attributes: snapshots,
        };
        send_own_entity_state(&mut writer, session, &packet, "attributes");
    }
}

fn publish_changes(owed: &[(Entity, Attribute)], players: &OwnPlayers, events: &mut TileEvents) {
    for &(player, attribute) in owed {
        let Ok((attributes, _, Some(replicated))) = players.get(player) else {
            continue;
        };
        let instance = attributes.instances().set().instance(attribute).cloned();
        events.push(
            replicated.tile,
            replicated.id,
            EntityEvent::Data(
                PlayerData::Attribute(AttributeState {
                    attribute,
                    instance,
                })
                .into(),
            ),
        );
    }
}
