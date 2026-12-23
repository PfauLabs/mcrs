use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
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

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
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

pub(crate) fn take_sample(
    world: &mut World,
    ran_since: Option<Instant>,
) -> Option<DimensionSample> {
    let measure = *world.get_resource::<Measure>()?;
    (measure != Measure::Nothing).then(|| DimensionSample {
        tick: ran_since.map(|started| started.elapsed()),
        load: (measure == Measure::TickAndLoad).then(|| load(world)),
    })
}

fn load(world: &mut World) -> DimensionLoad {
    let mut minecraft_entities = BTreeMap::new();
    for &entity_type in world.query::<&EntityType>().iter(world) {
        let count: &mut usize = minecraft_entities.entry(entity_type).or_default();
        *count = count.saturating_add(1);
    }
    let columns = world.query::<&ColumnPosComponent>().iter(world).len();
    let sections = world.query::<&SectionPos>().iter(world).len();
    let store = world.get_resource::<ColumnStoreLink>();
    let production = world.get_resource::<ColumnProduction>();
    DimensionLoad {
        minecraft_entities,
        ecs_entities: world.entities().count_spawned() as usize,
        columns,
        sections,
        store_columns: store.map_or(0, ColumnStoreLink::pending_columns),
        wanted_columns: production.map_or(0, ColumnProduction::pending_columns),
        failed_columns: production.map_or(0, ColumnProduction::failed_columns),
    }
}
