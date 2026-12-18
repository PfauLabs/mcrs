use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use glam::DVec3;
use mcrs_minecraft_block::definition::{BlockDefinitions, Blocks, FluidState};
use mcrs_minecraft_block::placement_filter::FaceTest;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_block_support::face_passes;
use mcrs_minecraft_client_camera::{FovOptions, PlayerCamera};
use mcrs_minecraft_client_column::AIR;
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_client_player::LocalMotion;
use mcrs_minecraft_client_session::Player;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_engine_entity_visual::CameraMode;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_render_frame::CameraOrigin;
use mcrs_minecraft_volume::{BlockVolume, Unavailable};
use mcrs_voxel::{BlockPos, BlockStateId};

pub use mcrs_minecraft_fog::CameraMedium;
pub use mcrs_minecraft_render_frame::{
    ActiveCameraMedium, CameraWorldPosition, UnderwaterOverlayActive,
};

const NEAR_PLANE: f64 = 0.05;
const FLUID_HEIGHT_DIVISOR: f64 = 9.0;
const DEFAULT_ASPECT_RATIO: f64 = 16.0 / 9.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraMediumProbe {
    pub position: DVec3,
    pub forward: DVec3,
    pub up: DVec3,
    pub left: DVec3,
    pub fov_option_degrees: f64,
    pub aspect_ratio: f64,
}

#[must_use]
pub fn underwater_overlay_active(
    medium: CameraMedium,
    camera_mode: CameraMode,
    game_mode: Option<GameMode>,
    sleeping: bool,
) -> bool {
    medium == CameraMedium::Water
        && camera_mode.is_first_person()
        && game_mode != Some(GameMode::Spectator)
        && !sleeping
}

#[must_use]
pub fn detect_camera_medium(
    probe: CameraMediumProbe,
    blocks: &BlockDefinitions,
    read_block: impl Fn(BlockPos) -> BlockStateId,
) -> CameraMedium {
    let water_id = Fluid::Water.id();
    let lava_id = Fluid::Lava.id();
    let powder_snow_id = Block::PowderSnow.id();

    let cell = block_pos_of(probe.position);
    let cell_state = read_block(cell);
    if let Some(fluid) = blocks.state(cell_state).fluid
        && fluid.fluid == water_id
    {
        let height = fluid_surface_height(cell, fluid, blocks, &read_block);
        if probe.position.y < f64::from(cell.y) + height {
            return CameraMedium::Water;
        }
    }

    let half_height = NEAR_PLANE * (probe.fov_option_degrees.to_radians() * 0.5).tan();
    let half_width = half_height * probe.aspect_ratio;
    let near = NEAR_PLANE * probe.forward;
    let points = [
        probe.position + near,
        probe.position + near + half_height * probe.up + half_width * probe.left,
        probe.position + near + half_height * probe.up - half_width * probe.left,
        probe.position + near - half_height * probe.up + half_width * probe.left,
        probe.position + near - half_height * probe.up - half_width * probe.left,
    ];

    for point in points {
        let pt_cell = block_pos_of(point);
        let state = read_block(pt_cell);
        let fluid = blocks.state(state).fluid;
        if let Some(fluid) = fluid
            && fluid.fluid == lava_id
        {
            let height = fluid_surface_height(pt_cell, fluid, blocks, &read_block);
            if point.y <= f64::from(pt_cell.y) + height {
                return CameraMedium::Lava;
            }
            continue;
        }
        if fluid.is_none_or(|fluid| fluid.fluid == water_id)
            && blocks.block_index(state) == Some(powder_snow_id)
        {
            return CameraMedium::PowderSnow;
        }
    }

    CameraMedium::Air
}

fn block_pos_of(point: DVec3) -> BlockPos {
    BlockPos::new(
        point.x.floor() as i32,
        point.y.floor() as i32,
        point.z.floor() as i32,
    )
}

