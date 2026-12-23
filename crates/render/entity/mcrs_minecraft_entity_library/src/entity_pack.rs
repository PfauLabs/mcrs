use std::collections::HashMap;

use mcrs_minecraft_entity_animation::{ClipLibrary, ControllerLibrary, PropertyDeclarations, Rig};
use mcrs_minecraft_entity_geometry::{Diagnostic, Geometry, GeometryFile, resolve_parents};
use mcrs_minecraft_entity_model::BakedGeometry;
use mcrs_minecraft_pack_file::ClientEntityFile;
use mcrs_minecraft_render_controller::{RenderControllerLibrary, RenderControllers};
use mcrs_minecraft_resource_pack::PackFiles;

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

#[derive(Clone, Debug)]
pub struct PackEntity {
    pub resources: ClientEntityFile,
    pub rig: Rig,
    pub controllers: RenderControllers,
    pub geometries: Vec<Option<BakedGeometry>>,
}

#[derive(Clone, Debug, Default)]
pub struct EntityPack {
    pub entities: Vec<PackEntity>,
    pub diagnostics: Vec<String>,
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
                    Err(error) => unreadable.push(format!("{path}: {error}")),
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
        let mut pack = Self::default();
        let mut clips = ClipLibrary::new();
        let mut animation_controllers = ControllerLibrary::new();
        let mut controllers = RenderControllerLibrary::new();
        let mut read: Vec<Geometry> = Vec::new();
        let mut geometry_paths: HashMap<String, &str> = HashMap::new();
        let mut entities: Vec<(&str, &str)> = Vec::new();
        for (path, text) in files {
            if path.starts_with("animations/") {
                if let Err(error) = clips.add_file(text) {
                    pack.diagnostics.push(format!("{path}: {error}"));
                }
            } else if path.starts_with("animation_controllers/") {
                if let Err(error) = animation_controllers.add_file(text) {
                    pack.diagnostics.push(format!("{path}: {error}"));
                }
            } else if path.starts_with("render_controllers/") {
                if let Err(error) = controllers.add_file(text) {
                    pack.diagnostics.push(format!("{path}: {error}"));
                }
            } else if path.starts_with("models/") {
                read_geometry_file(
                    path,
                    text,
                    &mut read,
                    &mut geometry_paths,
                    &mut pack.diagnostics,
                );
            } else if path.starts_with("entity/") {
                entities.push((path, text));
            }
        }
        let geometries = bake_geometries(read, &geometry_paths, &mut pack.diagnostics);
        for (path, text) in entities {
            let resources = match ClientEntityFile::parse(text) {
                Ok(resources) => resources,
                Err(error) => {
                    pack.diagnostics.push(format!("{path}: {error}"));
                    continue;
                }
            };
            let mut diagnostics = Vec::new();
            let rig = Rig::compile(
                &resources,
                &clips,
                &animation_controllers,
                properties,
                &mut diagnostics,
            );
            let compiled =
                RenderControllers::compile(&resources, &controllers, properties, &mut diagnostics);
            pack.diagnostics.extend(
                diagnostics
                    .iter()
                    .map(|diagnostic| format!("{path}: {diagnostic}")),
            );
            let geometries = resources
                .geometries
                .iter()
                .map(|(short, identifier)| {
                    let found = geometries.get(identifier).cloned();
                    if found.is_none() {
                        pack.diagnostics.push(format!(
                            "{path}: geometry {short} names no geometry {identifier}"
                        ));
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

fn read_geometry_file<'a>(
    path: &'a str,
    text: &str,
    geometries: &mut Vec<Geometry>,
    paths: &mut HashMap<String, &'a str>,
    diagnostics: &mut Vec<String>,
) {
    let file = match text.parse::<GeometryFile>() {
        Ok(file) => file,
        Err(error) => {
            diagnostics.push(format!("{path}: {error}"));
            return;
        }
    };
    diagnostics.extend(
        file.diagnostics
            .iter()
            .map(|diagnostic| format!("{path}: {diagnostic}")),
    );
    for geometry in file.geometries {
        paths.insert(geometry.identifier.clone(), path);
        geometries.push(geometry);
    }
}

fn bake_geometries(
    read: Vec<Geometry>,
    paths: &HashMap<String, &str>,
    diagnostics: &mut Vec<String>,
) -> HashMap<String, BakedGeometry> {
    let path_of = |identifier: &str| paths.get(identifier).copied().unwrap_or("geometry");
    let mut rejected = Vec::new();
    let resolved = resolve_parents(read, &mut rejected);
    for diagnostic in &rejected {
        let path = match diagnostic {
            Diagnostic::RejectedGeometry {
                identifier: Some(identifier),
                ..
            } => path_of(identifier),
            _ => "geometry",
        };
        diagnostics.push(format!("{path}: {diagnostic}"));
    }
    let mut geometries = HashMap::new();
    for geometry in resolved {
        let path = path_of(&geometry.identifier);
        let mut found = Vec::new();
        match geometry.bake(&mut found) {
            Ok(baked) => {
                geometries.insert(baked.identifier.clone(), baked);
            }
            Err(error) => diagnostics.push(format!("{path}: {error}")),
        }
        diagnostics.extend(
            found
                .iter()
                .map(|diagnostic| format!("{path}: {diagnostic}")),
        );
    }
    geometries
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
    fn the_bedrock_files_of_the_resource_set_give_three_entities() {
        let pack = EntityPack::read(
            ResourceSet::corpus().unwrap().files(),
            &PropertyDeclarations::default(),
        );
        let identifiers: Vec<&str> = pack
            .entities
            .iter()
            .map(|entity| entity.resources.identifier.as_str())
            .collect();
        assert_eq!(
            identifiers,
            ["minecraft:frog", "minecraft:pig", "minecraft:player"]
        );
        assert_eq!(
            pack.diagnostics,
            [
                "models/mobs.json: `bind_pose_rotation` of bone `cape` is ignored",
                "models/mobs.json: geometry.humanoid.armor1 is rejected: the parent geometry `geometry.zombie` does not exist",
                "models/mobs.json: geometry.humanoid.armor.helmet is rejected: the parent geometry `geometry.zombie` does not exist",
                "models/mobs.json: geometry.humanoid.armor.chestplate is rejected: the parent geometry `geometry.zombie` does not exist",
                "models/mobs.json: geometry.humanoid.armor.leggings is rejected: the parent geometry `geometry.zombie` does not exist",
                "models/mobs.json: geometry.humanoid.armor.boots is rejected: the parent geometry `geometry.zombie` does not exist",
                "models/mobs.json: geometry.humanoid.armor2 is rejected: the parent geometry `geometry.zombie` does not exist",
                "models/mobs.json: geometry.humanoid.custom has no texture size; 16 × 16 is used",
                "models/mobs.json: geometry.humanoid has no texture size; 16 × 16 is used",
                "models/mobs.json: geometry.humanoid.custom has no texture size; 16 × 16 is used",
                "models/mobs.json: geometry.humanoid.customSlim has no texture size; 16 × 16 is used",
                "models/mobs.json: geometry.quadruped has no texture size; 16 × 16 is used",
                "entity/frog.entity.json: load warning in controller.animation.frog.general/on_land/transitions/jumping: UnknownQuery `is_jump_goal_jumping`",
                "entity/frog.entity.json: load warning in controller.animation.frog.croaking/default/transitions/croaking: UnknownQuery `is_croaking`",
                "entity/frog.entity.json: load warning in controller.animation.frog.croaking/croaking/transitions/default: UnknownQuery `is_eating_mob`",
                "entity/frog.entity.json: load warning in minecraft:frog/controller.render.frog/part_visibility/croaking_body: UnknownQuery `is_eating_mob`",
                "entity/pig.entity.json: load warning in minecraft:pig/scripts/pre_animation: UnknownQuery `property('minecraft:climate_variant')`",
                "entity/player.entity.json: content error in minecraft:player/animations/base_controller: no clip or controller has this identifier: controller.animation.player.base",
                "entity/player.entity.json: content error in minecraft:player/animations/hudplayer: no clip or controller has this identifier: controller.animation.player.hudplayer",
                "entity/player.entity.json: content error in minecraft:player/animations/fishing_rod: no clip or controller has this identifier: animation.humanoid.fishing_rod",
                "entity/player.entity.json: load warning in minecraft:player/scripts/pre_animation: UnknownQuery `has_head_gear`",
                "entity/player.entity.json: load warning in minecraft:player/scripts/pre_animation: UnknownQuery `position_delta`",
                "entity/player.entity.json: load warning in minecraft:player/scripts/pre_animation: UnknownQuery `get_equipped_item_name`",
                "entity/player.entity.json: load warning in minecraft:player/scripts/pre_animation: UnknownQuery `main_hand_item_use_duration`",
                "entity/player.entity.json: load warning in minecraft:player/scripts/pre_animation: UnknownQuery `main_hand_item_max_duration`",
                "entity/player.entity.json: load warning in minecraft:player/scripts/pre_animation: UnknownQuery `is_riding_any_entity_of_type`",
                "entity/player.entity.json: load warning in minecraft:player/scripts/pre_animation: UnknownQuery `equipped_item_any_tag`",
                "entity/player.entity.json: load warning in minecraft:player/scripts/pre_animation: UnknownQuery `is_gliding`",
                "entity/player.entity.json: load warning in minecraft:player/scripts/pre_animation: UnknownQuery `is_crawling`",
                "entity/player.entity.json: load warning in minecraft:player/scripts/pre_animation: UnknownQuery `kinetic_weapon_delay`",
                "entity/player.entity.json: load warning in minecraft:player/scripts/pre_animation: UnknownQuery `kinetic_weapon_dismount_duration`",
                "entity/player.entity.json: load warning in minecraft:player/scripts/pre_animation: UnknownQuery `kinetic_weapon_knockback_duration`",
                "entity/player.entity.json: load warning in minecraft:player/scripts/pre_animation: UnknownQuery `kinetic_weapon_damage_duration`",
                "entity/player.entity.json: load warning in minecraft:player/scripts/pre_animation: UnknownQuery `base_swing_duration`",
                "entity/player.entity.json: load warning in controller.animation.player.root/first_person/animations/first_person_swap_item: UnknownQuery `blocking`",
                "entity/player.entity.json: load warning in controller.animation.player.root/third_person/animations/look_at_target: UnknownQuery `is_sleeping`",
                "entity/player.entity.json: load warning in controller.animation.player.root/third_person/animations/look_at_target: UnknownQuery `is_emoting`",
                "entity/player.entity.json: load warning in controller.animation.player.root/third_person/animations/charging: UnknownQuery `is_charging`",
                "entity/player.entity.json: load warning in controller.animation.player.root/third_person/animations/use_item_progress: UnknownQuery `is_item_name_any`",
                "entity/player.entity.json: load warning in controller.animation.player.crossbow/charge/transitions/default: UnknownQuery `item_remaining_use_duration`",
                "entity/player.entity.json: load warning in controller.animation.player.crossbow/charge/transitions/default: UnknownQuery `item_is_charged`",
                "entity/player.entity.json: load warning in animation.player.first_person.base_pose/bones/leftitem/position/y: UnknownQuery `get_default_bone_pivot`",
                "entity/player.entity.json: load warning in animation.player.first_person.walk/bones/leftarm/position/x: UnknownQuery `walk_distance`",
                "entity/player.entity.json: load warning in animation.player.cape/bones/cape/rotation/x: UnknownQuery `cape_flap_amount`",
                "entity/player.entity.json: load warning in animation.player.cape/bones/cape/position/y: UnknownQuery `get_root_locator_offset`",
                "entity/player.entity.json: load warning in animation.player.sleeping/bones/root/rotation/y: UnknownQuery `sleep_rotation`",
                "entity/player.entity.json: load warning in minecraft:player/controller.render.player.first_person_spectator/condition: UnknownQuery `is_spectator`",
                "entity/player.entity.json: load warning in minecraft:player/controller.render.player.first_person/part_visibility/rightArm: UnknownQuery `get_equipped_item_name`",
                "entity/player.entity.json: load warning in minecraft:player/controller.render.player.first_person/part_visibility/leftArm: UnknownQuery `item_is_charged`",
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
        let mut geometries = Vec::new();
        let mut paths = HashMap::new();
        let mut diagnostics = Vec::new();
        for (path, text) in [("child", CHILD), ("parent", PARENT)] {
            read_geometry_file(path, text, &mut geometries, &mut paths, &mut diagnostics);
        }
        let baked = bake_geometries(geometries, &paths, &mut diagnostics);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let child = &baked["geometry.child"];
        let names: Vec<&str> = child.bones.iter().map(|bone| bone.name.as_str()).collect();
        assert_eq!(names, ["body", "head"]);
        assert_eq!(child.bones[1].parent, Some(0));
    }
}
