use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::query::{Changed, Or};
use bevy_ecs::system::{Populated, ResMut};
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_damage::{AirSupply, Vitals};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEntityData;
use mcrs_minecraft_protocol_field::entity::Metadata;
use mcrs_minecraft_protocol_field::entity_data_index::{
    SHARED_FLAG_SHIFT, SHARED_FLAG_SPRINT, SHARED_FLAG_SWIM,
};
use mcrs_minecraft_replication::{PlayerData, PlayerEntries};

use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, send_own_entity_state};
use mcrs_minecraft_engine_player_state::{
    PlayerSprinting, PlayerSwimming, ShiftKey, player_network_id,
};
use mcrs_minecraft_engine_shared::{Replicated, TileEvents};

#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct OwnPoseEntries(PlayerEntries);

type PoseInputsChanged = Or<(
    Changed<Pose>,
    Changed<ShiftKey>,
    Changed<PlayerSprinting>,
    Changed<PlayerSwimming>,
    Changed<Vitals>,
    Changed<AirSupply>,
)>;

pub(crate) fn publish_pose(
    mut players: Populated<
        (
            &Owner,
            &Pose,
            &ShiftKey,
            &PlayerSprinting,
            Option<&PlayerSwimming>,
            Option<&Vitals>,
            Option<&AirSupply>,
            &mut OwnPoseEntries,
            Option<&Replicated>,
        ),
        PoseInputsChanged,
    >,
    mut writer: MessageWriter<OutboundPlayerPacket>,
    mut events: Option<ResMut<TileEvents>>,
) {
    for (
        &Owner(session),
        &pose,
        &shift,
        &sprinting,
        swimming,
        vitals,
        air_supply,
        mut own,
        replicated,
    ) in &mut players
    {
        let entries = pose_entries(
            pose,
            shift,
            sprinting,
            swimming.copied().unwrap_or_default(),
            vitals,
            air_supply,
        );
        let changed = entries.changed_from(&own.0);
        if changed.is_empty() {
            continue;
        }
        if let (Some(events), Some(replicated)) = (events.as_deref_mut(), replicated) {
            events.push(
                replicated.tile,
                replicated.id,
                EntityEvent::Data(PlayerData::Entries(entries).into()),
            );
        }
        own.set_if_neq(OwnPoseEntries(entries));
        let packet = ClientboundSetEntityData {
            entity_id: VarInt(player_network_id(session)),
            metadata: Metadata(changed),
        };
        send_own_entity_state(&mut writer, session, &packet, "pose entries");
    }
}

#[must_use]
pub(crate) fn pose_entries(
    pose: Pose,
    shift: ShiftKey,
    sprinting: PlayerSprinting,
    swimming: PlayerSwimming,
    vitals: Option<&Vitals>,
    air_supply: Option<&AirSupply>,
) -> PlayerEntries {
    let mut entries = PlayerEntries {
        pose,
        ..PlayerEntries::default()
    };
    if shift.0 {
        entries.shared_flags |= SHARED_FLAG_SHIFT;
    }
    if sprinting.0 {
        entries.shared_flags |= SHARED_FLAG_SPRINT;
    }
    if swimming.0 {
        entries.shared_flags |= SHARED_FLAG_SWIM;
    }
    if let Some(air) = air_supply {
        entries.air_supply = air.current;
    }
    if let Some(vitals) = vitals {
        entries.health = vitals.health;
        if !vitals.is_alive() {
            entries.pose = Pose::Dying;
        }
    }
    entries
}
