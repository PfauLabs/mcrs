use std::collections::{HashMap, HashSet};

use mcrs_minecraft_entity_animation::{
    ClipLibrary, ControllerLibrary, PropertyDeclarations, PropertyId, Rig,
};
use mcrs_minecraft_entity_geometry::{Diagnostic, Geometry, GeometryFile, resolve_parents};
use mcrs_minecraft_entity_model::BakedGeometry;
use mcrs_minecraft_pack_file::ClientEntityFile;
use mcrs_minecraft_render_controller::{RenderControllerLibrary, RenderControllers};
use mcrs_minecraft_resource_pack::PackFiles;

use crate::climate::CLIMATE_VARIANT;
use crate::entity_diagnostic::{EntityDiagnostic, FileProblem};
use crate::entity_library::DefinitionSource;

const NAMESPACE: &str = "bedrock:";

const FOLDERS: [&str; 5] = [
    "animation_controllers",
    "animations",
    "entity",
    "models",
    "render_controllers",
];

pub const DEATH_FLIP: f32 = 90.0;

pub const SLIM_GEOMETRY: &str = "geometry.humanoid.customSlim";

const REPLACEMENT_GEOMETRIES: [(&str, &str); 1] = [("minecraft:player", SLIM_GEOMETRY)];

fn replacement_geometries(entity: &str) -> impl Iterator<Item = &str> {
    REPLACEMENT_GEOMETRIES
        .into_iter()
        .filter(move |(user, _)| *user == entity)
        .map(|(_, geometry)| geometry)
}

#[derive(Clone, Debug)]
pub struct PackEntity {
    pub resources: ClientEntityFile,
    pub rig: Rig,
    pub controllers: RenderControllers,
    pub geometries: Vec<Option<BakedGeometry>>,
}

impl PackEntity {
    #[must_use]
    pub fn geometry(&self, identifier: &str) -> Option<usize> {
        self.geometries.iter().position(|geometry| {
            geometry
                .as_ref()
                .is_some_and(|geometry| geometry.identifier.eq_ignore_ascii_case(identifier))
        })
    }
}

#[derive(Clone, Debug, Default)]
pub struct EntityPack {
    pub entities: Vec<PackEntity>,
    pub climate: Option<PropertyId>,
    pub diagnostics: Vec<EntityDiagnostic>,
}

impl EntityPack {
    #[must_use]
    pub fn read(files: &PackFiles, properties: &PropertyDeclarations) -> Self {
        let mut texts = Vec::new();
        let mut unreadable = Vec::new();
        for folder in FOLDERS {
            for (identifier, bytes) in files.entries(folder, "json") {
                let Some(name) = identifier.strip_prefix(NAMESPACE) else {
                    continue;
                };
                let path = format!("{folder}/{name}.json");
                match std::str::from_utf8(bytes) {
                    Ok(text) => texts.push((path, text)),
                    Err(error) => unreadable.push(EntityDiagnostic::File {
                        path,
                        problem: FileProblem::NotUtf8(error),
                    }),
                }
            }
        }
        let mut pack = Self::load(
            texts.iter().map(|(path, text)| (path.as_str(), *text)),
            properties,
        );
        pack.diagnostics.extend(unreadable);
        pack
    }

