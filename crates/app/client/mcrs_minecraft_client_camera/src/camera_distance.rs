use crate::medium::{self, NearPlaneFrame, PlayerCameraFog};
use bevy::ecs::system::SystemParam;
use bevy::math::{DVec3, Vec3};
use bevy::prelude::*;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_block::definition::{BlockDefinitions, Blocks};
use mcrs_minecraft_client_column::AIR;
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_client_world::block_target::{Reach, Target, target};
use mcrs_minecraft_engine_entity_visual::CameraMode;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_volume::{BlockVolume, Unavailable};
use mcrs_minecraft_voxel_shape::Aabb;
use mcrs_voxel::BlockPos;

const MIN_CORNER_OFFSET: f32 = 0.1;
pub(crate) const NEAR_PLANE: f32 = 0.05;
const DEFAULT_SCALE: f32 = 1.0;
const DEFAULT_CAMERA_DISTANCE: f32 = 4.0;
const FULL: &[Aabb] = &[Aabb {
    min: Vec3::ZERO,
    max: Vec3::ONE,
}];
const CORNERS: [DVec3; 8] = [
    DVec3::new(-1.0, -1.0, -1.0),
    DVec3::new(1.0, -1.0, -1.0),
    DVec3::new(-1.0, 1.0, -1.0),
    DVec3::new(1.0, 1.0, -1.0),
    DVec3::new(-1.0, -1.0, 1.0),
    DVec3::new(1.0, -1.0, 1.0),
    DVec3::new(-1.0, 1.0, 1.0),
    DVec3::new(1.0, 1.0, 1.0),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VisualShape {
    Collision,
    Empty,
    Full,
    Outline,
}

impl VisualShape {
    fn of(namespace: &str, path: &str) -> Self {
        if namespace != "minecraft" {
            return Self::Collision;
        }
        match path {
            "glass" | "tinted_glass" | "glass_pane" | "iron_bars" | "powder_snow" => Self::Empty,
            "mud" | "soul_sand" => Self::Full,
            "snow" => Self::Outline,
            _ if path.ends_with("stained_glass")
                || path.ends_with("copper_grate")
                || path.ends_with("stained_glass_pane")
                || path.ends_with("copper_bars") =>
            {
                Self::Empty
            }
            _ if path.ends_with("_fence") => Self::Outline,
            _ => Self::Collision,
        }
    }
}

#[derive(Resource, Default)]
pub(crate) struct VisualShapes {
    shapes: Vec<VisualShape>,
    powder_snow: Option<usize>,
}

pub(crate) fn index_visual_shapes(blocks: Res<Blocks>, mut shapes: ResMut<VisualShapes>) {
    shapes.shapes.clear();
    let mut powder_snow = None;
    for (index, entry) in blocks.blocks().iter().enumerate() {
        if entry.identifier.namespace() == "minecraft" && entry.identifier.path() == "powder_snow" {
            powder_snow = Some(index);
        }
        shapes.shapes.push(VisualShape::of(
            entry.identifier.namespace(),
            entry.identifier.path(),
        ));
    }
    shapes
        .map_unchanged(|shapes| &mut shapes.powder_snow)
        .set_if_neq(powder_snow);
}

#[derive(SystemParam)]
pub(crate) struct ThirdPerson<'w> {
    mode: Option<Res<'w, CameraMode>>,
    blocks: Option<Res<'w, Blocks>>,
    store: Option<Res<'w, ColumnStore>>,
    shapes: Res<'w, VisualShapes>,
    camera_fog: Option<ResMut<'w, PlayerCameraFog>>,
}

impl ThirdPerson<'_> {
    pub(crate) fn mode(&self) -> CameraMode {
        self.mode.as_deref().copied().unwrap_or_default()
    }

    pub(crate) fn distance(
        &self,
        instances: Option<&AttributeInstances>,
        view: View,
        offset: f64,
    ) -> f32 {
        let limit = distance_limit(instances);
        let (Some(blocks), Some(store)) = (self.blocks.as_deref(), self.store.as_deref()) else {
            return limit;
        };
        pulled_distance(view, limit, offset, |pos| {
            visual_shape_at(blocks, &self.shapes, store, pos)
        })
    }

    pub(crate) fn write_fog(&mut self, frame: NearPlaneFrame, spectator: bool) {
        let Some(fog) = self.camera_fog.as_mut() else {
            return;
        };
        let next = medium::camera_fog_of(
            self.blocks.as_deref().map(|blocks| &**blocks),
            self.shapes.powder_snow,
            self.store.as_deref(),
            frame,
            spectator,
        );
        fog.set_if_neq(next);
    }
}

