use crate::dimension_targets::DimensionTargets;
use crate::player_targets::{PlayerEntry, PlayerTargets};
use bevy_ecs::resource::Resource;
use mcrs_minecraft_engine_channel::SourceState;
use mcrs_minecraft_text::{IntoText, Text};

pub const SERVER_NAME: &str = "Server";

#[derive(Resource, Debug, Default)]
pub struct CommandTargets {
    pub dimensions: DimensionTargets,
    pub players: PlayerTargets,
}

impl CommandTargets {
    #[must_use]
    pub fn source_name(&self, source: &SourceState) -> Option<Text> {
        match (source.player, source.mob) {
            (Some(session), _) => self.players.get(session).map(PlayerEntry::display_name),
            (None, Some(_)) => None,
            (None, None) => Some(SERVER_NAME.into_text()),
        }
    }
}
