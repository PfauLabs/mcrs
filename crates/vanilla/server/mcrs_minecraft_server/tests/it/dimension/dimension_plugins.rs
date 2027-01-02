use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use mcrs_minecraft_dimension_job_fixtures::{DimensionJobs, JobPoint};
use mcrs_minecraft_dimension_key::dimension_keys::{OVERWORLD, THE_NETHER};
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, Dimension};

use crate::host_app;

#[derive(Resource, Default)]
struct Ticks<const ALL: bool>(u32);

#[derive(Message)]
struct Ticked;

#[derive(Clone)]
struct CountTicks<const ALL: bool>;

impl<const ALL: bool> Plugin for CountTicks<ALL> {
    fn name(&self) -> &str {
        if ALL {
            "count every tick"
        } else {
            "count overworld ticks"
        }
    }

    fn build(&self, app: &mut App) {
        app.init_resource::<Ticks<ALL>>().add_systems(
            FixedUpdate,
            |mut ticks: ResMut<Ticks<ALL>>, mut ticked: MessageWriter<Ticked>| {
                ticks.0 += 1;
                if ALL {
                    ticked.write(Ticked);
                }
            },
        );
        app.add_message::<Ticked>();
    }
}

#[derive(Resource)]
struct RateSet(u32);

#[derive(Clone)]
struct Rate(u32);

impl Plugin for Rate {
    fn build(&self, app: &mut App) {
        app.insert_resource(RateSet(self.0));
    }
}

#[derive(Resource, Default)]
struct DimensionsSeen(u32);

#[derive(Clone)]
struct SeesSpawn;

impl Plugin for SeesSpawn {
    fn build(&self, app: &mut App) {
        app.init_resource::<DimensionsSeen>().add_observer(
            |_: On<Add<Dimension>>, mut seen: ResMut<DimensionsSeen>| {
                seen.0 += 1;
            },
        );
    }
}

#[derive(Clone)]
struct AddsCountTicks;

impl Plugin for AddsCountTicks {
    fn build(&self, app: &mut App) {
        app.add_plugins(CountTicks::<false>);
    }
}

struct Held {
    every_tick: Option<u32>,
    overworld_ticks: Option<u32>,
    rate: u32,
    dimensions_seen: Option<u32>,
    messages: usize,
}

fn held(world: &mut World) -> Held {
    Held {
        every_tick: world.get_resource::<Ticks<true>>().map(|ticks| ticks.0),
        overworld_ticks: world.get_resource::<Ticks<false>>().map(|ticks| ticks.0),
        rate: world.resource::<RateSet>().0,
        dimensions_seen: world.get_resource::<DimensionsSeen>().map(|seen| seen.0),
        messages: world.resource::<Messages<Ticked>>().len(),
    }
}

#[test]
fn dimension_plugins_run_in_every_world_or_in_the_world_of_their_key() {
    let mut app = host_app::make_host_app();
    app.add_dimension_plugin(CountTicks::<true>)
        .add_dimension_plugin(Rate(1))
        .add_dimension_plugin_to(OVERWORLD, SeesSpawn)
        .add_dimension_plugin_to(OVERWORLD, AddsCountTicks)
        .add_dimension_plugin_to(OVERWORLD, CountTicks::<false>)
        .add_dimension_plugin_to(OVERWORLD, Rate(2));
    for dimension in [OVERWORLD, THE_NETHER] {
        DimensionJobs::add_to(&mut app, dimension.to_buf());
    }
    host_app::materialise_sub_apps(
        &mut app,
        &[
            ("minecraft:overworld", "minecraft:overworld"),
            ("minecraft:the_nether", "minecraft:the_nether"),
        ],
    );
    let mut last = [None, None];
    for _ in 0..5 {
        let jobs = app.world().resource::<DimensionJobs>();
        let asked = [OVERWORLD, THE_NETHER].map(|dimension| {
            jobs.send(&dimension.to_buf(), JobPoint::TickEnd, held)
                .expect("the dimension runs the jobs of the test")
        });
        app.update();
        for (last, answer) in last.iter_mut().zip(asked) {
            *last = answer.take().or(last.take());
        }
    }
    let [overworld, nether] = last.map(|held| held.expect("the dimension ran a tick"));

    assert!(overworld.every_tick.is_some_and(|n| n > 0));
    assert!(nether.every_tick.is_some_and(|n| n > 0));
    assert!(overworld.overworld_ticks.is_some_and(|n| n > 0));
    assert_eq!(nether.overworld_ticks, None);
    assert_eq!(overworld.rate, 2);
    assert_eq!(nether.rate, 1);
    assert_eq!(overworld.dimensions_seen, Some(1));
    for (dimension, held) in [("overworld", overworld), ("nether", nether)] {
        let held = held.messages;
        assert!(held <= 2, "{dimension} holds {held} messages of past ticks");
    }
}
