use bevy_app::SubApp;
use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_ecs::world::World;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_resource::ResourceKeyBuf;

use mcrs_minecraft_engine_dimension::DimensionTypeConfig;

use crate::dimension_seed::{DimensionSeed, NotInSeed};

pub struct DimensionBuild<'a> {
    pub dimension: &'a ResourceKeyBuf<Dimension>,
    pub type_config: DimensionTypeConfig,
    pub has_sky_light: bool,
    pub has_fast_lava: bool,
}

pub type DimensionBuilder =
    fn(&DimensionSeed, &DimensionBuild<'_>, &mut SubApp) -> Result<(), NotInSeed>;

pub type DimensionHostBuilder = fn(&mut World, Entity, &DimensionBuild<'_>, &World);

fn share_resource<R: Resource + Clone>(
    seed: &DimensionSeed,
    _: &DimensionBuild<'_>,
    sub_app: &mut SubApp,
) -> Result<(), NotInSeed> {
    if let Some(shared) = seed.get::<R>()? {
        sub_app.insert_resource(shared.clone());
    }
    Ok(())
}

#[derive(Resource, Clone, Default)]
pub struct DimensionBuilders {
    seeds: Vec<fn(&World, &mut DimensionSeed)>,
    cells: Vec<DimensionBuilder>,
    hosts: Vec<DimensionHostBuilder>,
}

impl DimensionBuilders {
    pub fn seed<R: Resource + Clone>(&mut self) {
        self.seeds.push(|host, seed| seed.take::<R>(host));
    }

    pub fn add(&mut self, builder: DimensionBuilder) {
        self.cells.push(builder);
    }

    pub fn share<R: Resource + Clone>(&mut self) {
        self.seed::<R>();
        self.add(share_resource::<R>);
    }

    pub fn add_host(&mut self, builder: DimensionHostBuilder) {
        self.hosts.push(builder);
    }

    #[must_use]
    pub fn collect(&self, host: &World) -> DimensionSeed {
        let mut seed = DimensionSeed::new(host);
        for take in &self.seeds {
            take(host, &mut seed);
        }
        seed
    }

    pub fn build(
        &self,
        seed: &DimensionSeed,
        dimension: &DimensionBuild<'_>,
        sub_app: &mut SubApp,
    ) -> Result<(), NotInSeed> {
        self.cells
            .iter()
            .try_for_each(|builder| builder(seed, dimension, sub_app))
    }

    #[must_use]
    pub fn hosts(&self) -> &[DimensionHostBuilder] {
        &self.hosts
    }
}
