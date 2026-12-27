use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::lifecycle::{Add, Remove};
use bevy_ecs::observer::On;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::{Commands, Res, ResMut};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_shared::{HiddenEntity, Unlisted};

use mcrs_minecraft_lobby_scenario::ServerSetup;

use crate::queue::Queue;

const TICKS_PER_SECOND: f64 = 20.0;

#[derive(Clone, Copy, Debug, Default)]
struct OverSight;

#[derive(Clone, Copy, Debug, Default)]
struct OverList;

#[derive(Clone, Copy, Debug)]
pub(crate) struct CrowdSight {
    shown: Option<usize>,
    listed: Option<usize>,
    turn_ticks: Option<u64>,
}

#[derive(Resource, Default)]
struct Crowd {
    shown: Queue,
    waiting: Queue,
    shown_limit: usize,
    turn_ticks: u64,
    ticks: u64,
}

#[derive(Resource, PartialEq)]
struct ListedLeft(usize);

impl CrowdSight {
    pub(crate) fn new(setup: &ServerSetup) -> Self {
        Self {
            shown: setup.visible_players,
            listed: setup.listed_players,
            turn_ticks: setup
                .visible_turn_seconds
                .map(|seconds| ((seconds * TICKS_PER_SECOND) as u64).max(1)),
        }
    }
}

impl Plugin for CrowdSight {
    fn build(&self, app: &mut App) {
        if let Some(shown_limit) = self.shown {
            app.insert_resource(Crowd {
                shown_limit,
                turn_ticks: self.turn_ticks.unwrap_or(0),
                ..Crowd::default()
            });
            app.add_observer(show_or_hide).add_observer(forget);
            if self.turn_ticks.is_some() {
                app.add_systems(FixedUpdate, take_turns.run_if(someone_waits));
            }
        }
        if let Some(listed) = self.listed {
            app.insert_resource(ListedLeft(listed));
            app.add_observer(unlist_the_rest);
        }
    }
}

fn show_or_hide(add: On<Add<Player>>, mut crowd: ResMut<Crowd>, mut commands: Commands) {
    if crowd.shown.len() < crowd.shown_limit {
        crowd.shown.push_back(add.entity);
    } else {
        crowd.waiting.push_back(add.entity);
        commands
            .entity(add.entity)
            .try_insert(HiddenEntity(OverSight));
    }
}

fn forget(gone: On<Remove<Player>>, mut crowd: ResMut<Crowd>, mut commands: Commands) {
    crowd.waiting.remove(gone.entity);
    if crowd.shown.remove(gone.entity)
        && let Some(next) = crowd.waiting.pop_back()
    {
        crowd.shown.push_back(next);
        commands
            .entity(next)
            .try_remove::<HiddenEntity<OverSight>>();
    }
}

fn someone_waits(crowd: Res<Crowd>) -> bool {
    !crowd.waiting.is_empty() && !crowd.shown.is_empty()
}

fn take_turns(mut crowd: ResMut<Crowd>, mut commands: Commands) {
    crowd.ticks += 1;
    if !crowd.ticks.is_multiple_of(crowd.turn_ticks) {
        return;
    }
    let Crowd { shown, waiting, .. } = &mut *crowd;
    let count = shown.len().min(waiting.len());
    for _ in 0..count {
        if let Some(next) = waiting.pop_front() {
            commands
                .entity(next)
                .try_remove::<HiddenEntity<OverSight>>();
            shown.push_back(next);
        }
        if let Some(last) = shown.pop_front() {
            commands.entity(last).try_insert(HiddenEntity(OverSight));
            waiting.push_back(last);
        }
    }
}

fn unlist_the_rest(add: On<Add<Player>>, mut left: ResMut<ListedLeft>, mut commands: Commands) {
    match left.0.checked_sub(1) {
        Some(rest) => {
            left.set_if_neq(ListedLeft(rest));
        }
        None => {
            commands.entity(add.entity).try_insert(Unlisted(OverList));
        }
    }
}