fn fluid_surface_height(
    cell: BlockPos,
    fluid: FluidState,
    blocks: &BlockDefinitions,
    read_block: &impl Fn(BlockPos) -> BlockStateId,
) -> f64 {
    let above_pos = BlockPos::new(cell.x, cell.y.saturating_add(1), cell.z);
    let above = read_block(above_pos);
    if fluid.source {
        let support = blocks.support_shape(above);
        if face_passes(blocks.shape(support), Direction::Down, FaceTest::Full) {
            return 1.0;
        }
    }
    if blocks
        .state(above)
        .fluid
        .is_some_and(|above_fluid| above_fluid.fluid == fluid.fluid)
    {
        return 1.0;
    }
    f64::from(fluid.level) / FLUID_HEIGHT_DIVISOR
}

#[derive(SystemParam)]
pub(crate) struct CameraMediumInputs<'w, 's> {
    blocks: Option<Res<'w, Blocks>>,
    store: Option<Res<'w, ColumnStore>>,
    options: Option<Res<'w, FovOptions>>,
    world_position: Option<Res<'w, CameraWorldPosition>>,
    origin: Option<Res<'w, CameraOrigin>>,
    camera_mode: Option<Res<'w, CameraMode>>,
    camera: Query<'w, 's, (&'static GlobalTransform, &'static Projection), With<PlayerCamera>>,
    player: Query<
        'w,
        's,
        (
            Option<&'static PlayerGameMode>,
            Option<&'static LocalMotion>,
        ),
        With<Player>,
    >,
}

