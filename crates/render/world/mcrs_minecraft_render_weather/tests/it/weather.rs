use std::path::Path;

use glam::{DVec3, IVec3};
use mcrs_minecraft_chunk::PalettedContainer;
use mcrs_minecraft_client_column::{Column, Section};
use mcrs_minecraft_registry_fixtures::blocks;
use mcrs_minecraft_render_fixtures::{ShaderPackage, ShaderSources};
use mcrs_minecraft_render_weather::{
    BiomeClimate, BiomeClimateTable, LightningState, PrecipitationKind, RAIN_TEXTURE, Roofs,
    SNOW_TEXTURE, UNDERWATER_TEXTURE, build_lightning_vertices, build_precipitation_mesh,
};
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos, LocalPos};
use naga::back::glsl;
use naga::valid::{Capabilities, ValidationFlags, Validator};
use wesl::CompileOptions;
use wesl::syntax::{ModulePath, PathOrigin};

#[test]
fn biome_precipitation_switches_rain_to_snow_above_lapse_height() {
    let mountain = BiomeClimate {
        has_precipitation: true,
        base_temperature: 0.2,
    };
    assert_eq!(mountain.precipitation_at(64), PrecipitationKind::Rain);
    assert_eq!(mountain.precipitation_at(80), PrecipitationKind::Rain);
    assert!(
        (mountain.temperature_at(120) - 0.15).abs() < 1e-6,
        "at y=120 lapse is 40 * 0.05 / 40 = 0.05"
    );
    assert_eq!(mountain.precipitation_at(120), PrecipitationKind::Rain);
    assert_eq!(mountain.precipitation_at(121), PrecipitationKind::Snow);
    assert_eq!(mountain.precipitation_at(160), PrecipitationKind::Snow);

    let desert = BiomeClimate {
        has_precipitation: false,
        base_temperature: 2.0,
    };
    assert_eq!(desert.precipitation_at(64), PrecipitationKind::None);
    assert_eq!(desert.precipitation_at(300), PrecipitationKind::None);

    let snowy_plains = BiomeClimate {
        has_precipitation: true,
        base_temperature: 0.0,
    };
    assert_eq!(snowy_plains.precipitation_at(64), PrecipitationKind::Snow);

    let table = BiomeClimateTable::from_entries(vec![mountain, desert, snowy_plains]);
    assert_eq!(
        table.precipitation_at(Some(0), 80, true),
        PrecipitationKind::Rain
    );
    assert_eq!(
        table.precipitation_at(Some(0), 121, true),
        PrecipitationKind::Snow
    );
    assert_eq!(
        table.precipitation_at(Some(1), 80, true),
        PrecipitationKind::None
    );
    assert_eq!(
        table.precipitation_at(Some(0), 80, false),
        PrecipitationKind::None
    );
}

#[test]
fn roof_cache_stops_rain_under_solid_or_glass_block() {
    let blocks = blocks();
    let stone = blocks.default_state("minecraft:stone").unwrap();
    let glass = blocks.default_state("minecraft:glass").unwrap();
    let grass = blocks.default_state("minecraft:short_grass").unwrap();
    let air = BlockStateId::AIR;

    let mut section = Section::air();
    section.biomes = PalettedContainer::Homogeneous(0);
    section.blocks[LocalPos::new(2, 10, 3).index()] = stone;
    section.blocks[LocalPos::new(4, 12, 5).index()] = glass;
    section.blocks[LocalPos::new(6, 8, 7).index()] = grass;

    let column = Column::unlit(0, vec![Some(section)]);
    let mut roofs = Roofs::default();
    roofs.scan_column(ColumnPos::new(0, 0), &column, blocks);

    assert_eq!(roofs.surface_y(2, 3), Some(11));
    assert!(roofs.is_sheltered(DVec3::new(2.5, 5.0, 3.5)));
    assert!(!roofs.is_sheltered(DVec3::new(2.5, 11.0, 3.5)));

    assert_eq!(roofs.surface_y(4, 5), Some(13));
    assert!(roofs.is_sheltered(DVec3::new(4.5, 6.0, 5.5)));
    assert!(!roofs.is_sheltered(DVec3::new(4.5, 13.0, 5.5)));

    assert_eq!(roofs.surface_y(6, 7), None);
    assert!(!roofs.is_sheltered(DVec3::new(6.5, 4.0, 7.5)));

    let mut updated = column.clone();
    updated.set_block_state(0, LocalPos::new(4, 12, 5).index(), air);
    roofs.update_block(BlockPos::new(4, 12, 5), &updated, blocks);
    assert_eq!(roofs.surface_y(4, 5), None);
    assert!(!roofs.is_sheltered(DVec3::new(4.5, 6.0, 5.5)));

    let climates = BiomeClimateTable::from_entries(vec![BiomeClimate {
        has_precipitation: true,
        base_temperature: 0.8,
    }]);
    let mesh = build_precipitation_mesh(DVec3::new(2.5, 5.0, 3.5), 1.0, 1.0, &roofs, &climates);
    assert!(!mesh.rain.is_empty());
    assert!(mesh.snow.is_empty());
    assert!(
        mesh.rain
            .iter()
            .filter(|v| v.block[0] == 2 && v.block[2] == 3)
            .all(|v| v.block[1] as f32 + v.offset[1] >= 11.0 - 1e-4)
    );
}

