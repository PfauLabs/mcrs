use crate::command_failure::CommandFailure;
use crate::command_set::{CommandSet, SetLookup};
use crate::command_targets::CommandTargets;
use bevy_ecs::prelude::Res;
use bevy_ecs::system::{StaticSystemParam, SystemParam};
use mcrs_minecraft_command::Source;
use mcrs_minecraft_engine_channel::SourceState;
use mcrs_minecraft_pose::Pose;

#[derive(SystemParam)]
pub struct CommandContext<'w, 's, S: CommandSet> {
    targets: Res<'w, CommandTargets>,
    lookup: StaticSystemParam<'w, 's, <S as CommandSet>::Lookup>,
}

impl<'w, 's, S: CommandSet> CommandContext<'w, 's, S> {
    pub fn source(
        &self,
        state: &SourceState,
    ) -> Result<Source<'_, SetLookup<'w, 's, S>>, CommandFailure> {
        let Some(dimension) = self.targets.dimensions.index_of(state.dimension) else {
            tracing::error!(dimension = ?state.dimension, "a command source names no running dimension");
            return Err(CommandFailure::failed());
        };
        let eye_height = state
            .player
            .and_then(|player| self.targets.players.get(player))
            .map_or(Pose::Standing.player_dimensions().eye_height, |entry| {
                entry.dimensions.eye_height
            });
        Ok(Source {
            position: state.position,
            yaw: state.yaw,
            pitch: state.pitch,
            anchor: state.anchor,
            eye_height: Some(f64::from(eye_height)),
            dimension,
            ..Source::new(state.level, &*self.lookup)
        })
    }

    pub fn lookup(&self) -> &SetLookup<'w, 's, S> {
        &self.lookup
    }

    pub fn targets(&self) -> &CommandTargets {
        &self.targets
    }
}
