use bevy_app::App;
use bevy_ecs::component::Component;
use bevy_ecs::observer::On;
use bevy_ecs::query::Has;
use bevy_ecs::system::{Query, Res, ResMut};
use glam::DVec3;
use mcrs_minecraft_core::Look;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_player_state::UnloadedClient;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_move_predict::ClientTick;
use mcrs_minecraft_move_report::Move;
use mcrs_minecraft_protocol_field::player::PlayerAction;
use mcrs_minecraft_protocol_serverbound::MoveFlags;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    PlayerCommandAction, ServerboundAcceptTeleportation, ServerboundClientTickEnd,
    ServerboundMovePlayerPos, ServerboundMovePlayerPosRot, ServerboundMovePlayerRot,
    ServerboundMovePlayerStatusOnly, ServerboundPlayerAbilities, ServerboundPlayerAction,
    ServerboundPlayerCommand, ServerboundPlayerInput, ServerboundUseItem, ServerboundUseItemOn,
};

use crate::recent_blocks::RecentBlocks;

const MOST_REPORTS: usize = 64;

#[derive(Clone, Debug, Default)]
pub(crate) struct ReportedTick {
    pub(crate) client: ClientTick,
    pub(crate) starts_glide: bool,
    pub(crate) is_unloaded: bool,
}

#[derive(Clone, Debug)]
pub(crate) enum Report {
    Tick(ReportedTick),
    Accept { id: i32, position: DVec3 },
}

#[derive(Component, Debug, Default)]
pub(crate) struct MoveInbox {
    open: ReportedTick,
    pub(crate) reports: Vec<Report>,
    pub(crate) lost_reports: bool,
    pub(crate) flying: Option<bool>,
}

impl MoveInbox {
    fn push(&mut self, report: Report) {
        if self.reports.len() >= MOST_REPORTS {
            self.reports.clear();
            self.lost_reports = true;
        }
        self.reports.push(report);
    }

    fn end_tick(&mut self, is_unloaded: bool) {
        self.open.is_unloaded = is_unloaded;
        let ended = self.open.clone();
        self.open.starts_glide = false;
        self.open.client.sprint = None;
        self.open.client.flight = None;
        self.open.client.item_use = None;
        self.open.client.reported.position = None;
        self.push(Report::Tick(ended));
    }

    fn face(&mut self, look: Look) {
        self.open.client.input.rotation = OrientationState::facing(look.yaw, look.pitch);
    }

    fn report_move(&mut self, position: Option<DVec3>, look: Option<Look>, flags: MoveFlags) {
        if let Some(look) = look {
            self.face(look);
        }
        self.open.client.reported = Move {
            position: position.or(self.open.client.reported.position),
            on_ground: flags.on_ground(),
            horizontal_collision: flags.horizontal_collision(),
        };
    }
}

pub(crate) fn add_packet_observers(app: &mut App) {
    app.add_observer(note_move_pos)
        .add_observer(note_move_pos_rot)
        .add_observer(note_move_rot)
        .add_observer(note_move_status)
        .add_observer(note_input)
        .add_observer(note_command)
        .add_observer(note_flight)
        .add_observer(note_use_item)
        .add_observer(note_use_item_on)
        .add_observer(note_action)
        .add_observer(note_accept)
        .add_observer(note_tick_end);
}

fn note_move_pos(
    event: On<Received<ServerboundMovePlayerPos>>,
    mut inboxes: Query<&mut MoveInbox>,
) {
    if let Some(packet) = event.packet()
        && let Ok(mut inbox) = inboxes.get_mut(event.entity)
    {
        inbox.report_move(Some(packet.position.into()), None, packet.flags);
    }
}

fn note_move_pos_rot(
    event: On<Received<ServerboundMovePlayerPosRot>>,
    mut inboxes: Query<&mut MoveInbox>,
) {
    if let Some(packet) = event.packet()
        && let Ok(mut inbox) = inboxes.get_mut(event.entity)
    {
        inbox.report_move(
            Some(packet.position.into()),
            Some(packet.look),
            packet.flags,
        );
    }
}

