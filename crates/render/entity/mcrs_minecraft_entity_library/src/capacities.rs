use mcrs_minecraft_entity_model::ModelRecord;
use mcrs_minecraft_render_controller::RenderControllers;

use crate::records::MAX_LAYERS;

pub const BONES_PER_RIG: u32 = 16;
pub const FACES_PER_RIG: u32 = 96;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RigSize {
    pub cuboids: u32,
    pub bones: u32,
    pub faces: u32,
}

impl RigSize {
    const SMALLEST: Self = Self {
        cuboids: 1,
        bones: 1,
        faces: 1,
    };

    #[must_use]
    pub fn new(controllers: &RenderControllers, models: &[Option<ModelRecord>]) -> Self {
        let layers = controllers.layer_count().min(MAX_LAYERS);
        let in_all_layers = |size: fn(&ModelRecord) -> u32| {
            let largest = models.iter().flatten().map(size).max().unwrap_or(0);
            largest.saturating_mul(layers as u32)
        };
        let drawn_at_once = controllers.geometries().len().min(layers);
        let mut bones: Vec<u32> = models
            .iter()
            .flatten()
            .map(|model| u32::from(model.bone_count))
            .collect();
        bones.sort_unstable_by(|a, b| b.cmp(a));
        Self {
            cuboids: in_all_layers(|model| model.cuboid_count),
            bones: bones.iter().take(drawn_at_once).sum(),
            faces: in_all_layers(|model| u32::from(model.face_count)),
        }
        .max(Self::SMALLEST)
    }

    #[must_use]
    pub fn largest(sizes: impl IntoIterator<Item = Self>) -> Self {
        sizes.into_iter().fold(Self::SMALLEST, Self::max)
    }

    fn max(self, other: Self) -> Self {
        Self {
            cuboids: self.cuboids.max(other.cuboids),
            bones: self.bones.max(other.bones),
            faces: self.faces.max(other.faces),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capacities {
    pub full_rigs: u32,
    pub bones: u32,
    pub faces: u32,
}

impl Capacities {
    #[must_use]
    pub fn for_cap(largest: RigSize, full_rigs: u32) -> Self {
        let budget = |per_rig: u32, largest: u32| {
            full_rigs
                .saturating_mul(per_rig)
                .max(largest)
                .min(full_rigs.saturating_mul(largest))
        };
        Self {
            full_rigs,
            bones: budget(BONES_PER_RIG, largest.bones),
            faces: budget(FACES_PER_RIG, largest.faces),
        }
    }
}

#[cfg(test)]
mod tests {
    use bytemuck::Zeroable;
    use mcrs_minecraft_entity_animation::PropertyDeclarations;

    use super::*;
    use crate::entity_pack::EntityPack;

    const ENTITY: &str = r#"{"minecraft:client_entity": {"description": {"identifier": "test:mob",
        "geometry": {"default": "geometry.mob", "other": "geometry.other"}, "textures": {"default": "mob"},
        "render_controllers": ["controller.render.first", "controller.render.second"]}}}"#;
    const GEOMETRY: &str = r#"{"format_version": "1.12.0", "minecraft:geometry": [
        {"description": {"identifier": "geometry.mob", "texture_width": 16, "texture_height": 16},
            "bones": [{"name": "body", "pivot": [0, 0, 0]}]},
        {"description": {"identifier": "geometry.other", "texture_width": 16, "texture_height": 16},
            "bones": [{"name": "body", "pivot": [0, 0, 0]}]}]}"#;

    fn model(bone_count: u16, cuboid_count: u32, face_count: u16) -> Option<ModelRecord> {
        Some(ModelRecord {
            bone_count,
            cuboid_count,
            face_count,
            ..ModelRecord::zeroed()
        })
    }

    #[test]
    fn a_rig_holds_the_largest_model_in_each_layer_and_the_bones_of_a_model_one_time() {
        let default = model(2, 5, 12);
        let other = model(3, 4, 24);
        let size = |cuboids, bones, faces| RigSize {
            cuboids,
            bones,
            faces,
        };
        for (first, second, models, expected) in [
            (
                "Geometry.default",
                "Geometry.default",
                [default, other],
                size(10, 3, 48),
            ),
            (
                "Geometry.other",
                "Geometry.other",
                [default, other],
                size(10, 3, 48),
            ),
            (
                "Geometry.default",
                "Geometry.other",
                [default, other],
                size(10, 5, 48),
            ),
            (
                "q.is_baby ? Geometry.other : Geometry.default",
                "Geometry.default",
                [default, other],
                size(10, 5, 48),
            ),
            (
                "Array.all[q.is_baby]",
                "Geometry.default",
                [default, other],
                size(10, 5, 48),
            ),
            (
                "Geometry.default",
                "Geometry.other",
                [None, other],
                size(8, 3, 48),
            ),
            (
                "Geometry.default",
                "Geometry.other",
                [None, None],
                size(1, 1, 1),
            ),
        ] {
            let controllers = format!(
                r#"{{"render_controllers": {{
                    "controller.render.first": {{"arrays": {{"geometries": {{"Array.all": ["Geometry.default", "Geometry.other"]}}}},
                        "geometry": "{first}", "textures": ["Texture.default"]}},
                    "controller.render.second": {{"geometry": "{second}", "textures": ["Texture.default"]}}}}}}"#
            );
            let pack = EntityPack::load(
                [
                    ("entity/mob.entity.json", ENTITY),
                    ("models/mob.json", GEOMETRY),
                    ("render_controllers/mob.json", &controllers),
                ],
                &PropertyDeclarations::default(),
            );
            assert!(pack.diagnostics.is_empty(), "{:?}", pack.diagnostics);
            let (_, entity) = pack.entity("test:mob").unwrap();
            assert_eq!(
                RigSize::new(&entity.controllers, &models),
                expected,
                "{first} and {second}"
            );
        }
    }
}
