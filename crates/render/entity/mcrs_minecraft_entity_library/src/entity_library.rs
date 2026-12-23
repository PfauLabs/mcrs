use core::num::NonZero;
use std::collections::HashMap;
use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use mcrs_minecraft_entity_animation::{Rig, ScopeRate};
use mcrs_minecraft_entity_kind::{BabyScale, EntitySize, has_kind};
use mcrs_minecraft_entity_model::{
    BakedCube, BakedGeometry, BoneRecord, CuboidRecords, ModelRecord,
};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_render_controller::{LayerChoice, RenderControllers};

use crate::frame_queries::follows_layer_change;
use crate::impostor_frame::{ImpostorFrames, entity_point};
use crate::pose_program::{PoseProgram, PoseProgramError};
use crate::records::{HIDEABLE_ENTRIES, MAX_LAYERS};

pub const NO_PALETTE: u16 = u16::MAX;
pub const MAX_DEFINITIONS: usize = 16;
pub const MAX_ARRAYS: usize = 8;

#[derive(Clone, Copy, Debug)]
pub struct DefinitionSource<'a> {
    pub rig: &'a Rig,
    pub geometries: &'a [Option<BakedGeometry>],
    pub controllers: &'a RenderControllers,
    pub death_flip: f32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextureImage {
    pub identifier: String,
    pub width: NonZero<u32>,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct VariantRecord {
    pub array_layer: u32,
    pub uv_scale: [f32; 2],
    pub cutout_first: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextureArray {
    pub side: u32,
    pub layers: Vec<Vec<u8>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DrawnBones {
    pub hideable: u16,
    pub fixed: bool,
}

#[derive(Clone, Debug)]
pub struct DefinitionTables {
    pub identifier: String,
    pub first_model: u32,
    pub models: Vec<Option<u16>>,
    pub drawn_bones: Vec<DrawnBones>,
    pub scope_rate: ScopeRate,
    pub palette: Vec<String>,
    pub part_masks: Vec<Vec<u16>>,
    pub expand_lanes: u32,
    pub max_bones: u32,
    pub death_flip: f32,
    pub program: Result<PoseProgram, PoseProgramError>,
    pub box_height: f32,
    pub baby_scale: f32,
}

impl DefinitionTables {
    #[must_use]
    pub fn palette_entry(&self, name: &str) -> Option<usize> {
        self.palette
            .iter()
            .position(|entry| entry.eq_ignore_ascii_case(name))
    }

    #[must_use]
    pub fn draws(&self, choice: &LayerChoice) -> bool {
        self.drawn_bones
            .get(choice.geometry)
            .is_some_and(|bones| bones.fixed || bones.hideable & !self.hidden_mask(choice) != 0)
    }

    #[must_use]
    pub fn animates_on_cpu(&self) -> bool {
        self.program
            .as_ref()
            .is_ok_and(|program| program.inputs.is_used() || self.scope_rate != ScopeRate::Change)
    }

    #[must_use]
    pub fn animates_each_frame(&self, rig: &Rig) -> bool {
        self.scope_rate == ScopeRate::Frame
            || self.program.as_ref().is_ok_and(|program| {
                program.inputs.is_used() && program.inputs.needs_frame_update(rig)
            })
    }

    #[must_use]
    pub fn hidden_mask(&self, choice: &LayerChoice) -> u16 {
        let Some(masks) = self.part_masks.get(choice.entry) else {
            return 0;
        };
        let mut hidden = 0u16;
        for (index, mask) in masks.iter().enumerate() {
            if choice.shows_part(index) {
                hidden &= !mask;
            } else {
                hidden |= mask;
            }
        }
        hidden
    }
}

#[derive(Clone, Debug, Default)]
pub struct EntityLibrary {
    pub definitions: Vec<DefinitionTables>,
    pub models: Vec<ModelRecord>,
    pub bones: Vec<BoneRecord>,
    pub cuboids: Vec<u8>,
    pub variants: Vec<VariantRecord>,
    pub cutout: Vec<u8>,
    pub rest_bones: Vec<[[f32; 4]; 3]>,
    pub impostor_frames: Vec<ImpostorFrames>,
    pub arrays: Vec<TextureArray>,
    pub textures: HashMap<String, u16>,
    pub skin_variants: Range<u16>,
    pub diagnostics: Vec<String>,
}

impl EntityLibrary {
    #[must_use]
    pub fn build(
        sources: &[DefinitionSource<'_>],
        textures: &[TextureImage],
        layer_limit: u32,
    ) -> Self {
        let mut library = Self::default();
        let mut baked: Vec<&BakedGeometry> = Vec::new();
        for source in sources.iter().take(MAX_DEFINITIONS) {
            let layers = source.controllers.layer_count();
            if layers > MAX_LAYERS {
                library.diagnostics.push(format!(
                    "{}: {layers} render controller layers; the entity passes draw the first {MAX_LAYERS}",
                    source.rig.identifier
                ));
            }
            let definition = library.add_definition(source, &mut baked);
            library.definitions.push(definition);
        }
        if sources.len() > MAX_DEFINITIONS {
            library.diagnostics.push(format!(
                "{} client entity definitions; the entity passes draw the first {MAX_DEFINITIONS}",
                sources.len()
            ));
        }
        library.add_textures(textures, &baked, layer_limit.max(1));
        library
    }

    #[must_use]
    pub fn input_values(&self) -> u32 {
        self.definitions
            .iter()
            .filter_map(|definition| definition.program.as_ref().ok())
            .map(|program| program.inputs.values)
            .max()
            .unwrap_or(0)
    }

    fn add_definition<'a>(
        &mut self,
        source: &DefinitionSource<'a>,
        baked: &mut Vec<&'a BakedGeometry>,
    ) -> DefinitionTables {
        let rig = source.rig;
        let mut palette = hideable_bones(source);
        if palette.len() > HIDEABLE_ENTRIES {
            self.diagnostics.push(format!(
                "{}: more than {HIDEABLE_ENTRIES} bones can be hidden; the rest always draw",
                rig.identifier
            ));
        }
        for bone in &rig.bones {
            if !palette.iter().any(|name| name.eq_ignore_ascii_case(bone)) {
                palette.push(bone.clone());
            }
        }
        let palette_of_bone: Vec<usize> = rig
            .bones
            .iter()
            .map(|bone| {
                palette
                    .iter()
                    .position(|name| name.eq_ignore_ascii_case(bone))
                    .unwrap_or(0)
            })
            .collect();
        let first_geometry = baked.len();
        let first_model = self.models.len() as u32;
        let mut models = Vec::with_capacity(source.geometries.len());
        let mut drawn_bones = Vec::with_capacity(source.geometries.len());
        let mut largest_cuboids = 0;
        let mut model_bones = Vec::with_capacity(source.geometries.len());
        let mut rest_points = Vec::new();
        let first_frames = self.impostor_frames.len();
        for geometry in source.geometries {
            let Some(geometry) = geometry else {
                models.push(None);
                model_bones.push(0);
                drawn_bones.push(DrawnBones::default());
                continue;
            };
            drawn_bones.push(bones_with_cubes(geometry, &palette));
            match self.add_model(geometry, &palette) {
                Ok(model) => {
                    models.push(Some(model));
                    baked.push(geometry);
                    largest_cuboids = largest_cuboids.max(geometry.cubes.len() as u32);
                    model_bones.push(geometry.bones.len() as u32);
                    let points: Vec<Vec3> = rest_corners(geometry).collect();
                    self.impostor_frames
                        .push(ImpostorFrames::enclosing(&points));
                    rest_points.extend(points);
                }
                Err(message) => {
                    self.diagnostics.push(format!(
                        "{} / {}: {message}",
                        rig.identifier, geometry.identifier
                    ));
                    models.push(None);
                    model_bones.push(0);
                }
            }
        }
        let layers = source.controllers.layer_count().min(MAX_LAYERS) as u32;
        let mut selectable_bones: Vec<u32> = source
            .controllers
            .geometries()
            .into_iter()
            .filter_map(|geometry| model_bones.get(geometry).copied())
            .collect();
        selectable_bones.sort_unstable_by(|a, b| b.cmp(a));
        let max_bones: u32 = selectable_bones.iter().take(layers as usize).sum();
        let drawable: Vec<(u16, &BakedGeometry)> = models
            .iter()
            .copied()
            .flatten()
            .zip(baked.iter().copied().skip(first_geometry))
            .collect();
        let program = PoseProgram::generate(rig, &palette_of_bone, &drawable);
        if let Err(error) = &program {
            self.diagnostics
                .push(format!("{}: no GPU pose: {error}", rig.identifier));
        }
        let depth_radius = ImpostorFrames::enclosing(&rest_points).depth_radius;
        for frames in self.impostor_frames.iter_mut().skip(first_frames) {
            frames.depth_radius = depth_radius;
        }
        let (box_height, baby_scale) = box_size(&rig.identifier, &rest_points);
        DefinitionTables {
            identifier: rig.identifier.clone(),
            first_model,
            models,
            drawn_bones,
            scope_rate: rig.scope_rate(source.controllers.variables(), follows_layer_change),
            part_masks: source.controllers.part_masks(&palette, HIDEABLE_ENTRIES),
            palette,
            expand_lanes: (layers * largest_cuboids).max(1),
            max_bones: max_bones.max(1),
            death_flip: source.death_flip,
            program,
            box_height,
            baby_scale,
        }
    }

    fn add_model(&mut self, geometry: &BakedGeometry, palette: &[String]) -> Result<u16, String> {
        let index = u16::try_from(self.models.len()).map_err(|_| "too many models".to_owned())?;
        let records = CuboidRecords::new(geometry).map_err(|error| error.to_string())?;
        let first_bone = self.bones.len() as u32;
        let first_cuboid = (self.cuboids.len() / 32) as u32;
        for transform in geometry.model_transforms(&[]) {
            let linear = transform.matrix3;
            let translation = transform.translation;
            self.rest_bones.push([0, 1, 2].map(|row| {
                [
                    linear.x_axis[row],
                    linear.y_axis[row],
                    linear.z_axis[row],
                    translation[row],
                ]
            }));
        }
        for bone in &geometry.bones {
            let entry = palette
                .iter()
                .position(|name| name.eq_ignore_ascii_case(&bone.name))
                .and_then(|entry| u16::try_from(entry).ok())
                .unwrap_or(NO_PALETTE);
            self.bones.push(BoneRecord::new(bone, entry));
        }
        records.extend_bytes(&mut self.cuboids);
        let mut record = ModelRecord::new(geometry, first_bone, first_cuboid);
        record.cuboid_count = records.cuboids.len() as u32;
        self.models.push(record);
        Ok(index)
    }

    fn add_textures(
        &mut self,
        textures: &[TextureImage],
        baked: &[&BakedGeometry],
        layer_limit: u32,
    ) {
        let slots = self.cuboids.len() / 32;
        for image in textures {
            let width = image.width;
            let side = NonZero::new(image.height).map_or(width, |height| width.max(height));
            let array = match self.arrays.iter().position(|array| {
                array.side == side.get() && (array.layers.len() as u32) < layer_limit
            }) {
                Some(array) => array,
                None if self.arrays.len() < MAX_ARRAYS => {
                    self.arrays.push(TextureArray {
                        side: side.get(),
                        layers: Vec::new(),
                    });
                    self.arrays.len() - 1
                }
                None => {
                    self.diagnostics.push(format!(
                        "{}: more than {MAX_ARRAYS} entity texture arrays",
                        image.identifier
                    ));
                    continue;
                }
            };
            let Some(target) = self.arrays.get_mut(array) else {
                continue;
            };
            let layer = target.layers.len() as u32;
            target.layers.push(pad(image, width, side));
            let Ok(variant) = u16::try_from(self.variants.len()) else {
                continue;
            };
            let cutout_first = self.cutout.len() as u32;
            self.cutout.resize(self.cutout.len() + slots, 0);
            for (model, geometry) in self.models.iter().zip(baked) {
                for (index, cube) in geometry.cubes.iter().enumerate() {
                    let at = cutout_first as usize + model.first_cuboid as usize + index;
                    if let Some(byte) = self.cutout.get_mut(at) {
                        *byte = cutout_faces(image, cube);
                    }
                }
            }
            self.variants.push(VariantRecord {
                array_layer: layer | ((array as u32) << 16),
                uv_scale: [
                    image.width.get() as f32 / side.get() as f32,
                    image.height as f32 / side.get() as f32,
                ],
                cutout_first,
            });
            self.textures.insert(image.identifier.clone(), variant);
        }
        while !self.cutout.len().is_multiple_of(4) {
            self.cutout.push(0);
        }
    }
}

fn hideable_bones(source: &DefinitionSource<'_>) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for geometry in source.geometries.iter().flatten() {
        for (index, bone) in geometry.bones.iter().enumerate() {
            if geometry.cubes.iter().any(|cube| cube.bone == index)
                && source.controllers.hides_bone(&bone.name)
                && !names
                    .iter()
                    .any(|name| name.eq_ignore_ascii_case(&bone.name))
            {
                names.push(bone.name.to_ascii_lowercase());
            }
        }
    }
    names
}

fn bones_with_cubes(geometry: &BakedGeometry, palette: &[String]) -> DrawnBones {
    let mut drawn = DrawnBones::default();
    for cube in &geometry.cubes {
        let entry = geometry.bones.get(cube.bone).and_then(|bone| {
            palette
                .iter()
                .take(HIDEABLE_ENTRIES)
                .position(|name| name.eq_ignore_ascii_case(&bone.name))
        });
        match entry {
            Some(entry) => drawn.hideable |= 1 << entry,
            None => drawn.fixed = true,
        }
    }
    drawn
}

fn box_size(identifier: &str, rest_points: &[Vec3]) -> (f32, f32) {
    let kind = EntityType::read(identifier).filter(|kind| has_kind(*kind));
    let (low, high) = rest_points
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), point| {
            (low.min(point.y), high.max(point.y))
        });
    let box_height = match kind.map(EntitySize::of) {
        Some(size) if size.height > 0.0 => size.height,
        _ if low < high => high - low,
        _ => 1.0,
    };
    (box_height, kind.map_or(1.0, |kind| BabyScale::of(kind).0))
}

