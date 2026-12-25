use std::collections::VecDeque;
use std::num::NonZeroU32;

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::query::Added;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::{Populated, Query, Res, ResMut};
use mcrs_minecraft_engine_columns::ColumnStreamSet;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_player_state::ClientInfo;
use mcrs_minecraft_engine_session::PlayerViewDistance;

const START_DISTANCE: u8 = 2;
const TICKS_PER_SECOND: u32 = 20;

#[derive(Clone, Copy, Debug)]
pub(crate) struct ViewQueue {
    pub(crate) per_second: NonZeroU32,
}

struct Turns<T> {
    waiting: VecDeque<T>,
    per_second: NonZeroU32,
    credit: u32,
}

impl<T> Turns<T> {
    fn new(per_second: NonZeroU32) -> Self {
        Self {
            waiting: VecDeque::new(),
            per_second,
            credit: 0,
        }
    }

    fn push(&mut self, item: T) {
        self.waiting.push_back(item);
    }

    fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    fn tick(&mut self, mut serve: impl FnMut(T) -> bool) {
        self.credit = self.credit.saturating_add(self.per_second.get());
        while self.credit >= TICKS_PER_SECOND {
            let Some(next) = self.waiting.pop_front() else {
                break;
            };
            if serve(next) {
                self.credit -= TICKS_PER_SECOND;
            }
        }
        if self.waiting.is_empty() {
            self.credit = 0;
        }
    }
}

#[derive(Clone, Copy)]
struct Held {
    player: Entity,
    full: u8,
}

#[derive(Resource)]
struct Waiting(Turns<Held>);

impl Plugin for ViewQueue {
    fn build(&self, app: &mut App) {
        app.insert_resource(Waiting(Turns::new(self.per_second)));
        app.add_systems(
            FixedUpdate,
            (hold_back, raise_in_turn.run_if(someone_waits))
                .chain()
                .before(ColumnStreamSet),
        );
    }
}

fn hold_back(
    mut joined: Populated<(Entity, &mut PlayerViewDistance, Option<&ClientInfo>), Added<Player>>,
    mut queue: ResMut<Waiting>,
) {
    for (player, mut view, client) in &mut joined {
        let full = client.map_or(view.distance, |client| client.view_distance);
        if full <= START_DISTANCE {
            continue;
        }
        view.distance = START_DISTANCE;
        queue.0.push(Held { player, full });
    }
}

fn someone_waits(queue: Res<Waiting>) -> bool {
    !queue.0.is_empty()
}

fn raise_in_turn(mut queue: ResMut<Waiting>, mut views: Query<&mut PlayerViewDistance>) {
    queue.0.tick(|held| {
        let Ok(view) = views.get_mut(held.player) else {
            return false;
        };
        view.map_unchanged(|view| &mut view.distance)
            .set_if_neq(held.full);
        true
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_queue_serves_in_the_order_of_arrival_at_its_rate() {
        let cases: [(u32, &[&[u8]]); 3] = [
            (100, &[&[0, 1, 2, 3, 4], &[5, 6]]),
            (30, &[&[0], &[1, 2], &[3], &[4, 5], &[6]]),
            (10, &[&[], &[0], &[], &[1]]),
        ];
        for (per_second, expected) in cases {
            let mut turns = Turns::new(NonZeroU32::new(per_second).unwrap());
            (0..7).for_each(|item| turns.push(item));
            let served: Vec<Vec<u8>> = expected
                .iter()
                .map(|_| {
                    let mut served = Vec::new();
                    turns.tick(|item| {
                        served.push(item);
                        true
                    });
                    served
                })
                .collect();
            assert_eq!(served, expected, "{per_second} per second");
        }
    }
}