fn note_move_rot(
    event: On<Received<ServerboundMovePlayerRot>>,
    mut inboxes: Query<&mut MoveInbox>,
) {
    if let Some(packet) = event.packet()
        && let Ok(mut inbox) = inboxes.get_mut(event.entity)
    {
        inbox.report_move(None, Some(packet.look), packet.flags);
    }
}

fn note_move_status(
    event: On<Received<ServerboundMovePlayerStatusOnly>>,
    mut inboxes: Query<&mut MoveInbox>,
) {
    if let Some(packet) = event.packet()
        && let Ok(mut inbox) = inboxes.get_mut(event.entity)
    {
        inbox.report_move(None, None, packet.flags);
    }
}

fn note_input(event: On<Received<ServerboundPlayerInput>>, mut inboxes: Query<&mut MoveInbox>) {
    if let Some(packet) = event.packet()
        && let Ok(mut inbox) = inboxes.get_mut(event.entity)
    {
        let held = &mut inbox.open.client.input.keys;
        held.forward = packet.input.forward();
        held.back = packet.input.backward();
        held.left = packet.input.left();
        held.right = packet.input.right();
        held.jump = packet.input.jump();
        held.shift = packet.input.shift();
        held.sprint = packet.input.sprint();
    }
}

fn note_command(event: On<Received<ServerboundPlayerCommand>>, mut inboxes: Query<&mut MoveInbox>) {
    if let Some(packet) = event.packet()
        && let Ok(mut inbox) = inboxes.get_mut(event.entity)
    {
        match packet.action {
            PlayerCommandAction::StartSprinting => inbox.open.client.sprint = Some(true),
            PlayerCommandAction::StopSprinting => inbox.open.client.sprint = Some(false),
            PlayerCommandAction::StartFallFlying => inbox.open.starts_glide = true,
            _ => {}
        }
    }
}

fn note_flight(
    event: On<Received<ServerboundPlayerAbilities>>,
    mut inboxes: Query<&mut MoveInbox>,
) {
    if let Some(packet) = event.packet()
        && let Ok(mut inbox) = inboxes.get_mut(event.entity)
    {
        inbox.open.client.flight = Some(packet.flying);
        inbox.flying = Some(packet.flying);
    }
}

fn note_use_item(event: On<Received<ServerboundUseItem>>, mut inboxes: Query<&mut MoveInbox>) {
    if event.packet().is_some()
        && let Ok(mut inbox) = inboxes.get_mut(event.entity)
    {
        inbox.open.client.item_use = Some(true);
    }
}

fn note_use_item_on(
    event: On<Received<ServerboundUseItemOn>>,
    mut recent: ResMut<RecentBlocks>,
    now: Res<GameTime>,
) {
    if let Some(packet) = event.packet() {
        recent.note(packet.block_pos, *now);
        recent.note(packet.block_pos + packet.face.normal(), *now);
    }
}

fn note_action(
    event: On<Received<ServerboundPlayerAction>>,
    mut inboxes: Query<&mut MoveInbox>,
    mut recent: ResMut<RecentBlocks>,
    now: Res<GameTime>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    match packet.action {
        PlayerAction::StartDestroyBlock | PlayerAction::StopDestroyBlock => {
            recent.note(packet.pos, *now);
        }
        PlayerAction::ReleaseUseItem | PlayerAction::CancelUseItem => {
            if let Ok(mut inbox) = inboxes.get_mut(event.entity) {
                inbox.open.client.item_use = Some(false);
            }
        }
        _ => {}
    }
}

fn note_accept(
    event: On<Received<ServerboundAcceptTeleportation>>,
    mut inboxes: Query<&mut MoveInbox>,
) {
    if let Some(packet) = event.packet()
        && let Ok(mut inbox) = inboxes.get_mut(event.entity)
    {
        inbox.face(packet.look);
        inbox.push(Report::Accept {
            id: packet.teleport_id.0,
            position: packet.position.into(),
        });
    }
}

fn note_tick_end(
    event: On<Received<ServerboundClientTickEnd>>,
    mut inboxes: Query<(&mut MoveInbox, Has<UnloadedClient>)>,
) {
    if event.packet().is_some()
        && let Ok((mut inbox, is_unloaded)) = inboxes.get_mut(event.entity)
    {
        inbox.end_tick(is_unloaded);
    }
}
