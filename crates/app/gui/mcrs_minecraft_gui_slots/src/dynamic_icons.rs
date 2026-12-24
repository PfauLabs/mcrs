use bevy::app::{App, Update};
use bevy::ecs::system::SystemParam;
use bevy::log::warn;
use bevy::prelude::{
    Added, Changed, Commands, IntoScheduleConfigs, Local, Or, Query, Res, ResMut, Resource,
    SystemCondition, SystemSet, With, any_component_removed, any_match_filter,
    resource_changed_or_removed, resource_exists_and_changed, resource_removed,
};
use mcrs_minecraft_client_connection::ClientNetworkSystems;
use mcrs_minecraft_client_session::{
    CurrentDimension, JoinSettings, LocalPlayer, SessionSet, WorldSpawn,
};
use mcrs_minecraft_client_world_time::{LocalWorldPause, world_ticks_run};
use mcrs_minecraft_dimension_environment::environment::{DimensionAttributes, EnvironmentContext};
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_entity::Transform as PhysicsTransform;
use mcrs_minecraft_environment::WorldClocks;
use mcrs_minecraft_environment_attribute::{PlainAttribute, PlainValue};
use mcrs_minecraft_gui_item_icon::{DynamicIconContext, DynamicTickInput};
use mcrs_minecraft_item_model::item_model_context::{CompassTargetPos, TickingState};
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_server_ticking::ServerTicking;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DynamicIconSystems;

#[derive(Resource)]
struct DynamicIconEnvironment(DimensionAttributes);

type DynamicSessionChanged = Or<(
    Changed<CurrentDimension>,
    Changed<WorldSpawn>,
    Changed<JoinSettings>,
)>;

pub(crate) fn add_systems(app: &mut App) {
    app.init_resource::<DynamicIconContext>().add_systems(
        Update,
        (
            update_dynamic_icon_environment.run_if(
                any_match_filter::<Changed<CurrentDimension>>
                    .or_else(any_component_removed::<CurrentDimension>)
                    .or_else(resource_exists_and_changed::<CurrentRegistries>)
                    .or_else(resource_removed::<CurrentRegistries>),
            ),
            sync_dynamic_icons.run_if(
                resource_exists_and_changed::<GameTime>
                    .or_else(resource_removed::<GameTime>)
                    .or_else(resource_exists_and_changed::<WorldClocks>)
                    .or_else(resource_exists_and_changed::<ServerTicking>)
                    .or_else(resource_exists_and_changed::<LocalWorldPause>)
                    .or_else(resource_changed_or_removed::<DynamicIconEnvironment>)
                    .or_else(any_match_filter::<DynamicSessionChanged>)
                    .or_else(any_match_filter::<Added<LocalPlayer>>)
                    .or_else(any_match_filter::<(With<LocalPlayer>, Changed<PhysicsTransform>)>)
                    .or_else(any_component_removed::<CurrentDimension>)
                    .or_else(any_component_removed::<WorldSpawn>)
                    .or_else(any_component_removed::<JoinSettings>)
                    .or_else(any_component_removed::<LocalPlayer>),
            ),
        )
            .chain()
            .in_set(DynamicIconSystems)
            .after(ClientNetworkSystems::Receive)
            .after(SessionSet::Derive),
    );
}

fn update_dynamic_icon_environment(
    current: Query<&CurrentDimension>,
    registries: Option<Res<CurrentRegistries>>,
    environment: Option<Res<DynamicIconEnvironment>>,
    mut commands: Commands,
) {
    let (Ok(current), Some(registries)) = (current.single(), registries.as_deref()) else {
        if environment.is_some() {
            commands.remove_resource::<DynamicIconEnvironment>();
        }
        return;
    };
    match DimensionAttributes::of_dimension(registries, &current.key, current.dimension_type) {
        Ok(attributes) => commands.insert_resource(DynamicIconEnvironment(attributes)),
        Err(error) => {
            warn!(dimension = %current.key, %error, "no environment attributes for dynamic icons");
            if environment.is_some() {
                commands.remove_resource::<DynamicIconEnvironment>();
            }
        }
    }
}