fn visual_shape_at<'s>(
    blocks: &'s BlockDefinitions,
    shapes: &VisualShapes,
    store: &ColumnStore,
    pos: BlockPos,
) -> &'s [Aabb] {
    let state = match store.block(pos) {
        Ok(state) => state,
        Err(Unavailable::Outside | Unavailable::Unloaded | Unavailable::Foreign) => AIR,
    };
    let data = blocks.state(state);
    let visual = blocks
        .block_index(state)
        .and_then(|block| shapes.shapes.get(block.index()))
        .copied()
        .unwrap_or(VisualShape::Collision);
    match visual {
        VisualShape::Collision => blocks.shape(data.collision_shape),
        VisualShape::Empty => &[],
        VisualShape::Full => FULL,
        VisualShape::Outline => blocks.shape(data.selection_shape),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct View {
    pub position: DVec3,
    pub direction: DVec3,
}

#[must_use]
pub(crate) fn view_angles(mode: CameraMode, yaw: f32, pitch: f32) -> (f32, f32) {
    match mode {
        CameraMode::ThirdPersonFront => (yaw + 180.0, -pitch),
        CameraMode::FirstPerson | CameraMode::ThirdPersonBack => (yaw, pitch),
    }
}

#[must_use]
pub(crate) fn distance_limit(instances: Option<&AttributeInstances>) -> f32 {
    let read = |attribute: Attribute, default: f32| {
        instances
            .and_then(|instances| instances.value(attribute))
            .map_or(default, |value| value as f32)
    };
    read(Attribute::Scale, DEFAULT_SCALE) * read(Attribute::CameraDistance, DEFAULT_CAMERA_DISTANCE)
}

#[must_use]
pub(crate) fn corner_offset(field_of_view: f32, option_fov: u8, aspect_ratio: f32) -> f64 {
    let widest = field_of_view.max(f32::from(option_fov));
    let half_height = NEAR_PLANE * (widest.to_radians() / 2.0).tan();
    let half_width = half_height * aspect_ratio;
    let length =
        (NEAR_PLANE * NEAR_PLANE + half_height * half_height + half_width * half_width).sqrt();
    f64::from(length.max(MIN_CORNER_OFFSET))
}

#[must_use]
pub(crate) fn pulled_distance<'s>(
    view: View,
    limit: f32,
    offset: f64,
    visual_at: impl Fn(BlockPos) -> &'s [Aabb],
) -> f32 {
    let mut distance = limit;
    for corner in CORNERS {
        let start = view.position + corner * offset;
        let reach = Reach {
            block: f64::from(distance),
            entity: 0.0,
        };
        let hit = target(start, -view.direction, reach, &visual_at, []);
        if let Some(Target::Block(hit)) = hit {
            distance = distance.min(hit.point.distance(start) as f32);
        }
    }
    distance
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy)]
    enum Solid {
        Nowhere,
        Layer(i32),
        Everywhere,
    }

    fn view(direction: DVec3) -> View {
        View {
            position: DVec3::new(0.5, 1.62, 1.0),
            direction,
        }
    }

    #[test]
    fn camera_distance_is_pulled_in_by_a_wall() {
        let wall_distance = 1.9;
        let cases = [
            ("open space", DVec3::Z, Solid::Nowhere, 4.0, 4.0),
            (
                "wall 2 blocks behind",
                DVec3::Z,
                Solid::Layer(-2),
                4.0,
                wall_distance,
            ),
            (
                "wall in front, mirrored view",
                DVec3::NEG_Z,
                Solid::Layer(3),
                4.0,
                wall_distance,
            ),
            ("eye inside a block", DVec3::Z, Solid::Everywhere, 4.0, 0.0),
            ("short limit", DVec3::Z, Solid::Layer(-2), 1.0, 1.0),
            ("attribute distance 8", DVec3::Z, Solid::Nowhere, 8.0, 8.0),
            (
                "scale 2 times distance 4",
                DVec3::Z,
                Solid::Nowhere,
                2.0 * 4.0,
                8.0,
            ),
            ("distance 0", DVec3::Z, Solid::Nowhere, 0.0, 0.0),
        ];
        for (name, direction, solid, limit, expected) in cases {
            let visual_at = |pos: BlockPos| -> &'static [Aabb] {
                let blocked = match solid {
                    Solid::Nowhere => false,
                    Solid::Layer(z) => pos.as_ivec3().z == z,
                    Solid::Everywhere => true,
                };
                if blocked { FULL } else { &[] }
            };
            let distance = pulled_distance(view(direction), limit, 0.1, visual_at);
            assert!((distance - expected).abs() < 1e-4, "{name}: {distance}");
        }
    }

    #[test]
    fn the_corner_offset_grows_with_the_field_of_view_and_the_aspect_ratio() {
        let cases = [(70.0, 70, 16.0 / 9.0, 0.1), (110.0, 70, 16.0 / 9.0, 0.154)];
        for (field_of_view, option, aspect, expected) in cases {
            let offset = corner_offset(field_of_view, option, aspect);
            assert!(
                (offset - expected).abs() < 1e-3,
                "{field_of_view}: {offset}"
            );
        }
        let option_wins = corner_offset(40.0, 110, 16.0 / 9.0);
        assert!((option_wins - 0.154).abs() < 1e-3, "{option_wins}");
    }

    #[test]
    fn front_mode_mirrors_the_view() {
        assert_eq!(
            view_angles(CameraMode::ThirdPersonFront, 30.0, 10.0),
            (210.0, -10.0)
        );
        assert_eq!(
            view_angles(CameraMode::ThirdPersonBack, 30.0, 10.0),
            (30.0, 10.0)
        );
    }

    #[test]
    fn a_visual_shape_belongs_to_the_minecraft_namespace_only() {
        let cases = [
            ("minecraft", "glass", VisualShape::Empty),
            ("other", "glass", VisualShape::Collision),
            ("minecraft", "stone", VisualShape::Collision),
        ];
        for (namespace, path, expected) in cases {
            assert_eq!(
                VisualShape::of(namespace, path),
                expected,
                "{namespace}:{path}"
            );
        }
    }
}
