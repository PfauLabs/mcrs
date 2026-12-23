use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::ResMut;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_columns::{ColumnProduction, ColumnStoreLink};
use mcrs_minecraft_engine_section::ColumnPosComponent;
use mcrs_minecraft_engine_tick::{NO_TICK_TIMES, TickTimes};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_voxel::SectionPos;

#[derive(Resource, Default)]
pub struct DimensionStats {
    dimensions: BTreeMap<Entity, DimensionStat>,
    load_asked: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DimensionStat {
    pub ticks: TickTimes,
    pub load: Option<DimensionLoad>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DimensionLoad {
    pub minecraft_entities: BTreeMap<EntityType, usize>,
    pub ecs_entities: usize,
    pub columns: usize,
    pub sections: usize,
    pub store_columns: usize,
    pub wanted_columns: usize,
    pub failed_columns: usize,
}

impl DimensionStats {
    pub fn iter(&self) -> impl Iterator<Item = (Entity, &DimensionStat)> {
        self.dimensions.iter().map(|(&label, stat)| (label, stat))
    }

    pub fn ask_load(&mut self) {
        self.load_asked = true;
    }

    pub(crate) fn measure(&self) -> Measure {
        if self.load_asked {
            Measure::TickAndLoad
        } else {
            Measure::Tick
        }
    }

    pub(crate) fn record(&mut self, label: Entity, sample: DimensionSample) {
        let stat = self.dimensions.entry(label).or_insert(DimensionStat {
            ticks: NO_TICK_TIMES,
            load: None,
        });
        if let Some(tick) = sample.tick {
            stat.ticks.observe(tick.as_secs_f64());
        }
        if sample.load.is_some() {
            stat.load = sample.load;
            self.load_asked = false;
        }
    }

    pub(crate) fn forget(&mut self, label: Entity) {
        self.dimensions.remove(&label);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Measure {
    Nothing,
    Tick,
    TickAndLoad,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DimensionSample {
    tick: Option<Duration>,
    load: Option<DimensionLoad>,
}

#[derive(Resource)]
pub(crate) struct SampleStarted {
    at: Instant,
    runs: bool,
    load: bool,
}

pub(crate) fn mark_run(sample: ResMut<SampleStarted>) {
    sample
        .map_unchanged(|sample| &mut sample.runs)
        .set_if_neq(true);
}

pub(crate) fn start_sample(world: &mut World, at: Instant, measure: Measure) {
    world.insert_resource(SampleStarted {
        at,
        runs: false,
        load: measure == Measure::TickAndLoad,
    });
}

pub(crate) fn finish_sample(world: &mut World) -> Option<DimensionSample> {
    let started: SampleStarted = world.remove_resource()?;
    Some(DimensionSample {
        tick: started.runs.then(|| started.at.elapsed()),
        load: started.load.then(|| load(world)),
    })
}

fn load(world: &mut World) -> DimensionLoad {
    let mut minecraft_entities = BTreeMap::new();
    for &entity_type in world.query::<&EntityType>().iter(world) {
        let count: &mut usize = minecraft_entities.entry(entity_type).or_default();
        *count = count.saturating_add(1);
    }
    let store = world.get_resource::<ColumnStoreLink>();
    let production = world.get_resource::<ColumnProduction>();
    DimensionLoad {
        minecraft_entities,
        ecs_entities: world.entities().count_spawned() as usize,
        columns: holders::<ColumnPosComponent>(world),
        sections: holders::<SectionPos>(world),
        store_columns: store.map_or(0, ColumnStoreLink::pending_columns),
        wanted_columns: production.map_or(0, ColumnProduction::pending_columns),
        failed_columns: production.map_or(0, ColumnProduction::failed_columns),
    }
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