#[derive(SystemParam)]
struct DynamicWorldTime<'w> {
    game_time: Option<Res<'w, GameTime>>,
    clocks: Option<Res<'w, WorldClocks>>,
    server_ticking: Option<Res<'w, ServerTicking>>,
    pause: Option<Res<'w, LocalWorldPause>>,
    environment: Option<Res<'w, DynamicIconEnvironment>>,
}

fn sync_dynamic_icons(
    player: Query<&PhysicsTransform, With<LocalPlayer>>,
    session: Query<(
        &CurrentDimension,
        Option<&WorldSpawn>,
        Option<&JoinSettings>,
    )>,
    world_time: DynamicWorldTime,
    mut clock_ticks: Local<Vec<i64>>,
    mut dynamic: ResMut<DynamicIconContext>,
) {
    let (Ok(transform), Ok((current, world_spawn, join_settings))) =
        (player.single(), session.single())
    else {
        if dynamic.is_active() {
            dynamic.reset();
        }
        return;
    };
    let dimension = current.key.location().as_location();
    let spawn = world_spawn.map(|spawn| CompassTargetPos {
        dimension: spawn.0.dimension.location().as_location(),
        pos: [spawn.0.pos.x, spawn.0.pos.y, spawn.0.pos.z],
    });
    let recovery = join_settings
        .and_then(|settings| settings.spawn.last_depth_location.as_ref())
        .map(|pos| CompassTargetPos {
            dimension: pos.dimension.location().as_location(),
            pos: [pos.pos.x, pos.pos.y, pos.pos.z],
        });
    let (sun_angle_turns, moon_phase_turns) = match world_time.environment.as_deref() {
        Some(environment) => {
            match world_time.clocks.as_deref() {
                Some(clocks) => environment.0.clock_ticks(clocks, &mut clock_ticks),
                None => clock_ticks.clear(),
            }
            let ctx = EnvironmentContext {
                ticks: &clock_ticks,
            };
            let sun = match environment
                .0
                .plain_stack(PlainAttribute::VisualSunAngle)
                .evaluate(&ctx)
            {
                PlainValue::Float(angle) => angle / 360.0,
                _ => 0.0,
            };
            let moon = match environment
                .0
                .plain_stack(PlainAttribute::VisualMoonPhase)
                .evaluate(&ctx)
            {
                PlainValue::MoonPhase(phase) => (phase.index() as f32) / 8.0,
                _ => 0.0,
            };
            (sun, moon)
        }
        None => (0.0, 0.0),
    };
    let runs_normally = world_time
        .server_ticking
        .as_deref()
        .is_none_or(ServerTicking::runs)
        && world_ticks_run(world_time.pause);
    let tick_input = DynamicTickInput {
        position: transform.translation,
        yaw_deg: transform.rotation.yaw(),
        ticking: if runs_normally {
            TickingState::Running
        } else {
            TickingState::Frozen
        },
        game_time: world_time.game_time.as_deref().map_or(0, |time| time.0),
        sun_angle_turns,
        moon_phase_turns,
    };
    if dynamic.dimension() != Some(dimension) {
        dynamic.set_dimension(dimension);
    }
    if dynamic.spawn() != spawn {
        dynamic.set_spawn(spawn);
    }
    if dynamic.recovery() != recovery {
        dynamic.set_recovery(recovery);
    }
    if dynamic.needs_tick_update(tick_input) {
        dynamic.apply_tick(tick_input);
    }
}

