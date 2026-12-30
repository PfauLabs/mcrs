use std::path::PathBuf;

use bevy_app::{App, AppExit};
use bevy_math::IVec3;
use mcrs_minecraft_dimension_key::dimension_keys::{OVERWORLD, THE_NETHER};
use mcrs_minecraft_dimension_key::dimension_type_keys::OVERWORLD as OVERWORLD_TYPE;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_dimensions::{DimensionTemplate, FirstStart};
use mcrs_minecraft_engine_generation::GeneratorAppExt;
use mcrs_minecraft_engine_server::{DimensionWorldsPlugin, WorldFolder};
use mcrs_minecraft_engine_shared::SavedSpawn;
use mcrs_minecraft_engine_tick::GamePause;
use mcrs_minecraft_resource::{ResourceKey, ResourceLocation, rl};
use mcrs_minecraft_save::{
    RespawnData, WorldGenSettings, read_level_dat, write_world_gen_settings,
};
use mcrs_minecraft_world_preset::FlatSettings;
use mcrs_minecraft_world_preset::chunk_generator::{
    ChunkGenerator, FlatChunkGenerator, GeneratorSettings,
};
use mcrs_minecraft_world_preset::dimension::{DimensionEntry, StructureGeneration};
use mcrs_minecraft_worldgen_column::{ColumnDraft, ColumnGenerator, PlanInputs, UnknownName};
use mcrs_voxel::{BlockStateId, ColumnPos};
use serde::{Deserialize, Serialize};

use crate::dimension::dimension_list::{booted_with, scratch_world};
use crate::host_app;
use crate::support::{dimension_type, preset, test_registries, update_until_open};
use crate::world::persistence::save;
use crate::world::read_only::folder;
use crate::world::world_server::tick_host_until;

#[derive(Serialize, Deserialize)]
struct Pillars {
    stone: Vec<[i32; 2]>,
    failed: Vec<[i32; 2]>,
}

struct PillarsPlan {
    stone: Vec<ColumnPos>,
    failed: Vec<ColumnPos>,
    top: i32,
    block: BlockStateId,
}

impl GeneratorSettings for Pillars {
    const TYPE: ResourceLocation<'static> = rl!("test:pillars");
}

impl ColumnGenerator for Pillars {
    type Plan = PillarsPlan;
    type Error = UnknownName;

    fn plan(&self, inputs: &PlanInputs<'_>) -> Result<PillarsPlan, UnknownName> {
        let columns = |listed: &[[i32; 2]]| {
            let columns = listed.iter().map(|&[x, z]| ColumnPos::new(x, z));
            columns.collect()
        };
        Ok(PillarsPlan {
            stone: columns(&self.stone),
            failed: columns(&self.failed),
            top: i32::try_from(inputs.seed.0).unwrap(),
            block: inputs.block(rl!("minecraft:stone"))?,
        })
    }

    fn column(plan: &PillarsPlan, at: ColumnPos, out: &mut ColumnDraft) {
        let corner = at.min_block(plan.top);
        if plan.stone.contains(&at) {
            out.set_block(corner + IVec3::new(9, 0, 2), plan.block);
            out.set_block(corner + IVec3::new(4, 0, 11), plan.block);
        }
        if plan.failed.contains(&at) {
            out.set_block(corner + IVec3::new(-1, 0, 0), plan.block);
        }
    }
}

fn generated(generator: ChunkGenerator) -> DimensionEntry {
    DimensionEntry {
        dimension_type: dimension_type(OVERWORLD_TYPE),
        generator,
        structures: StructureGeneration::On,
    }
}

fn flat(layers: &str) -> DimensionEntry {
    let settings: FlatSettings =
        serde_json::from_str(&format!("{{\"layers\": {layers}}}")).unwrap();
    generated(ChunkGenerator::Flat(FlatChunkGenerator { settings }))
}

fn pillars(stone: &[[i32; 2]], failed: &[[i32; 2]]) -> ChunkGenerator {
    let settings = Pillars {
        stone: stone.to_vec(),
        failed: failed.to_vec(),
    };
    settings.into_chunk_generator().unwrap()
}

fn of_preset(name: &str, dimension: ResourceKey<'static, Dimension>) -> DimensionEntry {
    preset(name)[&dimension.into()].clone()
}

fn booted(worlds: DimensionWorldsPlugin) -> App {
    booted_with(worlds, |app| {
        app.add_generator::<Pillars>();
    })
}

