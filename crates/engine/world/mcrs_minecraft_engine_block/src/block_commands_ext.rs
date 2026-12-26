use bevy_ecs::system::Commands;
use bevy_ecs::system::In;
use bevy_ecs::system::IntoSystem;
use bevy_ecs::world::World;

use crate::block_turn::BlockTurn;
use crate::block_turn::TurnError;
use crate::block_turn::TurnResult;
use crate::block_turn::run_turn;

pub trait BlockCommandsExt {
    fn apply_blocks(&mut self, turn: BlockTurn) -> &mut Self;

    fn apply_blocks_then<T, M, S>(&mut self, turn: BlockTurn, answer: S, value: T) -> &mut Self
    where
        T: Send + 'static,
        M: 'static,
        S: IntoSystem<In<(TurnResult, T)>, (), M> + Send + 'static;
}

impl BlockCommandsExt for Commands<'_, '_> {
    fn apply_blocks(&mut self, turn: BlockTurn) -> &mut Self {
        self.queue(move |world: &mut World| {
            if let Err(error) = run_turn(world, turn) {
                report_error(&error);
            }
        });
        self
    }

    fn apply_blocks_then<T, M, S>(&mut self, turn: BlockTurn, answer: S, value: T) -> &mut Self
    where
        T: Send + 'static,
        M: 'static,
        S: IntoSystem<In<(TurnResult, T)>, (), M> + Send + 'static,
    {
        self.queue(move |world: &mut World| {
            let result = run_turn(world, turn);
            if let Err(error) = &result {
                report_error(error);
            }
            if let Err(error) = world.run_system_cached_with(answer, (result, value)) {
                tracing::error!("the answer to a block turn did not run: {error}");
            }
        });
        self
    }
}

fn report_error(error: &TurnError) {
    match error {
        TurnError::NotRun { .. } => tracing::warn!("{error}"),
        TurnError::Refused(_) => tracing::debug!("{error}"),
    }
}
