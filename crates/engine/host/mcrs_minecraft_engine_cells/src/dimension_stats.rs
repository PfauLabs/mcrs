use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_columns::{ColumnProduction, ColumnStoreLink};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_section::ColumnPosComponent;
use mcrs_minecraft_engine_tick::{NO_TICK_TIMES, TickTimes};
use mcrs_voxel::SectionPos;

#[derive(Resource, Default)]
pub struct DimensionStats(BTreeMap<Entity, DimensionStat>);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DimensionStat {
    pub ticks: TickTimes,
    pub load: DimensionLoad,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DimensionLoad {
    pub entities: usize,
    pub players: usize,
    pub columns: usize,
    pub sections: usize,
    pub store_columns: usize,
    pub wanted_columns: usize,
    pub failed_columns: usize,
}

impl DimensionStats {
    pub fn iter(&self) -> impl Iterator<Item = (Entity, &DimensionStat)> {
        self.0.iter().map(|(&label, stat)| (label, stat))
    }

    pub(crate) fn record(&mut self, label: Entity, sample: DimensionSample) {
        let stat = self.0.entry(label).or_insert(DimensionStat {
            ticks: NO_TICK_TIMES,
            load: DimensionLoad::default(),
        });
        if let Some(tick) = sample.tick {
            stat.ticks.observe(tick.as_secs_f64());
        }
        stat.load = sample.load;
    }

    pub(crate) fn forget(&mut self, label: Entity) {
        self.0.remove(&label);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DimensionSample {
    tick: Option<Duration>,
    load: DimensionLoad,
}

#[derive(Resource)]
struct TickStarted(Option<Instant>);

pub(crate) fn start_sample(world: &mut World, started: Option<Instant>) {
    world.insert_resource(TickStarted(started));
}

pub(crate) fn finish_sample(world: &mut World) -> Option<DimensionSample> {
    let TickStarted(started) = world.remove_resource()?;
    let store = world.get_resource::<ColumnStoreLink>();
    let production = world.get_resource::<ColumnProduction>();
    Some(DimensionSample {
        tick: started.map(|started| started.elapsed()),
        load: DimensionLoad {
            entities: world.entities().count_spawned() as usize,
            players: holders::<Player>(world),
            columns: holders::<ColumnPosComponent>(world),
            sections: holders::<SectionPos>(world),
            store_columns: store.map_or(0, ColumnStoreLink::pending_columns),
            wanted_columns: production.map_or(0, ColumnProduction::pending_columns),
            failed_columns: production.map_or(0, ColumnProduction::failed_columns),
        },
    })
}

fn holders<C: Component>(world: &World) -> usize {
    let archetypes = world.archetypes();
    world
        .component_id::<C>()
        .and_then(|id| archetypes.component_index().get(&id))
        .into_iter()
        .flat_map(|holding| holding.keys())
        .filter_map(|&archetype| archetypes.get(archetype))
        .map(|archetype| archetype.len() as usize)
        .sum()
}