fn at(pos: [i32; 3]) -> RespawnData {
    RespawnData {
        pos,
        ..RespawnData::default()
    }
}

#[test]
fn a_first_start_searches_the_columns_of_the_square_in_their_order() {
    let cases = [
        (
            "the four layers of the default flat preset",
            of_preset("minecraft:flat", OVERWORLD),
            0,
            [0, -60, 0],
        ),
        (
            "one flat layer of air",
            flat(r#"[{"block": "minecraft:air", "height": 1}]"#),
            0,
            [8, -63, 8],
        ),
        ("no flat layer", flat("[]"), 0, [8, -64, 8]),
        (
            "stone below water",
            flat(
                r#"[{"block": "minecraft:stone", "height": 3},
                    {"block": "minecraft:water", "height": 10}]"#,
            ),
            0,
            [8, -51, 8],
        ),
        (
            "a plugin type that makes only air in the square",
            generated(pillars(&[[6, 0]], &[])),
            0,
            [8, 64, 8],
        ),
        (
            "the nether below its ceiling",
            of_preset("minecraft:normal", THE_NETHER),
            42,
            [0, 66, 0],
        ),
        (
            "an overworld whose start column is all water",
            of_preset("minecraft:normal", OVERWORLD),
            -7_517_531_312_216_179_592,
            [16, 63, 0],
        ),
        (
            "a start column that fails, and two columns of the first ring",
            generated(pillars(&[[1, 1], [1, 0]], &[[0, 0]])),
            90,
            [20, 91, 11],
        ),
        (
            "only the last column of the square",
            generated(pillars(&[[5, -5], [6, 0]], &[])),
            90,
            [84, 91, -69],
        ),
    ];
    for (name, entry, seed, spawn) in cases {
        let world = scratch_world("first-spawn-case");
        let settings = WorldGenSettings {
            seed,
            dimensions: [(OVERWORLD.into(), entry)].into(),
            bonus_chest: false,
            generate_structures: true,
            legacy_custom_options: None,
        };
        write_world_gen_settings(&world, &settings, test_registries()).unwrap();
        let mut app = booted(DimensionWorldsPlugin {
            world: Some(WorldFolder::Save(world.clone())),
            ..Default::default()
        });
        update_until_open(&mut app);
        assert_eq!(app.world().resource::<SavedSpawn>().0, at(spawn), "{name}");
        save(&mut app, AppExit::Success);
        drop(app);
        std::fs::remove_dir_all(world).unwrap();
    }
}

fn searches(app: &mut App) -> bool {
    matches!(
        app.world().get_resource::<FirstStart>(),
        Some(FirstStart::Choosing { spawn: None, .. })
    )
}

#[test]
fn a_stop_during_the_search_leaves_a_folder_that_chooses_the_same_spawn() {
    let world = scratch_world("first-spawn");
    let started = |seed| {
        let template = DimensionTemplate::from_generator(pillars(&[[5, -5]], &[]));
        booted(DimensionWorldsPlugin {
            world: Some(WorldFolder::Save(world.clone())),
            seed,
            dimensions: Some([(OVERWORLD.into(), template)].into()),
            ..Default::default()
        })
    };

    let mut stopped = started(90);
    tick_host_until(&mut stopped, "the search", searches);
    host_app::tick(&mut stopped);
    assert!(searches(&mut stopped));
    let label = host_app::label_of(&stopped, "minecraft:overworld");
    let pause = host_app::world(&mut stopped, label).resource::<GamePause>();
    assert_eq!(*pause, GamePause::Paused);
    save(&mut stopped, AppExit::Success);
    drop(stopped);
    let files: Vec<PathBuf> = folder(&world)
        .into_iter()
        .filter(|(_, (bytes, _))| bytes.is_some())
        .map(|(path, _)| path.strip_prefix(&world).unwrap().to_owned())
        .collect();
    assert_eq!(
        files,
        [
            PathBuf::from("data/minecraft/world_gen_settings.dat"),
            PathBuf::from("session.lock"),
        ]
    );

    let mut next = started(100);
    update_until_open(&mut next);
    save(&mut next, AppExit::Success);
    drop(next);
    let level = read_level_dat(&world).unwrap();
    assert!(level.initialized);
    assert_eq!(level.spawn, at([84, 91, -69]));
    std::fs::remove_dir_all(world).unwrap();
}