fn rest_corners(geometry: &BakedGeometry) -> impl Iterator<Item = Vec3> + '_ {
    let transforms = geometry.model_transforms(&[]);
    geometry.cubes.iter().flat_map(move |cube| {
        let transform = transforms.get(cube.bone).copied().unwrap_or_default();
        cube.faces
            .iter()
            .flat_map(|face| face.corners)
            .map(move |corner| entity_point(transform.transform_point3(corner)))
    })
}

fn pad(image: &TextureImage, width: NonZero<u32>, side: NonZero<u32>) -> Vec<u8> {
    if image.rgba.is_empty() {
        return Vec::new();
    }
    let side_texels = side.get() as usize;
    let width_texels = width.get() as usize;
    let mut out = vec![0; side_texels * side_texels * 4];
    let source = image
        .rgba
        .as_chunks::<4>()
        .0
        .chunks(width.get() as usize)
        .filter(|row| row.len() == width_texels);
    let target = out.as_chunks_mut::<4>().0.chunks_mut(side.get() as usize);
    for (target, row) in target.zip(source) {
        for (texel, source) in target.iter_mut().zip(row) {
            *texel = *source;
        }
    }
    out
}

fn cutout_faces(image: &TextureImage, cube: &BakedCube) -> u8 {
    cube.faces
        .iter()
        .filter(|face| has_cutout(image, face.uvs))
        .fold(0, |mask, face| mask | face.face.mask_bit())
}

