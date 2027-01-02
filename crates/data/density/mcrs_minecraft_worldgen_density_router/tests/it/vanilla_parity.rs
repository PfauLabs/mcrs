use bytes::Buf;
use glam::IVec3;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_fixtures::{FixtureFile, fixture};
use mcrs_minecraft_noise::proto::NoiseParam;
use mcrs_minecraft_noise::sample_grid::GridStep;
use mcrs_minecraft_noise::sample_grid::SampleGrid;
use mcrs_minecraft_resource::{ResourceLocationBuf, rl};
use mcrs_minecraft_worldgen_density::FAST_PROFILE;
use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_minecraft_worldgen_density_function::DensityFunctionHolder;
use mcrs_minecraft_worldgen_density_function::{FINAL_DENSITY, NoiseGeneratorSettings};
use mcrs_minecraft_worldgen_density_router::{
    NoiseRouter, RouterBlocks, RouterBuild, RouterBuilder,
};
use mcrs_minecraft_worldgen_fixtures as corpus;
use std::cmp::Ordering;
use std::collections::BTreeMap;

const ROOT_NAMES: [&str; 8] = [
    "temperature",
    "vegetation",
    "continents",
    "erosion",
    "depth",
    "ridges",
    "chunk_surface_level",
    "final_density",
];

const MAGIC: &[u8; 8] = b"MCDFORCL";
const DIVERGENCE_BUDGET: Option<f32> = if FAST_PROFILE { Some(1.0e-5) } else { None };

struct DumpVolume {
    name: String,
    size: [i32; 3],
    min: [i32; 3],
    step: [i32; 3],
    values: Vec<f32>,
}

struct Dump {
    seed: i64,
    volumes: Vec<DumpVolume>,
}

fn string(r: &mut &[u8]) -> String {
    let len = r.get_u32_le() as usize;
    let text = String::from_utf8(r[..len].to_vec()).unwrap();
    r.advance(len);
    text
}

fn read_dump(name: &str, data: &[u8]) -> Dump {
    let mut r = data;
    let _settings_id = string(&mut r);
    let seed = r.get_i64_le();
    let _chunk_x = r.get_i32_le();
    let _chunk_z = r.get_i32_le();
    let volume_count = r.get_u32_le() as usize;
    let volumes = (0..volume_count)
        .map(|_| {
            let name = string(&mut r);
            let size = [r.get_i32_le(), r.get_i32_le(), r.get_i32_le()];
            let min = [r.get_i32_le(), r.get_i32_le(), r.get_i32_le()];
            let step = [r.get_i32_le(), r.get_i32_le(), r.get_i32_le()];
            let value_count = r.get_u32_le() as usize;
            let values = (0..value_count).map(|_| r.get_f32_le()).collect();
            DumpVolume {
                name,
                size,
                min,
                step,
                values,
            }
        })
        .collect();
    assert!(r.is_empty(), "trailing bytes in {name}");
    Dump { seed, volumes }
}

fn lattice_dumps() -> Vec<FixtureFile> {
    fixture("density")
        .files()
        .into_iter()
        .filter(|file| !file.name().contains("dense"))
        .collect()
}

fn dense_dump() -> Dump {
    let file = fixture("density").file("overworld_s42_c0_0_dense.bin");
    read_dump(file.name(), &file.dump(MAGIC))
}

pub(crate) fn overworld_router(seed: u64) -> NoiseRouter {
    dimension_router(
        &rl!("minecraft:overworld").to_buf(),
        seed,
        RouterBuild::default(),
    )
}

pub(crate) fn dimension_router(
    settings: &ResourceLocationBuf,
    seed: u64,
    build: RouterBuild,
) -> NoiseRouter {
    let settings: NoiseGeneratorSettings = corpus::read("noise_settings", settings);
    let registry: BTreeMap<ResourceLocationBuf, DensityFunctionHolder> =
        corpus::registry("density_function");
    let noises: BTreeMap<ResourceLocationBuf, NoiseParam> = corpus::registry("noise");
    RouterBuilder::new(&settings, &registry, &noises, seed, build)
        .and_then(|builder| {
            builder.build(RouterBlocks {
                default_block: VoxelId(1),
                default_fluid: VoxelId(2),
                water: VoxelId(2),
                lava: VoxelId(3),
            })
        })
        .expect("the noise router builds")
        .router
}

