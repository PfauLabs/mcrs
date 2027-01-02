use std::path::PathBuf;
use std::sync::LazyLock;

use bevy_app::{App, AppExit};
use bevy_math::{DVec3, IVec3};
use mcrs_minecraft_datapack::VANILLA_PACK;
use mcrs_minecraft_dev_machine::workspace_root;
use mcrs_minecraft_dimension_job_fixtures::{DimensionJobs, JobPoint};
use mcrs_minecraft_dimension_key::dimension_keys::{OVERWORLD, THE_NETHER};
use mcrs_minecraft_dimension_key::dimension_type_keys::OVERWORLD as OVERWORLD_TYPE;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_dimensions::{DimensionTemplate, FirstStart};
use mcrs_minecraft_engine_generation::GeneratorAppExt;
use mcrs_minecraft_engine_server::{DimensionWorldsPlugin, WorldFolder};
use mcrs_minecraft_engine_shared::{GameProfile, SavedSpawn};
use mcrs_minecraft_engine_tick::GamePause;
use mcrs_minecraft_loot_table_bake::add_loot_tables;
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_profile::ProfileProperties;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_registry_fixtures::test_registries_with;
use mcrs_minecraft_registry_load::{RegistryAdditions, insert_entry};
use mcrs_minecraft_resource::{ResourceKey, ResourceLocation, ResourceLocationBuf, rl};
use mcrs_minecraft_resource_id::Resolver;
use mcrs_minecraft_save::{
    RespawnData, WorldGenSettings, read_level_dat, write_world_gen_settings,
};
use mcrs_minecraft_world_preset::FlatSettings;
use mcrs_minecraft_world_preset::chunk_generator::{
    ChunkGenerator, FlatChunkGenerator, GeneratorSettings,
};
use mcrs_minecraft_world_preset::dimension::{DimensionEntry, StructureGeneration};
use mcrs_minecraft_world_preset::world_preset::WorldPreset;
use mcrs_minecraft_worldgen_builtin::vanilla_noise_settings;
use mcrs_minecraft_worldgen_column::{ColumnDraft, ColumnGenerator, PlanInputs, UnknownName};
use mcrs_minecraft_worldgen_density_function::{NoiseGeneratorSettings, SpawnTargetPoint};
use mcrs_voxel::{BlockStateId, ColumnPos};
use serde::{Deserialize, Serialize};

use crate::dimension::dimension_list::{booted_with, scratch_world};
use crate::host_app::{self, player_of};
use crate::support::{dimension_type, preset, test_registries, update_until_open};
use crate::world::persistence::save;
use crate::world::read_only::{self, folder};
use crate::world::world_server::{in_dimension, tick_host_until};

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
        DimensionJobs::add_to(app, OVERWORLD.into());
        app.add_generator::<Pillars>();
        add_spawn_targets(&mut app.world_mut().get_resource_or_init::<RegistryAdditions>());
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
    let expected = cases
        .each_ref()
        .map(|&(name, _, _, spawn)| (name, at(spawn)));
    let chosen = std::thread::scope(|scope| {
        cases
            .map(|(name, entry, seed, _)| {
                scope.spawn(move || {
                    let chosen = first_start(entry, seed, test_registries(), saved_spawn);
                    (name, chosen)
                })
            })
            .map(|case| case.join().unwrap())
    });
    assert_eq!(chosen, expected);
}

#[test]
fn a_join_in_a_world_with_a_ceiling_lands_below_the_roof() {
    let nether = of_preset("minecraft:normal", THE_NETHER);
    let joined = first_start(nether, 1, test_registries(), |app| {
        let label = host_app::label_of(app, "minecraft:overworld");
        let profile = GameProfile {
            id: Uuid::new_v4(),
            username: "Roofer".into(),
            properties: ProfileProperties::default(),
        };
        let joined = read_only::join(app, label, &profile);
        in_dimension(app, label, JobPoint::TickEnd, move |world| {
            let player = player_of(world, joined.session).unwrap();
            world.get::<Transform>(player).unwrap().translation
        })
    });
    assert_eq!(joined, DVec3::new(23.5, 38.0, 0.5));
}

fn saved_spawn(app: &mut App) -> RespawnData {
    app.world().resource::<SavedSpawn>().0.clone()
}