    #[must_use]
    pub fn load<'a>(
        files: impl IntoIterator<Item = (&'a str, &'a str)>,
        properties: &PropertyDeclarations,
    ) -> Self {
        let mut pack = Self {
            climate: properties.id(CLIMATE_VARIANT),
            ..Self::default()
        };
        let mut clips = ClipLibrary::new();
        let mut animation_controllers = ControllerLibrary::new();
        let mut controllers = RenderControllerLibrary::new();
        let mut read = GeometrySources::default();
        let mut entities: Vec<(&str, &str)> = Vec::new();
        for (path, text) in files {
            let added = if path.starts_with("animations/") {
                clips.add_file(text)
            } else if path.starts_with("animation_controllers/") {
                animation_controllers.add_file(text)
            } else if path.starts_with("render_controllers/") {
                controllers.add_file(text)
            } else if path.starts_with("models/") {
                read.add_file(path, text, &mut pack.diagnostics);
                Ok(())
            } else if path.starts_with("entity/") {
                entities.push((path, text));
                Ok(())
            } else {
                Ok(())
            };
            if let Err(error) = added {
                let problem = FileProblem::PackFile(error);
                pack.diagnostics.push(EntityDiagnostic::file(path, problem));
            }
        }
        let mut parsed = Vec::with_capacity(entities.len());
        for (path, text) in entities {
            match ClientEntityFile::parse(text) {
                Ok(resources) => parsed.push((path, resources)),
                Err(error) => {
                    let problem = FileProblem::PackFile(error);
                    pack.diagnostics.push(EntityDiagnostic::file(path, problem));
                }
            }
        }
        let used = parsed.iter().flat_map(|(_, resources)| {
            resources
                .geometries
                .iter()
                .map(|(_, identifier)| identifier.as_str())
                .chain(replacement_geometries(&resources.identifier))
        });
        let geometries = read.bake(used, &mut pack.diagnostics);
        for (path, resources) in parsed {
            let mut diagnostics = Vec::new();
            let mut rig = Rig::compile(
                &resources,
                &clips,
                &animation_controllers,
                properties,
                &mut diagnostics,
            );
            let compiled = RenderControllers::compile(
                &resources,
                &controllers,
                properties,
                &mut rig,
                &mut diagnostics,
            );
            if resources.scripts.scale.iter().skip(1).any(Option::is_some) {
                pack.diagnostics
                    .push(EntityDiagnostic::file(path, FileProblem::AxisScale));
            }
            pack.diagnostics.extend(
                diagnostics
                    .into_iter()
                    .map(|diagnostic| EntityDiagnostic::file(path, FileProblem::Field(diagnostic))),
            );
            let replacements = replacement_geometries(&resources.identifier)
                .map(|identifier| ("replacement", identifier));
            let geometries = resources
                .geometries
                .iter()
                .map(|(short, identifier)| (short.as_str(), identifier.as_str()))
                .chain(replacements)
                .map(|(short, identifier)| {
                    let found = geometries.get(&identifier.to_ascii_lowercase()).cloned();
                    if found.is_none() {
                        let problem = FileProblem::UnknownGeometry {
                            short_name: short.to_owned(),
                            identifier: identifier.to_owned(),
                        };
                        pack.diagnostics.push(EntityDiagnostic::file(path, problem));
                    }
                    found
                })
                .collect();
            pack.entities.push(PackEntity {
                resources,
                rig,
                controllers: compiled,
                geometries,
            });
        }
        pack
    }

    #[must_use]
    pub fn entity(&self, identifier: &str) -> Option<(usize, &PackEntity)> {
        self.entities
            .iter()
            .enumerate()
            .find(|(_, entity)| entity.resources.identifier == identifier)
    }

    #[must_use]
    pub fn sources(&self) -> Vec<DefinitionSource<'_>> {
        self.entities
            .iter()
            .map(|entity| DefinitionSource {
                rig: &entity.rig,
                geometries: &entity.geometries,
                controllers: &entity.controllers,
                death_flip: DEATH_FLIP,
            })
            .collect()
    }
}

struct GeometrySource<'a> {
    path: &'a str,
    geometry: Geometry,
}

#[derive(Default)]
struct GeometrySources<'a> {
    by_identifier: HashMap<String, GeometrySource<'a>>,
}

impl<'a> GeometrySources<'a> {
    fn add_file(&mut self, path: &'a str, text: &str, diagnostics: &mut Vec<EntityDiagnostic>) {
        let file = match text.parse::<GeometryFile>() {
            Ok(file) => file,
            Err(error) => {
                let problem = FileProblem::GeometryFile(error);
                diagnostics.push(EntityDiagnostic::file(path, problem));
                return;
            }
        };
        diagnostics.extend(
            file.diagnostics
                .into_iter()
                .map(|diagnostic| EntityDiagnostic::file(path, FileProblem::Geometry(diagnostic))),
        );
        for geometry in file.geometries {
            let key = geometry.identifier.to_ascii_lowercase();
            let Some(held) = self.by_identifier.get(&key) else {
                self.by_identifier
                    .insert(key, GeometrySource { path, geometry });
                continue;
            };
            diagnostics.push(EntityDiagnostic::DuplicateGeometry {
                geometry: geometry.identifier.clone(),
                used: held.path.max(path).to_owned(),
                ignored: held.path.min(path).to_owned(),
            });
            if held.path <= path {
                self.by_identifier
                    .insert(key, GeometrySource { path, geometry });
            }
        }
    }

