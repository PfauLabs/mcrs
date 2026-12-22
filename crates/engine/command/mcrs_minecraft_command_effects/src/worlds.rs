use bevy_ecs::world::World;
use mcrs_minecraft_command_context::CommandTargets;
use mcrs_minecraft_damage::Hit;
use mcrs_minecraft_engine_bus::EditClock;
use mcrs_minecraft_engine_channel::DimMail;
use mcrs_minecraft_engine_damage::{CommandHits, HitTarget};
use mcrs_minecraft_engine_player_flow::DimensionChangeError;
use mcrs_minecraft_engine_player_flow::{OrderedPlayer, PlayerOrder, TeleportOrder};
use mcrs_minecraft_engine_player_state::Arrival;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_shared::ServerEdit;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_game_mode::GameMode;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PlayerChangeError {
    #[error("no online player has this session")]
    NotOnline,
    #[error("no dimension runs at this index")]
    NoDimension,
    #[error("the player did not change: {0}")]
    Change(DimensionChangeError),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HitVictim {
    Player(PlayerSession),
    Body(HitTarget),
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

    pub fn teleport(
        &mut self,
        player: PlayerSession,
        destination: usize,
        arrival: Arrival,
    ) -> Result<(), PlayerChangeError> {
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
        let transform = arrival.transform;
        let order = TeleportOrder { to, arrival };
        if let Some(entity) = entry.entity {
            mcrs_minecraft_engine_player_flow::teleport(self.world, entity, order)
                .map_err(PlayerChangeError::Change)?;
        } else {
            send(self.world, player, PlayerOrder::Teleport(order));
        }
        entry.dimension = destination;
        entry.transform = transform;
        Ok(())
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

    pub fn hit(&mut self, victim: HitVictim, hit: Hit) -> Result<(), PlayerChangeError> {
        let target = match victim {
            HitVictim::Body(target) => target,
            HitVictim::Player(player) => {
                let entry = self
                    .targets
                    .players
                    .get(player)
                    .ok_or(PlayerChangeError::NotOnline)?;
                let Some(entity) = entry.entity else {
                    send(self.world, player, PlayerOrder::Hit(hit));
                    return Ok(());
                };
                HitTarget {
                    entity,
                    key: EntityUuid(entry.uuid),
                    position: entry.transform.translation,
                }
            }
        };
        self.world
            .get_resource_mut::<CommandHits>()
            .ok_or(PlayerChangeError::Change(DimensionChangeError::NoHitQueue))?
            .push(target, hit);
        Ok(())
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
