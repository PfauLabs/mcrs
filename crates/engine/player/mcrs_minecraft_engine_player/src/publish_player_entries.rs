use bevy_ecs::change_detection::{DetectChanges, Ref};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::query::{Added, Changed, Or, QueryData};
use bevy_ecs::system::{Populated, Query, ResMut};
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_damage::Air;
use mcrs_minecraft_engine_damage::{Dying, Health};
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEntityData;
use mcrs_minecraft_protocol_field::entity::{Metadata, MetadataEntry};
use mcrs_minecraft_protocol_field::entity_data_index::{SHARED_FLAG_SHIFT, SHARED_FLAG_SPRINT};
use mcrs_minecraft_replication::{PlayerData, PlayerEntries};

use crate::replicated::Replicated;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, send_own_entity_state};
use mcrs_minecraft_engine_player_state::{
    ClientInfo, PlayerSprinting, ShiftKey, player_network_id,
};
use mcrs_minecraft_engine_shared::{PlayerEnteredWorld, TileEvents};

#[derive(QueryData)]
pub(crate) struct EntrySources {
    pose: Ref<'static, Pose>,
    shift: Ref<'static, ShiftKey>,
    sprinting: Ref<'static, PlayerSprinting>,
    health: Option<Ref<'static, Health>>,
    air: Option<Ref<'static, Air>>,
    dying: Option<Ref<'static, Dying>>,
    info: Option<Ref<'static, ClientInfo>>,
}

type EntrySourceChanged = Or<(
    Changed<Pose>,
    Changed<ShiftKey>,
    Changed<PlayerSprinting>,
    Changed<Health>,
    Changed<Air>,
    Added<Dying>,
    Changed<ClientInfo>,
)>;

impl EntrySourcesItem<'_, '_> {
    #[must_use]
    pub(crate) fn entries(&self) -> PlayerEntries {
        let mut entries = PlayerEntries {
            pose: self.shown_pose(),
            air: self.air.as_deref().copied().unwrap_or_default(),
            ..PlayerEntries::default()
        };
        if let Some(info) = &self.info {
            entries.main_arm = info.main_arm;
            entries.skin_parts = info.displayed_skin_parts;
        }
        if self.shift.0 {
            entries.shared_flags |= SHARED_FLAG_SHIFT;
        }
        if self.sprinting.is_sprinting() {
            entries.shared_flags |= SHARED_FLAG_SPRINT;
        }
        if let Some(health) = &self.health {
            entries.health = health.state().health;
        }
        entries
    }

    fn shown_pose(&self) -> Pose {
        let died = self.dying.as_ref().is_some_and(|dying| dying.died());
        if self.health.is_some() && died {
            Pose::Dying
        } else {
            *self.pose
        }
    }

    fn changed_entries(&self) -> Vec<MetadataEntry<'static>> {
        let [shared_flags, air, health, main_arm, skin_parts] = self.entries().for_own_player();
        let flags_changed = self.shift.is_changed() || self.sprinting.is_changed();
        let air_changed = self.air.as_ref().is_some_and(Ref::is_changed);
        let health_changed = self.health.as_ref().is_some_and(Ref::is_changed);
        let info_changed = self.info.as_ref().is_some_and(Ref::is_changed);
        [
            (shared_flags, flags_changed),
            (air, air_changed),
            (health, health_changed),
            (main_arm, info_changed),
            (skin_parts, info_changed),
        ]
        .into_iter()
        .filter_map(|(entry, changed)| changed.then_some(entry))
        .collect()
    }
}

pub(crate) fn send_entered_entries(
    mut entered: MessageReader<PlayerEnteredWorld>,
    players: Query<(&Owner, EntrySources)>,
    mut writer: MessageWriter<OutboundPlayerPacket>,
) {
    for (&Owner(session), sources) in players
        .iter_many(entered.read().map(|entry| entry.player))
        .flatten()
    {
        send_own_entries(
            &mut writer,
            session,
            sources.entries().for_own_player().to_vec(),
        );
    }
}

pub(crate) fn publish_changed_entries(
    players: Populated<(&Owner, EntrySources, Option<&Replicated>), EntrySourceChanged>,
    mut writer: MessageWriter<OutboundPlayerPacket>,
    mut events: Option<ResMut<TileEvents>>,
) {
    for (&Owner(session), sources, replicated) in players.iter() {
        if let (Some(events), Some(replicated)) = (events.as_deref_mut(), replicated) {
            events.push(
                replicated.tile,
                replicated.id,
                EntityEvent::Data(PlayerData::Entries(sources.entries()).into()),
            );
        }
        send_own_entries(&mut writer, session, sources.changed_entries());
    }
}

fn send_own_entries(
    writer: &mut MessageWriter<OutboundPlayerPacket>,
    session: PlayerSession,
    entries: Vec<MetadataEntry<'static>>,
) {
    if entries.is_empty() {
        return;
    }
    let packet = ClientboundSetEntityData {
        entity_id: VarInt(player_network_id(session)),
        metadata: Metadata(entries),
    };
    send_own_entity_state(writer, session, &packet, "player entries");
}
