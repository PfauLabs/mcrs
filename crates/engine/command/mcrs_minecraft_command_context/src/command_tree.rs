use crate::command_set::CommandSet;
use crate::handlers::HandlerKey;
use crate::registrar::{
    Builder, CommandRegistrar, Handler, Modifiers, Registration, RegistrationError,
};
use bevy_ecs::resource::Resource;
use bytes::Bytes;
use mcrs_command_graph::{BuildError, Graph, GraphBuilder, NodeId};
use mcrs_minecraft_command::{CommandLevel, NoLookup, PermissionCheck, Source};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_shared::PlayerOpLevel;
use mcrs_minecraft_protocol::{Packet, anyhow};
use mcrs_minecraft_protocol_game::clientbound::ClientboundCommands;

#[derive(Resource)]
pub struct CommandTree<S: CommandSet> {
    graph: SetGraph<S>,
}

pub type SetGraph<S> = Graph<<S as CommandSet>::Argument, PermissionCheck, Handler>;

impl<S: CommandSet> CommandTree<S> {
    pub fn new(graph: SetGraph<S>) -> Self {
        Self { graph }
    }

    pub fn graph(&self) -> &SetGraph<S> {
        &self.graph
    }
}

#[derive(Resource, Clone, Debug)]
pub struct CommandTreePackets {
    by_level: [Bytes; 5],
}

impl CommandTreePackets {
    pub fn to_player(
        &self,
        session: PlayerSession,
        op_level: PlayerOpLevel,
    ) -> Option<OutboundPlayerPacket> {
        let packet = self.by_level.get(usize::from(op_level.clamped()))?.clone();
        Some(mcrs_minecraft_engine_bus::to(
            session,
            PacketPayload::Commands(packet),
        ))
    }

    pub fn new<S: CommandSet>(graph: &SetGraph<S>) -> anyhow::Result<Self> {
        let mut by_level: [Bytes; 5] = Default::default();
        for (id, packet) in (0..).zip(&mut by_level) {
            let source = Source::new(CommandLevel::from(id), &NoLookup);
            let mut bytes = Vec::new();
            let tree = mcrs_minecraft_command::player_tree(graph, &source)?;
            ClientboundCommands {
                nodes: tree.nodes,
                root: tree.root,
            }
            .encode_with_id(&mut bytes)?;
            *packet = Bytes::from(bytes);
        }
        Ok(Self { by_level })
    }
}

#[derive(Resource)]
pub struct CommandTreeBuilder<S: CommandSet> {
    builder: Builder<S>,
    next: u16,
}

impl<S: CommandSet> Default for CommandTreeBuilder<S> {
    fn default() -> Self {
        Self {
            builder: GraphBuilder::new(),
            next: 0,
        }
    }
}

impl<S: CommandSet> CommandTreeBuilder<S> {
    pub fn freeze(mut self) -> Result<SetGraph<S>, BuildError> {
        self.builder.order_children(NodeId::ROOT, S::ROOT_ORDER)?;
        self.builder.freeze()
    }

    pub fn register<B: Copy + PartialEq, C>(
        &mut self,
        modifiers: Modifiers,
        build: impl FnOnce(&mut CommandRegistrar<'_, S, B>) -> Result<C, BuildError>,
    ) -> Result<Option<Registration<B, C>>, RegistrationError> {
        let key = HandlerKey(self.next);
        let next = self
            .next
            .checked_add(1)
            .ok_or(RegistrationError::TooManyCommands)?;
        let before = self.builder.clone();
        let mut registrar = CommandRegistrar::new(&mut self.builder, key);
        let built = build(&mut registrar);
        match registrar.finish(modifiers, built) {
            Ok(registration) => {
                self.next = next;
                Ok(registration)
            }
            Err(error) => {
                self.builder = before;
                Err(error)
            }
        }
    }
}