fn has_cutout(image: &TextureImage, uvs: [glam::Vec2; 4]) -> bool {
    let image_width = image.width.get();
    let (width, height) = (image_width as f32, image.height as f32);
    let min = uvs.iter().fold(glam::Vec2::INFINITY, |a, b| a.min(*b));
    let max = uvs.iter().fold(glam::Vec2::NEG_INFINITY, |a, b| a.max(*b));
    let x0 = (min.x * width).floor().max(0.0) as u32;
    let y0 = (min.y * height).floor().max(0.0) as u32;
    let x1 = ((max.x * width).ceil() as u32).min(image_width);
    let y1 = ((max.y * height).ceil() as u32).min(image.height);
    for y in y0..y1 {
        for x in x0..x1 {
            let alpha = image
                .rgba
                .get(((y * image_width + x) * 4 + 3) as usize)
                .copied()
                .unwrap_or(0);
            if f32::from(alpha) / 255.0 < 0.1 {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_entity_animation::{EntityAnimation, EntityQuery, PropertyDeclarations};
    use mcrs_minecraft_render_controller::RenderQuery;
    use mcrs_molang::Value;
    use mcrs_molang_vm::ScalarVm;

    use super::*;
    use crate::entity_pack::EntityPack;

    const ENTITY: &str = r#"{"minecraft:client_entity": {"description": {"identifier": "test:mob",
        "geometry": {"default": "geometry.mob"}, "textures": {"default": "mob"},
        "render_controllers": ["controller.render.mob"]}}}"#;
    const GEOMETRY: &str = r#"{"format_version": "1.12.0", "minecraft:geometry": [{
        "description": {"identifier": "geometry.mob", "texture_width": 16, "texture_height": 16},
        "bones": [{"name": "body", "pivot": [0, 0, 0]}, {"name": "head", "parent": "body", "pivot": [0, 1, 0],
            "cubes": [{"origin": [0, 0, 0], "size": [1, 1, 1], "uv": [0, 0]}]}]}]}"#;
    const CONTROLLERS: &str = r#"{"render_controllers": {"controller.render.mob": {
        "geometry": "Geometry.default", "textures": ["Texture.default"],
        "part_visibility": [{"head": false}, {"h*": "q.is_baby"}]}}}"#;

    #[test]
    fn a_later_part_visibility_pattern_overrides_an_earlier_one() {
        let pack = EntityPack::load(
            [
                ("entity/mob.entity.json", ENTITY),
                ("models/mob.json", GEOMETRY),
                ("render_controllers/mob.json", CONTROLLERS),
            ],
            &PropertyDeclarations::default(),
        );
        assert!(pack.diagnostics.is_empty(), "{:?}", pack.diagnostics);
        let library = EntityLibrary::build(&pack.sources(), &[], 1);
        let (definition, entity) = pack.entity("test:mob").unwrap();
        let tables = &library.definitions[definition];
        let head = 1 << tables.palette_entry("head").unwrap();
        let mut vm = ScalarVm::new();
        let mut animation = EntityAnimation::new(&entity.rig, 0);
        for (baby, hidden) in [(false, head), (true, 0)] {
            let choices = entity
                .controllers
                .evaluate(&mut vm, &mut animation, |query| {
                    Some(Value::Number(match query {
                        RenderQuery::Entity(EntityQuery::IsBaby) if baby => 1.0,
                        _ => 0.0,
                    }))
                });
            assert_eq!(tables.hidden_mask(&choices[0]), hidden, "baby {baby}");
        }
    }

    #[test]
    fn layers_count_the_bones_of_a_model_one_time() {
        const TWO_LAYERS: &str = r#"{"minecraft:client_entity": {"description": {"identifier": "test:mob",
            "geometry": {"default": "geometry.mob", "other": "geometry.other"}, "textures": {"default": "mob"},
            "render_controllers": ["controller.render.first", "controller.render.second"]}}}"#;
        const OTHER: &str = r#"{"format_version": "1.12.0", "minecraft:geometry": [{
            "description": {"identifier": "geometry.other", "texture_width": 16, "texture_height": 16},
            "bones": [{"name": "body", "pivot": [0, 0, 0], "cubes": [{"origin": [0, 0, 0], "size": [1, 1, 1], "uv": [0, 0]}]},
                {"name": "a", "pivot": [0, 0, 0]}, {"name": "b", "pivot": [0, 0, 0]}]}]}"#;
        for (first, second, max_bones) in [
            ("Geometry.default", "Geometry.default", 2),
            ("Geometry.other", "Geometry.other", 3),
            ("Geometry.default", "Geometry.other", 5),
            (
                "q.is_baby ? Geometry.other : Geometry.default",
                "Geometry.default",
                5,
            ),
            ("Array.all[q.is_baby]", "Geometry.default", 5),
        ] {
            let controllers = format!(
                r#"{{"render_controllers": {{
                    "controller.render.first": {{"arrays": {{"geometries": {{"Array.all": ["Geometry.default", "Geometry.other"]}}}},
                        "geometry": "{first}", "textures": ["Texture.default"]}},
                    "controller.render.second": {{"geometry": "{second}", "textures": ["Texture.default"]}}}}}}"#
            );
            let pack = EntityPack::load(
                [
                    ("entity/mob.entity.json", TWO_LAYERS),
                    ("models/mob.json", GEOMETRY),
                    ("models/other.json", OTHER),
                    ("render_controllers/mob.json", &controllers),
                ],
                &PropertyDeclarations::default(),
            );
            assert!(pack.diagnostics.is_empty(), "{:?}", pack.diagnostics);
            let library = EntityLibrary::build(&pack.sources(), &[], 1);
            assert_eq!(
                library.definitions[0].max_bones, max_bones,
                "{first} and {second}"
            );
        }
    }
}
