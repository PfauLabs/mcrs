use bevy_ecs::change_detection::{DetectChanges, Ref};
use bevy_ecs::entity::{Entity, EntityHashSet};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::query::{Added, Changed, Or, QueryData, With};
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::system::{Local, Query, ResMut};
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_engine_damage::{Dying, Health};
use mcrs_minecraft_engine_entity_data::OnFire;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_environment_damage::Air;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEntityData;
use mcrs_minecraft_protocol_field::entity::{Metadata, MetadataEntry};
use mcrs_minecraft_protocol_field::entity_data_index::{
    SHARED_FLAG_ON_FIRE, SHARED_FLAG_SHIFT, SHARED_FLAG_SPRINT,
};
use mcrs_minecraft_replication::{
    PlayerData, PlayerEntries, air_entry, health_entry, main_arm_entry, shared_flags_entry,
    skin_parts_entry,
};

use crate::replicated::Replicated;
use crate::send_own_attributes::Reason;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, send_own_entity_state};
use mcrs_minecraft_engine_player_state::{
    ClientInfo, PlayerSprinting, ShiftKey, player_network_id,
};
use mcrs_minecraft_engine_shared::{PlayerEnteredWorld, TileEvents};

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PublishPlayerEntries;

#[derive(QueryData)]
pub(crate) struct EntrySources {
    pose: &'static Pose,
    on_fire: Option<Ref<'static, OnFire>>,
    shift: Ref<'static, ShiftKey>,
    sprinting: Ref<'static, PlayerSprinting>,
    health: Option<Ref<'static, Health>>,
    air: Option<Ref<'static, Air>>,
    pub(crate) dying: Option<&'static Dying>,
    info: Option<Ref<'static, ClientInfo>>,
}

pub(crate) type EntrySourceChanged = (
    With<Owner>,
    Or<(
        Changed<Pose>,
        Changed<OnFire>,
        Changed<ShiftKey>,
        Changed<PlayerSprinting>,
        Changed<Health>,
        Changed<Air>,
        Added<Dying>,
        Changed<ClientInfo>,
    )>,
);

impl EntrySourcesItem<'_, '_> {
    #[must_use]
    pub(crate) fn entries(&self) -> PlayerEntries {
        let mut entries = PlayerEntries {
            pose: self.shown_pose(),
            air: self.air.as_deref().copied(),
            health: self.health.as_deref().map(|health| health.state().health),
            main_arm: self.info.as_deref().map(|info| info.main_arm),
            skin_parts: self.info.as_deref().map(|info| info.displayed_skin_parts),
            ..PlayerEntries::default()
        };
        if self.on_fire.as_ref().is_some_and(|on_fire| on_fire.0) {
            entries.shared_flags |= SHARED_FLAG_ON_FIRE;
        }
        if self.shift.0 {
            entries.shared_flags |= SHARED_FLAG_SHIFT;
        }
        if self.sprinting.is_sprinting() {
            entries.shared_flags |= SHARED_FLAG_SPRINT;
        }
        entries
    }

    fn shown_pose(&self) -> Pose {
        let died = self.dying.is_some_and(Dying::died);
        if self.health.is_some() && died {
            Pose::Dying
        } else {
            *self.pose
        }
    }

    fn own_entries(&self, reason: Reason) -> Vec<MetadataEntry<'static>> {
        let PlayerEntries {
            shared_flags,
            air,
            pose: _,
            health,
            main_arm,
            skin_parts,
        } = self.entries();
        let owed = |changed: bool| changed || reason == Reason::Entered;
        let flags_changed = self.shift.is_changed()
            || self.sprinting.is_changed()
            || self.on_fire.as_ref().is_some_and(Ref::is_changed);
        let air_changed = self.air.as_ref().is_some_and(Ref::is_changed);
        let health_changed = self.health.as_ref().is_some_and(Ref::is_changed);
        let info_changed = self.info.as_ref().is_some_and(Ref::is_changed);
        [
            owed(flags_changed).then(|| shared_flags_entry(shared_flags)),
            owed(air_changed).then_some(air).flatten().map(air_entry),
            owed(health_changed)
                .then_some(health)
                .flatten()
                .map(health_entry),
            owed(info_changed)
                .then_some(main_arm)
                .flatten()
                .map(main_arm_entry),
            owed(info_changed)
                .then_some(skin_parts)
                .flatten()
                .map(skin_parts_entry),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

pub(crate) fn publish_player_entries(
    mut entries: MessageReader<PlayerEnteredWorld>,
    players: Query<(&Owner, EntrySources)>,
    changed: Query<(Entity, &Owner, EntrySources, Option<&Replicated>), EntrySourceChanged>,
    mut writer: MessageWriter<OutboundPlayerPacket>,
    mut events: Option<ResMut<TileEvents>>,
    mut entered: Local<EntityHashSet>,
) {
    entered.clear();
    entered.extend(entries.read().map(|entry| entry.player));
    for (&Owner(session), sources) in players.iter_many(&*entered).flatten() {
        send_own_entries(&mut writer, session, sources.own_entries(Reason::Entered));
    }
    for (player, &Owner(session), sources, replicated) in &changed {
        if let (Some(events), Some(replicated)) = (events.as_deref_mut(), replicated) {
            events.push(
                replicated.tile,
                replicated.id,
                EntityEvent::Data(PlayerData::Entries(sources.entries()).into()),
            );
        }
        if !entered.contains(&player) {
            send_own_entries(&mut writer, session, sources.own_entries(Reason::Changed));
        }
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
