use crate::command_messages::{CommandMessages, Feedback};
use bevy_ecs::world::World;
use mcrs_minecraft_command_context::{CommandFailure, CommandTargets, Invocation};
use mcrs_minecraft_damage::Hit;
use mcrs_minecraft_engine_bus::EditClock;
use mcrs_minecraft_engine_channel::DimMail;
use mcrs_minecraft_engine_player_flow::DimensionChangeError;
use mcrs_minecraft_engine_player_flow::{OrderedPlayer, PlayerOrder, TeleportOrder};
use mcrs_minecraft_engine_player_state::Arrival;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_shared::ServerEdit;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_text::Text;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PlayerChangeError {
    #[error("no online player has this session")]
    NotOnline,
    #[error("no dimension runs at this index")]
    NoDimension,
    #[error("the player did not change: {0}")]
    Change(DimensionChangeError),
    #[error("an observer cancelled the change")]
    Cancelled,
}

pub struct Worlds<'w> {
    world: &'w mut World,
    targets: &'w mut CommandTargets,
}

impl<'w> Worlds<'w> {
    pub fn new(world: &'w mut World, targets: &'w mut CommandTargets) -> Self {
        Self { world, targets }
    }

    pub fn targets(&self) -> &CommandTargets {
        self.targets
    }

    pub fn world_mut(&mut self) -> &mut World {
        self.world
    }

    pub fn success(&mut self, invocation: &Invocation, message: Text, feedback: Feedback) {
        if let Some(mut messages) = self.world.get_resource_mut::<CommandMessages>() {
            messages.success(self.targets, invocation, message, feedback);
        }
    }

    pub fn fail(&mut self, invocation: &Invocation, failure: CommandFailure) {
        if let Some(mut messages) = self.world.get_resource_mut::<CommandMessages>() {
            messages.fail(invocation, failure);
        }
    }

    pub fn teleport(
        &mut self,
        player: PlayerSession,
        destination: usize,
        arrival: Arrival,
    ) -> Result<TeleportOrder, PlayerChangeError> {
        let to = self
            .targets
            .dimensions
            .get(destination)
            .ok_or(PlayerChangeError::NoDimension)?
            .key
            .clone();
        let entry = self
            .targets
            .players
            .get_mut(player)
            .ok_or(PlayerChangeError::NotOnline)?;
        let order = TeleportOrder { to, arrival };
        let accepted = if let Some(entity) = entry.entity {
            mcrs_minecraft_engine_player_flow::teleport(self.world, entity, order).map_err(
                |error| match error {
                    DimensionChangeError::Cancelled => PlayerChangeError::Cancelled,
                    error => PlayerChangeError::Change(error),
                },
            )?
        } else {
            send(self.world, player, PlayerOrder::Teleport(order.clone()));
            order
        };
        entry.dimension = self
            .targets
            .dimensions
            .iter()
            .position(|dimension| dimension.key == accepted.to)
            .ok_or(PlayerChangeError::NoDimension)?;
        entry.transform = accepted.arrival.transform;
        Ok(accepted)
    }

    pub fn set_game_mode(
        &mut self,
        player: PlayerSession,
        mode: GameMode,
    ) -> Result<(), PlayerChangeError> {
        let entry = self
            .targets
            .players
            .get_mut(player)
            .ok_or(PlayerChangeError::NotOnline)?;
        entry.mode = mode;
        if let Some(entity) = entry.entity {
            mcrs_minecraft_engine_player_flow::set_game_mode(self.world, entity, mode)
                .map_err(PlayerChangeError::Change)
        } else {
            send(self.world, player, PlayerOrder::SetGameMode(mode));
            Ok(())
        }
    }

    pub fn hit_elsewhere(&mut self, player: PlayerSession, hit: Hit) {
        send(self.world, player, PlayerOrder::Hit(hit));
    }

    pub fn edit_clock(&mut self, edit: EditClock) {
        mcrs_minecraft_engine_channel::edit_clock(self.world, edit);
    }

    pub fn edit_server(&mut self, edit: ServerEdit) {
        mcrs_minecraft_engine_channel::edit_server(self.world, edit);
    }
}

fn send(world: &mut World, session: PlayerSession, order: PlayerOrder) {
    world
        .get_resource_or_init::<DimMail>()
        .order(OrderedPlayer { session, order });
}