    fn bake<'n>(
        mut self,
        used: impl IntoIterator<Item = &'n str>,
        diagnostics: &mut Vec<EntityDiagnostic>,
    ) -> HashMap<String, BakedGeometry> {
        let used: HashSet<String> = used.into_iter().map(str::to_ascii_lowercase).collect();
        let mut read = Vec::new();
        let mut paths = HashMap::new();
        let mut wanted: Vec<String> = used.iter().cloned().collect();
        wanted.sort_unstable();
        while let Some(key) = wanted.pop() {
            let Some(GeometrySource { path, geometry }) = self.by_identifier.remove(&key) else {
                continue;
            };
            if let Some(parent) = &geometry.parent {
                wanted.push(parent.to_ascii_lowercase());
            }
            paths.insert(key, path);
            read.push(geometry);
        }
        let path_of = |identifier: &str| {
            let path = paths.get(&identifier.to_ascii_lowercase());
            path.copied().unwrap_or("geometry")
        };
        let mut rejected = Vec::new();
        let resolved = resolve_parents(read, &mut rejected);
        for diagnostic in rejected {
            let path = match &diagnostic {
                Diagnostic::RejectedGeometry {
                    identifier: Some(identifier),
                    ..
                } => path_of(identifier),
                _ => "geometry",
            };
            let problem = FileProblem::Geometry(diagnostic);
            diagnostics.push(EntityDiagnostic::file(path, problem));
        }
        let mut geometries = HashMap::new();
        for geometry in resolved {
            let key = geometry.identifier.to_ascii_lowercase();
            if !used.contains(&key) {
                continue;
            }
            let path = path_of(&geometry.identifier);
            let mut found = Vec::new();
            match geometry.bake(&mut found) {
                Ok(baked) => {
                    geometries.insert(key, baked);
                }
                Err(error) => {
                    let problem = FileProblem::UnbakedGeometry(error);
                    diagnostics.push(EntityDiagnostic::file(path, problem));
                }
            }
            diagnostics.extend(
                found.into_iter().map(|diagnostic| {
                    EntityDiagnostic::file(path, FileProblem::Geometry(diagnostic))
                }),
            );
        }
        geometries
    }
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_resource_set::resource_set::ResourceSet;

    use super::*;

    const PARENT: &str = r#"{"format_version": "1.8.0", "geometry.parent": {
        "texturewidth": 16, "textureheight": 16,
        "bones": [{"name": "body", "pivot": [0, 0, 0], "cubes": [{"origin": [0, 0, 0], "size": [1, 1, 1], "uv": [0, 0]}]}]}}"#;
    const CHILD: &str = r#"{"format_version": "1.8.0", "geometry.child:geometry.parent": {
        "bones": [{"name": "head", "parent": "body", "pivot": [0, 1, 0], "cubes": [{"origin": [0, 1, 0], "size": [1, 1, 1], "uv": [0, 0]}]}]}}"#;

    #[test]
    fn the_bedrock_files_of_the_resource_set_give_the_four_drawn_entities() {
        let pack = EntityPack::read(
            ResourceSet::corpus().unwrap().files(),
            &crate::climate::host_properties().unwrap(),
        );
        let identifiers: Vec<&str> = pack
            .entities
            .iter()
            .map(|entity| entity.resources.identifier.as_str())
            .collect();
        assert_eq!(
            identifiers,
            [
                "minecraft:frog",
                "minecraft:pig",
                "minecraft:player",
                "minecraft:warden",
            ]
        );
        let diagnostics: Vec<String> = pack.diagnostics.iter().map(ToString::to_string).collect();
        assert_eq!(
            diagnostics,
            [
                "models/mobs.json: `bind_pose_rotation` of bone `cape` is ignored",
                "models/mobs.json: content error: geometry.humanoid.custom is also in models/entity/humanoid.custom.geo.json; models/mobs.json is used",
                "entity/player.entity.json: content error in minecraft:player/animations/base_controller: no clip or controller has this identifier: controller.animation.player.base",
                "entity/player.entity.json: content error in minecraft:player/animations/hudplayer: no clip or controller has this identifier: controller.animation.player.hudplayer",
                "entity/player.entity.json: content error in minecraft:player/animations/fishing_rod: no clip or controller has this identifier: animation.humanoid.fishing_rod",
                "entity/player.entity.json: load warning in minecraft:player/scripts/pre_animation: UnknownQuery `has_head_gear`",
                "entity/player.entity.json: load warning in minecraft:player/scripts/pre_animation: UnknownQuery `get_equipped_item_name`",
                "entity/player.entity.json: load warning in minecraft:player/scripts/pre_animation: UnknownQuery `main_hand_item_use_duration`",
                "entity/player.entity.json: load warning in minecraft:player/scripts/pre_animation: UnknownQuery `main_hand_item_max_duration`",
                "entity/player.entity.json: load warning in minecraft:player/scripts/pre_animation: UnknownQuery `is_riding_any_entity_of_type`",
                "entity/player.entity.json: load warning in minecraft:player/scripts/pre_animation: UnknownQuery `equipped_item_any_tag`",
                "entity/player.entity.json: load warning in minecraft:player/scripts/pre_animation: UnknownQuery `kinetic_weapon_delay`",
                "entity/player.entity.json: load warning in minecraft:player/scripts/pre_animation: UnknownQuery `kinetic_weapon_dismount_duration`",
                "entity/player.entity.json: load warning in minecraft:player/scripts/pre_animation: UnknownQuery `kinetic_weapon_knockback_duration`",
                "entity/player.entity.json: load warning in minecraft:player/scripts/pre_animation: UnknownQuery `kinetic_weapon_damage_duration`",
                "entity/player.entity.json: load warning in minecraft:player/scripts/pre_animation: UnknownQuery `base_swing_duration`",
                "entity/player.entity.json: load warning in controller.animation.player.root/first_person/animations/first_person_swap_item: UnknownQuery `blocking`",
                "entity/player.entity.json: load warning in controller.animation.player.root/third_person/animations/look_at_target: UnknownQuery `is_emoting`",
                "entity/player.entity.json: load warning in controller.animation.player.root/third_person/animations/charging: UnknownQuery `is_charging`",
                "entity/player.entity.json: load warning in controller.animation.player.root/third_person/animations/use_item_progress: UnknownQuery `is_item_name_any`",
                "entity/player.entity.json: load warning in controller.animation.player.crossbow/charge/transitions/default: UnknownQuery `item_remaining_use_duration`",
                "entity/player.entity.json: load warning in controller.animation.player.crossbow/charge/transitions/default: UnknownQuery `item_is_charged`",
                "entity/player.entity.json: load warning in animation.player.first_person.base_pose/bones/leftitem/position/y: UnknownQuery `get_default_bone_pivot`",
                "entity/player.entity.json: load warning in animation.player.first_person.walk/bones/leftarm/position/x: UnknownQuery `walk_distance`",
                "entity/player.entity.json: load warning in animation.player.cape/bones/cape/rotation/x: UnknownQuery `cape_flap_amount`",
                "entity/player.entity.json: load warning in animation.player.cape/bones/cape/position/y: UnknownQuery `get_root_locator_offset`",
                "entity/player.entity.json: load warning in minecraft:player/controller.render.player.first_person_spectator/condition: UnknownQuery `is_spectator`",
                "entity/player.entity.json: unsupported in minecraft:player/controller.render.player.third_person_spectator: the layer is not drawn, because the client does not apply its `color`",
                "entity/player.entity.json: load warning in minecraft:player/controller.render.player.first_person/part_visibility/rightArm: UnknownQuery `get_equipped_item_name`",
                "entity/player.entity.json: load warning in minecraft:player/controller.render.player.first_person/part_visibility/leftArm: UnknownQuery `item_is_charged`",
                "entity/warden.entity.json: content error in minecraft:warden/animations/hurt: no clip or controller has this identifier: animation.warden.hurt",
                "entity/warden.entity.json: content error in minecraft:warden/animations/hurt_controller: no clip or controller has this identifier: controller.animation.warden.hurt",
                "entity/warden.entity.json: load warning in minecraft:warden/scripts/pre_animation: UnknownQuery `heartbeat_phase`",
                "entity/warden.entity.json: unsupported in minecraft:warden/controller.render.warden_bioluminescent_layer: the layer is not drawn, because the client does not apply its `color`",
                "entity/warden.entity.json: unsupported in minecraft:warden/controller.render.warden_spots_1: the layer is not drawn, because the client does not apply its `color`",
                "entity/warden.entity.json: unsupported in minecraft:warden/controller.render.warden_spots_2: the layer is not drawn, because the client does not apply its `color`",
                "entity/warden.entity.json: unsupported in minecraft:warden/controller.render.warden_tendrils: the layer is not drawn, because the client does not apply its `color`",
                "entity/warden.entity.json: unsupported in minecraft:warden/controller.render.warden_heart: the layer is not drawn, because the client does not apply its `color`",
            ]
        );
    }

    #[test]
    fn a_legacy_geometry_resolves_a_parent_of_another_file() {
        let pack = EntityPack::load(
            [
                ("models/child.geo.json", CHILD),
                ("models/parent.geo.json", PARENT),
            ],
            &PropertyDeclarations::default(),
        );
        assert!(pack.diagnostics.is_empty(), "{:?}", pack.diagnostics);
        let mut geometries = GeometrySources::default();
        let mut diagnostics = Vec::new();
        for (path, text) in [("child", CHILD), ("parent", PARENT)] {
            geometries.add_file(path, text, &mut diagnostics);
        }
        let baked = geometries.bake(["geometry.child"], &mut diagnostics);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let child = &baked["geometry.child"];
        let names: Vec<&str> = child.bones.iter().map(|bone| bone.name.as_str()).collect();
        assert_eq!(names, ["body", "head"]);
        assert_eq!(child.bones[1].parent, Some(0));
    }
}