#[test]
fn lightning_bolt_generates_forked_geometry_and_flash_decays() {
    let mut state = LightningState::default();
    state.spawn_bolt(DVec3::new(10.0, 64.0, -5.0), 42);
    assert!(state.flash_intensity > 0.9);
    let vertices = build_lightning_vertices(&state.bolts, IVec3::ZERO);
    assert!(!vertices.is_empty());
    assert_eq!(vertices.len() % 6, 0);

    for _ in 0..20 {
        state.advance(0.05);
    }
    assert!(state.bolts.is_empty());
    assert_eq!(state.flash_intensity, 0.0);
}

#[test]
fn weather_shaders_validate_for_webgpu_and_webgl2() {
    let packages = [
        ShaderPackage {
            name: "mcrs_minecraft_render_weather",
            directory: Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")),
        },
        ShaderPackage {
            name: "mcrs_minecraft_render_layout",
            directory: Path::new(concat!(
                env!("MCRS_WORKSPACE_ROOT"),
                "/crates/render/world/mcrs_minecraft_render_layout/src"
            )),
        },
        ShaderPackage {
            name: "mcrs_minecraft_render_frame",
            directory: Path::new(concat!(
                env!("MCRS_WORKSPACE_ROOT"),
                "/crates/render/world/mcrs_minecraft_render_frame/src"
            )),
        },
    ];
    let options = CompileOptions {
        imports: true,
        condcomp: true,
        visibility: false,
        ..CompileOptions::default()
    };
    let sources = ShaderSources {
        packages: &packages,
        constants: String::new(),
    };

    for (shader, entries) in [
        (
            "weather",
            &[
                "vertex_precip",
                "fragment_precip",
                "vertex_underwater",
                "fragment_underwater",
            ][..],
        ),
        (
            "lightning",
            &[
                "vertex_lightning",
                "fragment_lightning",
                "vertex_flash",
                "fragment_flash",
            ][..],
        ),
    ] {
        let main = ModulePath {
            origin: PathOrigin::Package("mcrs_minecraft_render_weather".to_owned()),
            components: vec!["shaders".to_owned(), shader.to_owned()],
        };
        let wgsl = wesl::compile(&main, &options, &sources)
            .unwrap_or_else(|error| panic!("{shader}: {error}"))
            .to_string();
        let module =
            naga::front::wgsl::parse_str(&wgsl).unwrap_or_else(|error| panic!("{shader}: {error}"));
        let info = Validator::new(ValidationFlags::all(), Capabilities::default())
            .validate(&module)
            .unwrap_or_else(|error| panic!("{shader}: {error:?}"));
        for name in entries {
            assert!(
                module.entry_points.iter().any(|entry| entry.name == *name),
                "{shader} missing entry point {name}"
            );
        }
        let glsl_options = glsl::Options {
            version: glsl::Version::Embedded {
                version: 300,
                is_webgl: true,
            },
            ..glsl::Options::default()
        };
        for entry in &module.entry_points {
            let pipeline = glsl::PipelineOptions {
                shader_stage: entry.stage,
                entry_point: entry.name.clone(),
                multiview: None,
            };
            let mut out = String::new();
            glsl::Writer::new(
                &mut out,
                &module,
                &info,
                &glsl_options,
                &pipeline,
                naga::proc::BoundsCheckPolicies::default(),
            )
            .and_then(|mut writer| writer.write())
            .unwrap_or_else(|error| panic!("{shader} {} WebGL2: {error}", entry.name));
        }
    }
}

#[test]
fn weather_textures_exist_in_vanilla_corpus() {
    let corpus = mcrs_minecraft_resource_set::resource_set::ResourceSet::corpus().unwrap();
    for path in [RAIN_TEXTURE, SNOW_TEXTURE, UNDERWATER_TEXTURE] {
        assert!(corpus.get(path).is_some(), "{path} is missing from corpus");
    }
}