pub(crate) fn update_camera_medium(
    inputs: CameraMediumInputs,
    mut medium: ResMut<ActiveCameraMedium>,
    mut underwater_overlay: ResMut<UnderwaterOverlayActive>,
) {
    let (Some(blocks), Some(store), Ok((transform, projection))) =
        (inputs.blocks, inputs.store, inputs.camera.single())
    else {
        medium.set_if_neq(ActiveCameraMedium(CameraMedium::Air));
        underwater_overlay.set_if_neq(UnderwaterOverlayActive(false));
        return;
    };
    let position = match (inputs.world_position.as_deref(), inputs.origin.as_deref()) {
        (Some(world), _) => world.0,
        (None, Some(origin)) => origin.section.as_dvec3() * 16.0 + origin.offset.as_dvec3(),
        (None, None) => transform.translation().as_dvec3(),
    };
    if !position.is_finite() {
        medium.set_if_neq(ActiveCameraMedium(CameraMedium::Air));
        underwater_overlay.set_if_neq(UnderwaterOverlayActive(false));
        return;
    }
    let aspect_ratio = match projection {
        Projection::Perspective(perspective) if perspective.aspect_ratio.is_finite() => {
            f64::from(perspective.aspect_ratio)
        }
        _ => DEFAULT_ASPECT_RATIO,
    };
    let fov_option_degrees = f64::from(inputs.options.map_or(70, |options| options.fov));
    let probe = CameraMediumProbe {
        position,
        forward: transform.forward().as_dvec3(),
        up: transform.up().as_dvec3(),
        left: transform.left().as_dvec3(),
        fov_option_degrees,
        aspect_ratio,
    };
    let detected = detect_camera_medium(probe, &blocks, |pos| match store.block(pos) {
        Ok(state) => state,
        Err(Unavailable::Outside | Unavailable::Unloaded | Unavailable::Foreign) => AIR,
    });
    medium.set_if_neq(ActiveCameraMedium(detected));

    let camera_mode = inputs.camera_mode.as_deref().copied().unwrap_or_default();
    let (game_mode, sleeping) =
        inputs
            .player
            .single()
            .ok()
            .map_or((None, false), |(mode, motion)| {
                (
                    mode.map(|mode| mode.0),
                    motion.is_some_and(|motion| motion.0.pose == Pose::Sleeping),
                )
            });
    let overlay = underwater_overlay_active(detected, camera_mode, game_mode, sleeping);
    underwater_overlay.set_if_neq(UnderwaterOverlayActive(overlay));
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use mcrs_minecraft_client_column::{Column, Section};
    use mcrs_minecraft_player_motion_state::PlayerState;
    use mcrs_minecraft_registry_fixtures::blocks;
    use mcrs_minecraft_volume::ColumnLayout;
    use mcrs_voxel::{ColumnPos, LocalPos};

    use super::*;

    fn probe_at(position: DVec3) -> CameraMediumProbe {
        CameraMediumProbe {
            position,
            forward: DVec3::NEG_Z,
            up: DVec3::Y,
            left: DVec3::NEG_X,
            fov_option_degrees: 70.0,
            aspect_ratio: 16.0 / 9.0,
        }
    }

    fn single_cell(at: BlockPos, state: BlockStateId) -> impl Fn(BlockPos) -> BlockStateId {
        move |pos| if pos == at { state } else { AIR }
    }

    fn from_cells(cells: &[(BlockPos, BlockStateId)]) -> HashMap<BlockPos, BlockStateId> {
        cells.iter().copied().collect()
    }

    fn water_column_app(water_y: i32, camera_pos: DVec3) -> (App, Entity) {
        let defs = blocks();
        let water = defs.default_state("minecraft:water").unwrap();
        let section_y = water_y >> 4;
        let local_y = (water_y & 15) as u8;
        let mut section = Section::air();
        section.blocks[LocalPos::new(0, local_y, 0).index()] = water;

        let mut store = ColumnStore::default();
        store.enter(ColumnLayout::new(section_y, 1).unwrap());
        store.insert(
            ColumnPos::new(0, 0),
            Column::unlit(section_y, vec![Some(section)]),
        );

        let mut app = App::new();
        app.insert_resource(defs.clone())
            .insert_resource(store)
            .insert_resource(CameraOrigin::of(camera_pos))
            .insert_resource(CameraWorldPosition(camera_pos))
            .init_resource::<CameraMode>()
            .init_resource::<ActiveCameraMedium>()
            .init_resource::<UnderwaterOverlayActive>()
            .add_systems(Update, update_camera_medium);

        app.world_mut().spawn((
            PlayerCamera,
            GlobalTransform::from_translation(camera_pos.as_vec3()),
            Projection::Perspective(PerspectiveProjection::default()),
        ));
        let player = app
            .world_mut()
            .spawn((
                Player,
                PlayerGameMode(GameMode::Survival),
                LocalMotion(PlayerState::default()),
            ))
            .id();
        (app, player)
    }

    #[test]
    fn camera_medium_strict_water_surface_and_waterlogged() {
        let defs = blocks();
        let water = defs.default_state("minecraft:water").unwrap();
        let lava = defs.default_state("minecraft:lava").unwrap();
        let powder_snow = defs.default_state("minecraft:powder_snow").unwrap();
        let stone = defs.default_state("minecraft:stone").unwrap();
        let slab = defs.block("minecraft:oak_slab").unwrap();
        let waterlogged_slab = slab
            .with_text(slab.default_state_id, "waterlogged", "true")
            .unwrap();

        let h = 8.0 / 9.0;
        let origin = BlockPos::new(0, 64, 0);
        let world_water = single_cell(origin, water);
        assert_eq!(
            detect_camera_medium(probe_at(DVec3::new(0.5, 64.0 + h, 0.5)), defs, &world_water),
            CameraMedium::Air
        );
        assert_eq!(
            detect_camera_medium(
                probe_at(DVec3::new(0.5, 64.0 + h - 1e-6, 0.5)),
                defs,
                &world_water,
            ),
            CameraMedium::Water
        );

        let pitched_into_water = CameraMediumProbe {
            position: DVec3::new(0.5, 64.0 + h + 0.01, 0.5),
            forward: DVec3::NEG_Y,
            up: DVec3::Z,
            ..probe_at(DVec3::ZERO)
        };
        assert_eq!(
            detect_camera_medium(pitched_into_water, defs, &world_water),
            CameraMedium::Air
        );

        let capped = from_cells(&[(origin, water), (BlockPos::new(0, 65, 0), stone)]);
        assert_eq!(
            detect_camera_medium(probe_at(DVec3::new(0.5, 64.95, 0.5)), defs, |pos| {
                capped.get(&pos).copied().unwrap_or(AIR)
            }),
            CameraMedium::Water
        );

        let world_waterlogged = single_cell(origin, waterlogged_slab);
        assert_eq!(
            detect_camera_medium(
                probe_at(DVec3::new(0.5, 64.0 + h - 1e-4, 0.5)),
                defs,
                &world_waterlogged,
            ),
            CameraMedium::Water
        );
        assert_eq!(
            detect_camera_medium(
                probe_at(DVec3::new(0.5, 64.0 + h, 0.5)),
                defs,
                &world_waterlogged,
            ),
            CameraMedium::Air
        );

        let lava_cell = single_cell(BlockPos::new(0, 64, -1), lava);
        assert_eq!(
            detect_camera_medium(probe_at(DVec3::new(0.5, 64.5, 0.02)), defs, lava_cell),
            CameraMedium::Lava
        );

        let split = from_cells(&[
            (BlockPos::new(0, 64, -1), powder_snow),
            (BlockPos::new(1, 64, -1), lava),
        ]);
        let split_probe = CameraMediumProbe {
            position: DVec3::new(0.98, 64.5, 0.02),
            fov_option_degrees: 90.0,
            ..probe_at(DVec3::ZERO)
        };
        assert_eq!(
            detect_camera_medium(split_probe, defs, |pos| {
                split.get(&pos).copied().unwrap_or(AIR)
            }),
            CameraMedium::PowderSnow
        );
    }

    #[test]
    fn exact_f64_water_surface_boundary_stays_air_via_camera_world_position() {
        let surface_y = 65.0 + 8.0 / 9.0;
        let surface = DVec3::new(0.5, surface_y, 0.5);
        let (mut app, _) = water_column_app(65, surface);

        app.update();
        assert_eq!(
            app.world().resource::<ActiveCameraMedium>().0,
            CameraMedium::Air
        );
        assert!(!app.world().resource::<UnderwaterOverlayActive>().0);

        app.world_mut().resource_mut::<CameraWorldPosition>().0 =
            DVec3::new(0.5, surface_y - 1e-12, 0.5);
        app.update();
        assert_eq!(
            app.world().resource::<ActiveCameraMedium>().0,
            CameraMedium::Water
        );
        assert!(app.world().resource::<UnderwaterOverlayActive>().0);
    }

    #[test]
    fn underwater_overlay_gated_by_camera_mode_spectator_and_sleeping() {
        let (mut app, player) = water_column_app(65, DVec3::new(0.5, 65.5, 0.5));

        app.update();
        assert_eq!(
            app.world().resource::<ActiveCameraMedium>().0,
            CameraMedium::Water
        );
        assert!(app.world().resource::<UnderwaterOverlayActive>().0);

        for mode in [CameraMode::ThirdPersonBack, CameraMode::ThirdPersonFront] {
            *app.world_mut().resource_mut::<CameraMode>() = mode;
            app.update();
            assert_eq!(
                app.world().resource::<ActiveCameraMedium>().0,
                CameraMedium::Water
            );
            assert!(!app.world().resource::<UnderwaterOverlayActive>().0);
        }

        *app.world_mut().resource_mut::<CameraMode>() = CameraMode::FirstPerson;
        app.world_mut()
            .entity_mut(player)
            .insert(PlayerGameMode(GameMode::Spectator));
        app.update();
        assert_eq!(
            app.world().resource::<ActiveCameraMedium>().0,
            CameraMedium::Water
        );
        assert!(!app.world().resource::<UnderwaterOverlayActive>().0);

        let sleeping = PlayerState {
            pose: Pose::Sleeping,
            ..Default::default()
        };
        app.world_mut()
            .entity_mut(player)
            .insert((PlayerGameMode(GameMode::Survival), LocalMotion(sleeping)));
        app.update();
        assert_eq!(
            app.world().resource::<ActiveCameraMedium>().0,
            CameraMedium::Water
        );
        assert!(!app.world().resource::<UnderwaterOverlayActive>().0);
    }
}