fn fill(router: &NoiseRouter, root: usize, v: &DumpVolume) -> Vec<f32> {
    let volume = SampleGrid::new(
        IVec3::from_array(v.size),
        IVec3::from_array(v.min),
        GridStep::of(IVec3::from_array(v.step)).unwrap(),
    );
    let mut out = vec![f32::NAN; volume.len()];
    let mut ws = Workspace::new();
    router.fill_roots(&mut ws, &volume, &[root], &mut out);
    out
}

#[derive(Default)]
struct Diff {
    checked: usize,
    mismatched: usize,
    worst: f32,
    example: Option<(usize, f32, f32)>,
}

fn assert_supported_roots_match_the_vanilla_oracle(dumps: &[FixtureFile]) {
    let mut report: BTreeMap<String, Diff> = BTreeMap::new();
    let mut seen_names: Vec<String> = Vec::new();

    for file in dumps {
        let dump = read_dump(file.name(), &file.dump(MAGIC));
        let router = overworld_router(dump.seed as u64);

        for v in &dump.volumes {
            if !seen_names.contains(&v.name) {
                seen_names.push(v.name.clone());
            }
            let Some(root) = ROOT_NAMES.iter().position(|n| *n == v.name) else {
                continue;
            };
            let ours = fill(&router, root, v);
            assert_eq!(ours.len(), v.values.len(), "{} size", v.name);
            let slot = report.entry(v.name.clone()).or_default();
            for (i, (&got, &want)) in ours.iter().zip(&v.values).enumerate() {
                slot.checked += 1;
                if got.to_bits() != want.to_bits() {
                    let d = (got - want).abs();
                    if d.partial_cmp(&slot.worst).is_none_or(Ordering::is_gt) {
                        slot.worst = d;
                        slot.example = Some((i, got, want));
                    }
                    slot.mismatched += 1;
                }
            }
        }
    }

    let mut lines = Vec::new();
    lines.push(format!("dump volume names: {seen_names:?}"));
    let mut bad = false;
    for (name, d) in &report {
        lines.push(format!(
            "{name}: {}/{} mismatched, worst abs diff {:e}{}",
            d.mismatched,
            d.checked,
            d.worst,
            match d.example {
                Some((i, got, want)) => format!(" (index {i}: got {got:e}, want {want:e})"),
                None => String::new(),
            }
        ));
        let within = match DIVERGENCE_BUDGET {
            None => d.mismatched == 0,
            Some(budget) => d.worst <= budget,
        };
        if !within {
            bad = true;
        }
    }
    println!("{}", lines.join("\n"));
    assert!(
        !report.is_empty(),
        "no root was compared\n{}",
        lines.join("\n")
    );
    assert!(!bad, "{}", lines.join("\n"));
}

#[test]
fn supported_roots_match_the_vanilla_oracle_at_the_origin() {
    assert_supported_roots_match_the_vanilla_oracle(&[
        fixture("density").file("overworld_s42_c0_0.bin")
    ]);
}

mod exhaustive {
    use super::*;

    #[test]
    fn supported_roots_match_the_vanilla_oracle() {
        assert_supported_roots_match_the_vanilla_oracle(&lattice_dumps());
    }

    #[test]
    fn final_density_matches_the_dense_oracle() {
        let dump = dense_dump();
        let router = overworld_router(dump.seed as u64);

        let v = dump
            .volumes
            .iter()
            .find(|v| v.name == "final_density")
            .expect("dense dump holds final_density");

        let ours = fill(&router, FINAL_DENSITY, v);
        let mut mismatched = 0usize;
        let mut worst = 0.0f32;
        let mut example = None;
        for (i, (&got, &want)) in ours.iter().zip(&v.values).enumerate() {
            if got.to_bits() != want.to_bits() {
                mismatched += 1;
                let d = (got - want).abs();
                if d.partial_cmp(&worst).is_none_or(Ordering::is_gt) {
                    worst = d;
                    example = Some((i, got, want));
                }
            }
        }
        println!(
            "final_density dense: {mismatched}/{} mismatched, worst abs diff {worst:e}",
            v.values.len()
        );
        let within = match DIVERGENCE_BUDGET {
            None => mismatched == 0,
            Some(budget) => worst <= budget,
        };
        assert!(
            within,
            "{mismatched}/{} mismatched, worst {worst:e} {example:?}",
            v.values.len()
        );
    }
}
