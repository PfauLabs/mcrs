use crate::answer_suggestion::{OpenRequest, reply_packet};
use crate::command_queue::QueuedLine;
use bevy_ecs::lifecycle::Remove;
use bevy_ecs::message::{MessageCursor, Messages};
use bevy_ecs::prelude::{Local, MessageWriter, On, Query, Res, ResMut};
use bevy_ecs::resource::Resource;
use bevy_ecs::world::{Mut, World};
use mcrs_command::{Chain, Resume};
use mcrs_minecraft_command::SuggestionReply;
use mcrs_minecraft_command_context::{CommandFailure, Handler, LoadWait};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, WallClock, system_message};
use mcrs_minecraft_engine_channel::{PlayerRun, SourceState};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_shared::InboundPlayerDespawn;
use mcrs_minecraft_protocol::VarInt;
use rustc_hash::FxHashSet;
use std::time::Duration;

pub(crate) const MAX_LATER_LINES: usize = 64;

#[derive(Resource, Default)]
pub(crate) struct Waiting {
    pub(crate) requests: Vec<OpenRequest>,
    pub(crate) lines: Vec<OpenLine>,
    pub(crate) later: Vec<QueuedLine>,
}

pub(crate) struct OpenLine {
    pub(crate) output: PlayerSession,
    pub(crate) player_run: Option<PlayerRun>,
    pub(crate) later_lines: LaterLines,
    pub(crate) number: u64,
    pub(crate) line: String,
    pub(crate) origin: SourceState,
    pub(crate) chain: Chain<Handler>,
    pub(crate) stages: Vec<WaitingStage>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LaterLines {
    Wait,
    Run,
}

pub(crate) struct WaitingStage {
    pub(crate) wait: LoadWait,
    pub(crate) start: Resume<SourceState>,
}

impl OpenLine {
    fn holds(&self, player: PlayerSession) -> bool {
        self.later_lines == LaterLines::Wait && self.output == player
    }
}

impl Waiting {
    pub(crate) fn is_empty(&self) -> bool {
        self.requests.is_empty() && self.lines.is_empty()
    }

    pub(crate) fn holds(&self, player: PlayerSession) -> bool {
        self.lines.iter().any(|open| open.holds(player))
    }

    pub(crate) fn later_lines_of(&self, player: PlayerSession) -> usize {
        let of_player = |later: &&QueuedLine| later.player == player;
        self.later.iter().filter(of_player).count()
    }

    fn can_continue(&self, world: &mut World, now: Duration) -> bool {
        let stages = self.lines.iter().flat_map(|open| &open.stages);
        let requested = self.requests.iter().flat_map(OpenRequest::waits);
        self.requests.iter().any(|open| open.is_late(now))
            || stages
                .map(|stage| stage.wait)
                .chain(requested)
                .any(|wait| wait.is_over(world))
    }
}

pub(crate) fn real_time(world: &World) -> Duration {
    let clock = world.get_resource::<WallClock>();
    Duration::from_millis(clock.map_or(0, |clock| clock.unix_millis))
}

pub(crate) fn can_continue(world: &mut World) -> bool {
    let now = real_time(world);
    world
        .try_resource_scope(|world, waiting: Mut<Waiting>| waiting.can_continue(world, now))
        .unwrap_or(false)
}

pub(crate) fn failure_packet(player: PlayerSession) -> Option<OutboundPlayerPacket> {
    system_message(player, &CommandFailure::failed().text())
}

#[derive(Default)]
pub(crate) struct Leavers {
    read: MessageCursor<InboundPlayerDespawn>,
    sessions: FxHashSet<PlayerSession>,
}

impl Leavers {
    fn holds(&mut self, messages: &Messages<InboundPlayerDespawn>, player: PlayerSession) -> bool {
        if self.read.len(messages) > 0 {
            self.sessions.clear();
            let mut retained = messages.get_cursor();
            self.sessions
                .extend(retained.read(messages).map(|leaving| leaving.session));
            self.read = messages.get_cursor_current();
        }
        self.sessions.contains(&player)
    }
}

pub(crate) fn end_waits_of_player(
    event: On<Remove<Player>>,
    players: Query<&Owner>,
    leaving: Option<Res<Messages<InboundPlayerDespawn>>>,
    mut waiting: ResMut<Waiting>,
    mut leavers: Local<Leavers>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
) {
    let Ok(&Owner(player)) = players.get(event.entity) else {
        return;
    };
    let held = waiting.lines.len() + waiting.later.len();
    waiting.lines.retain(|open| !open.holds(player));
    waiting.later.retain(|later| later.player != player);
    let failed = held - waiting.lines.len() - waiting.later.len();
    let asked = waiting.requests.iter().any(|open| open.player == player);
    if failed == 0 && !asked {
        return;
    }
    let is_leaving = leaving.is_some_and(|leaving| leavers.holds(&leaving, player));
    let requests = waiting
        .requests
        .extract_if(.., |open| open.player == player);
    let replies = requests.map(|open| {
        let nothing = SuggestionReply {
            start: VarInt(0),
            length: VarInt(0),
            entries: Vec::new(),
        };
        reply_packet(player, open.id, nothing)
    });
    let failures = std::iter::repeat_with(|| failure_packet(player)).take(failed);
    for packet in replies.chain(failures.flatten()) {
        if !is_leaving {
            packets.write(packet);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command_queue::LinePacket;
    use bevy_ecs::entity::Entity;
    use bevy_ecs::message::MessageRegistry;

    fn join(world: &mut World, session: u64) -> Entity {
        world.spawn((Player, Owner(PlayerSession(session)))).id()
    }

    fn queue_line(world: &mut World, session: u64) {
        world.resource_mut::<Waiting>().later.push(QueuedLine {
            player: PlayerSession(session),
            line: "help".to_owned(),
            packet: LinePacket::Command,
        });
    }

    fn announce_leave(world: &mut World, session: u64) {
        world.write_message(InboundPlayerDespawn {
            session: PlayerSession(session),
        });
    }

    fn sent(world: &mut World) -> String {
        let packets: Vec<OutboundPlayerPacket> = world
            .resource_mut::<Messages<OutboundPlayerPacket>>()
            .drain()
            .collect();
        format!("{packets:?}")
    }

    fn failures(sessions: &[u64]) -> String {
        let packets: Vec<OutboundPlayerPacket> = sessions
            .iter()
            .filter_map(|&session| failure_packet(PlayerSession(session)))
            .collect();
        format!("{packets:?}")
    }

    #[test]
    fn a_mass_leave_with_joins_answers_only_the_players_that_stay_connected() {
        let mut world = World::new();
        world.init_resource::<Waiting>();
        MessageRegistry::register_message::<InboundPlayerDespawn>(&mut world);
        MessageRegistry::register_message::<OutboundPlayerPacket>(&mut world);
        world.add_observer(end_waits_of_player);
        let moved = join(&mut world, 1);
        let left = join(&mut world, 2);
        let idle = join(&mut world, 3);
        let moved_too = join(&mut world, 4);
        for session in [1, 2, 4, 1] {
            queue_line(&mut world, session);
        }
        announce_leave(&mut world, 2);
        announce_leave(&mut world, 3);

        world.despawn(moved);
        world.despawn(left);
        let joined = join(&mut world, 5);
        queue_line(&mut world, 5);
        world.despawn(idle);
        world.despawn(moved_too);

        assert_eq!(sent(&mut world), failures(&[1, 1, 4]));

        announce_leave(&mut world, 5);
        world.despawn(joined);

        assert_eq!(sent(&mut world), failures(&[]));
        assert!(world.resource::<Waiting>().later.is_empty());
    }
}
