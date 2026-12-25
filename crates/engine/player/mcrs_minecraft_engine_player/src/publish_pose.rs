use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::query::{Changed, Or, QueryData};
use bevy_ecs::system::{Populated, ResMut};
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_damage::Air;
use mcrs_minecraft_engine_damage::{Dying, Health};
use mcrs_minecraft_engine_item_use::ActiveUse;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEntityData;
use mcrs_minecraft_protocol_field::entity::Metadata;
use mcrs_minecraft_protocol_field::entity_data_index::{SHARED_FLAG_SHIFT, SHARED_FLAG_SPRINT};
use mcrs_minecraft_replication::{PlayerData, PlayerEntries};

use crate::replicated::Replicated;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, send_own_entity_state};
use mcrs_minecraft_engine_player_state::{PlayerSprinting, ShiftKey, player_network_id};
use mcrs_minecraft_engine_shared::TileEvents;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct OwnPoseEntries(Option<PlayerEntries>);

type PoseInputsChanged = Or<(
    Changed<Pose>,
    Changed<ShiftKey>,
    Changed<PlayerSprinting>,
    Changed<Health>,
    Changed<Air>,
    Changed<ActiveUse>,
)>;

#[derive(QueryData)]
pub(crate) struct PoseInputs {
    pose: &'static Pose,
    shift: &'static ShiftKey,
    sprinting: &'static PlayerSprinting,
    active_use: &'static ActiveUse,
    health: Option<&'static Health>,
    air: Option<&'static Air>,
    dying: Option<&'static Dying>,
}

impl PoseInputsItem<'_, '_> {
    #[must_use]
    pub(crate) fn corpse_removed(&self) -> bool {
        self.dying
            .is_some_and(|dying| dying.state().corpse_removed())
    }

    #[must_use]
    pub(crate) fn entries(&self) -> PlayerEntries {
        let mut entries = PlayerEntries {
            pose: *self.pose,
            air: self.air.copied().unwrap_or_default(),
            living_flags: self.active_use.living_flags(),
            ..PlayerEntries::default()
        };
        if self.shift.0 {
            entries.shared_flags |= SHARED_FLAG_SHIFT;
        }
        if self.sprinting.is_sprinting() {
            entries.shared_flags |= SHARED_FLAG_SPRINT;
        }
        if let Some(health) = self.health {
            entries.health = health.state().health;
            if self.dying.is_some_and(Dying::died) {
                entries.pose = Pose::Dying;
            }
        }
        entries
    }
}

pub(crate) fn publish_pose(
    mut players: Populated<
        (&Owner, PoseInputs, &mut OwnPoseEntries, Option<&Replicated>),
        PoseInputsChanged,
    >,
    mut writer: MessageWriter<OutboundPlayerPacket>,
    mut events: Option<ResMut<TileEvents>>,
) {
    for (&Owner(session), inputs, mut own, replicated) in &mut players {
        let entries = inputs.entries();
        let changed = entries.changed_from(own.0.as_ref());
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
        own.set_if_neq(OwnPoseEntries(Some(entries)));
        let packet = ClientboundSetEntityData {
            entity_id: VarInt(player_network_id(session)),
            metadata: Metadata(changed),
        };
        send_own_entity_state(&mut writer, session, &packet, "pose entries");
    }
}