#[cfg(test)]
mod tests {
    use bevy::app::{App, Update};
    use bevy::ecs::schedule::SingleThreadedExecutor;
    use bevy::math::DVec3;
    use mcrs_minecraft_client_session::{CurrentDimension, JoinSettings, LocalPlayer, WorldSpawn};
    use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
    use mcrs_minecraft_engine_bus::GameTime;
    use mcrs_minecraft_engine_entity::{Rotation, Transform as PhysicsTransform};
    use mcrs_minecraft_environment::{WorldClock, WorldClocks};
    use mcrs_minecraft_game_mode::GameMode;
    use mcrs_minecraft_gui_item_icon::DynamicIconContext;
    use mcrs_minecraft_protocol_field::GlobalPos;
    use mcrs_minecraft_protocol_field::player::PlayerSpawnInfo;
    use mcrs_minecraft_registries::CurrentRegistries;
    use mcrs_minecraft_registry_fixtures::test_registries;
    use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocationBuf};
    use mcrs_voxel::BlockPos;

    use super::{DynamicIconEnvironment, add_systems};

    #[test]
    fn teardown_resets_dynamic_context_and_environment_and_rejoin_reactivates() {
        let mut app = App::new();
        add_systems(&mut app);
        app.edit_schedule(Update, |schedule| {
            schedule.set_executor(SingleThreadedExecutor::new());
        });
        let registries = test_registries();
        let overworld_loc = ResourceLocationBuf::read("minecraft:overworld").unwrap();
        let overworld_key = ResourceKeyBuf::from_location(overworld_loc.clone());
        let dim_type = registries
            .registry::<DimensionTypeFile>()
            .unwrap()
            .by_name(&overworld_loc)
            .unwrap();
        let clock_registry = registries.registry::<WorldClock>().unwrap();
        let overworld_clock = clock_registry.by_name(&overworld_loc).unwrap();
        let mut clocks = WorldClocks::default();
        clocks.reconcile(clock_registry.len());
        clocks.get_mut(overworld_clock).unwrap().total_ticks = 6000;
        app.insert_resource(CurrentRegistries::new(registries.clone()))
            .insert_resource(clocks)
            .insert_resource(GameTime(1));

        let spawn_session = |app: &mut App| {
            let mut spawn_info =
                PlayerSpawnInfo::new(dim_type, overworld_key.clone(), GameMode::Survival);
            spawn_info.last_depth_location = Some(GlobalPos {
                dimension: overworld_key.clone(),
                pos: BlockPos::new(0, 64, -10),
            });
            let session = app
                .world_mut()
                .spawn((
                    CurrentDimension {
                        key: overworld_key.clone(),
                        dimension_type: dim_type,
                        is_flat: false,
                    },
                    WorldSpawn(GlobalPos {
                        dimension: overworld_key.clone(),
                        pos: BlockPos::new(0, 64, 10),
                    }),
                    JoinSettings {
                        hardcore: false,
                        show_death_screen: true,
                        spawn: spawn_info,
                    },
                ))
                .id();
            let player = app
                .world_mut()
                .spawn((
                    LocalPlayer,
                    PhysicsTransform::from_translation(DVec3::new(0.5, 64.0, 0.5))
                        .with_rotation(Rotation::new(0.0, 0.0)),
                ))
                .id();
            (session, player)
        };

        let (session, player) = spawn_session(&mut app);
        app.world_mut().run_schedule(Update);
        let dynamic = app.world().resource::<DynamicIconContext>();
        assert!(dynamic.is_active());
        assert_eq!(dynamic.dimension(), Some(overworld_loc.as_location()));
        assert!(dynamic.spawn().is_some());
        assert!(dynamic.recovery().is_some());
        assert!(app.world().contains_resource::<DynamicIconEnvironment>());

        app.world_mut().entity_mut(player).despawn();
        app.world_mut().entity_mut(session).despawn();
        app.world_mut().run_schedule(Update);
        let dynamic = app.world().resource::<DynamicIconContext>();
        assert!(!dynamic.is_active());
        assert_eq!(dynamic.dimension(), None);
        assert_eq!(dynamic.spawn(), None);
        assert_eq!(dynamic.recovery(), None);
        assert!(!app.world().contains_resource::<DynamicIconEnvironment>());

        let (_session, _player) = spawn_session(&mut app);
        app.world_mut().run_schedule(Update);
        let dynamic = app.world().resource::<DynamicIconContext>();
        assert!(dynamic.is_active());
        assert_eq!(dynamic.dimension(), Some(overworld_loc.as_location()));
        assert!(dynamic.spawn().is_some());
        assert!(dynamic.recovery().is_some());
        assert!(app.world().contains_resource::<DynamicIconEnvironment>());
    }
}
