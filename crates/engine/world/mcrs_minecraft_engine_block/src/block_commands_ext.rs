use bevy_ecs::system::Commands;
use bevy_ecs::system::In;
use bevy_ecs::system::IntoSystem;
use bevy_ecs::world::World;

use crate::block_turn::BlockTurn;
use crate::block_turn::TurnReport;
use crate::block_turn::run_turn;

pub trait BlockCommandsExt {
    fn apply_blocks(&mut self, turn: BlockTurn) -> &mut Self;

    fn apply_blocks_then<T, M, S>(&mut self, turn: BlockTurn, answer: S, value: T) -> &mut Self
    where
        T: Send + 'static,
        M: 'static,
        S: IntoSystem<In<(TurnReport, T)>, (), M> + Send + 'static;
}

impl BlockCommandsExt for Commands<'_, '_> {
    fn apply_blocks(&mut self, turn: BlockTurn) -> &mut Self {
        self.queue(move |world: &mut World| {
            run_turn(world, turn);
        });
        self
    }

    fn apply_blocks_then<T, M, S>(&mut self, turn: BlockTurn, answer: S, value: T) -> &mut Self
    where
        T: Send + 'static,
        M: 'static,
        S: IntoSystem<In<(TurnReport, T)>, (), M> + Send + 'static,
    {
        self.queue(move |world: &mut World| {
            let report = run_turn(world, turn);
            if let Err(error) = world.run_system_cached_with(answer, (report, value)) {
                tracing::error!("the answer to a block turn did not run: {error}");
            }
        });
        self
    }
}