fn first_start<T>(
    entry: DimensionEntry,
    seed: i64,
    registries: &Registries,
    read: impl FnOnce(&mut App) -> T,
) -> T {
    let world = scratch_world("first-spawn-case");
    let settings = WorldGenSettings {
        seed,
        dimensions: [(OVERWORLD.into(), entry)].into(),
        bonus_chest: false,
        generate_structures: true,
        legacy_custom_options: None,
    };
    write_world_gen_settings(&world, &settings, registries).unwrap();
    let mut app = booted(DimensionWorldsPlugin {
        world: Some(WorldFolder::Save(world.clone())),
        ..Default::default()
    });
    update_until_open(&mut app);
    let chosen = read(&mut app);
    save(&mut app, AppExit::Success);
    drop(app);
    std::fs::remove_dir_all(world).unwrap();
    chosen
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct NoiseWorld {
    world_preset: ResourceLocationBuf,
    seed: i64,
    spawn_target: Option<Vec<SpawnTargetPoint>>,
    spawn: [i32; 3],
    compare: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct Fixture {
    spawns: Vec<NoiseWorld>,
}

static NOISE_WORLDS: LazyLock<Vec<NoiseWorld>> = LazyLock::new(|| {
    let path = workspace_root()
        .expect("the test runs inside the workspace")
        .join("docs/spec/fixtures/persistence/first-spawn.json");
    let fixture: Fixture = serde_json::from_slice(&std::fs::read(path).expect("the fixture"))
        .expect("the fixture parses");
    fixture.spawns
});

static WITH_SPAWN_TARGETS: LazyLock<Registries> = LazyLock::new(|| {
    test_registries_with(|additions| {
        add_loot_tables(additions);
        add_spawn_targets(additions);
    })
});

fn target_name(index: usize) -> ResourceLocationBuf {
    ResourceLocationBuf::read(&format!("test:spawn_target_{index}")).unwrap()
}

fn add_spawn_targets(additions: &mut RegistryAdditions) {
    let vanilla = vanilla_noise_settings();
    let overworld = &vanilla[&ResourceLocationBuf::read("minecraft:overworld").unwrap()];
    for (index, case) in NOISE_WORLDS.iter().enumerate() {
        let Some(spawn_target) = &case.spawn_target else {
            continue;
        };
        let mut settings = overworld.clone();
        settings.spawn_target.clone_from(spawn_target);
        insert_entry::<NoiseGeneratorSettings>(
            &mut additions.files,
            VANILLA_PACK,
            &target_name(index),
            settings,
        );
    }
}

fn searched(index: usize, case: &NoiseWorld) -> NoiseWorld {
    let registries = &*WITH_SPAWN_TARGETS;
    let presets = registries.registry::<WorldPreset>().unwrap();
    let preset = presets.by_name(&case.world_preset).unwrap();
    let mut entry = presets.get(preset).unwrap().dimensions[&OVERWORLD.into()].clone();
    if case.spawn_target.is_some() {
        let ChunkGenerator::Noise(noise) = &mut entry.generator else {
            panic!("a case with climate targets uses a noise generator");
        };
        noise.settings =
            Resolver::id(registries, &target_name(index).as_str().parse().unwrap()).unwrap();
    }
    let mut spawn = first_start(entry, case.seed, registries, saved_spawn).pos;
    if let Some(named) = &case.compare {
        for (axis, name) in ["x", "y", "z"].into_iter().enumerate() {
            if !named.iter().any(|compared| compared == name) {
                spawn[axis] = case.spawn[axis];
            }
        }
    }
    NoiseWorld {
        spawn,
        ..case.clone()
    }
}

fn in_default_tier(case: &NoiseWorld) -> bool {
    let preset = case.world_preset.path();
    match &case.spawn_target {
        None => matches!(
            (preset, case.seed),
            ("normal", -7_517_531_312_216_179_592 | 1 | 6 | 42) | ("large_biomes", 1)
        ),
        Some(targets) => matches!(
            (targets.len(), case.seed),
            (0, -7_517_531_312_216_179_592) | (1, 3)
        ),
    }
}

fn assert_noise_worlds_choose_the_fixture_spawn(default_tier: bool) {
    let cases: Vec<_> = NOISE_WORLDS
        .iter()
        .enumerate()
        .filter(|(_, case)| in_default_tier(case) == default_tier)
        .collect();
    let expected: Vec<_> = cases.iter().map(|&(_, case)| case.clone()).collect();
    assert!(!expected.is_empty());
    let found: Vec<_> = std::thread::scope(|scope| {
        let running: Vec<_> = cases
            .into_iter()
            .map(|(index, case)| scope.spawn(move || searched(index, case)))
            .collect();
        running
            .into_iter()
            .map(|case| case.join().unwrap())
            .collect()
    });
    assert_eq!(found, expected);
}

#[test]
fn a_first_start_of_a_noise_world_chooses_the_spawn_of_the_fixture() {
    assert_noise_worlds_choose_the_fixture_spawn(true);
}

mod exhaustive {
    #[test]
    fn each_other_noise_world_chooses_the_spawn_of_the_fixture() {
        super::assert_noise_worlds_choose_the_fixture_spawn(false);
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
    let label = host_app::label_of(&stopped, "minecraft:overworld");
    let pause = host_app::send_job(&stopped, label, JobPoint::TickEnd, |world| {
        *world.resource::<GamePause>()
    });
    host_app::tick(&mut stopped);
    assert!(searches(&mut stopped));
    assert_eq!(pause.take(), Some(GamePause::Paused));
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
