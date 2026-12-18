use bevy::core_pipeline::core_3d::main_transparent_pass_3d;
use bevy::core_pipeline::schedule::Core3dSystems;
use bevy::ecs::schedule::{InternedSystemSet, ScheduleConfigs};
use bevy::prelude::*;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorldPass {
    Upload,
    Cull,
    Opaque,
    Occlusion,
    OpaqueSecond,
    Entities,
    Lighting,
    Overlay,
    Translucent,
    ForwardOverlay,
    ForwardParticles,
    ForwardWeather,
    ViewModel,
    Forward,
}

impl WorldPass {
    pub fn order() -> ScheduleConfigs<InternedSystemSet> {
        (
            Self::Upload,
            Self::Cull,
            Self::Opaque,
            Self::Occlusion,
            Self::OpaqueSecond,
            Self::Entities,
            Self::Lighting,
            Self::Overlay,
            Self::Translucent,
            Self::ForwardOverlay,
            Self::ForwardParticles,
            Self::ForwardWeather,
            Self::ViewModel,
            Self::Forward,
        )
            .chain()
            .in_set(Core3dSystems::MainPass)
            .before(main_transparent_pass_3d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::core_pipeline::schedule::Core3d;

    #[derive(Resource, Default)]
    struct Ran(Vec<u8>);

    fn record(step: u8) -> impl FnMut(ResMut<Ran>) {
        move |mut ran: ResMut<Ran>| ran.0.push(step)
    }

    #[test]
    fn a_system_in_a_world_pass_runs_in_its_stage() {
        let mut schedule = Core3d::base_schedule();
        schedule.configure_sets(WorldPass::order());
        schedule.add_systems(record(0).in_set(Core3dSystems::Prepass));
        schedule.add_systems((
            record(12)
                .after(WorldPass::Forward)
                .in_set(Core3dSystems::MainPass),
            record(11).in_set(WorldPass::Forward),
            record(10).in_set(WorldPass::ViewModel),
            record(9).in_set(WorldPass::ForwardWeather),
            record(8).in_set(WorldPass::ForwardParticles),
            record(7).in_set(WorldPass::ForwardOverlay),
            record(6).in_set(WorldPass::Translucent),
            record(5).in_set(WorldPass::Overlay),
            record(4).in_set(WorldPass::Lighting),
            record(3).in_set(WorldPass::OpaqueSecond),
            record(2).in_set(WorldPass::Opaque),
            record(1).in_set(WorldPass::Upload),
        ));
        schedule.add_systems(record(13).in_set(Core3dSystems::EarlyPostProcess));

        let mut world = World::new();
        world.init_resource::<Ran>();
        schedule.run(&mut world);

        assert_eq!(
            world.resource::<Ran>().0,
            [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13]
        );
    }
}
