use std::fmt::Write as _;
use std::path::Path;

use bevy::shader::ShaderDefVal;
use mcrs_minecraft_render::world_text_bindings::{WorldTextTexturesEntries, WorldTextViewEntries};
use mcrs_minecraft_render_fixtures::{ShaderPackage, ShaderSources};
use mcrs_minecraft_render_frame::RenderPath;
use mcrs_minecraft_render_sprites::world_shader_defs;
use naga::back::glsl;
use naga::valid::{Capabilities, ValidationFlags, Validator};
use wesl::CompileOptions;
use wesl::syntax::{ModulePath, PathOrigin};

const DIRECTORIES: [&str; 5] = [
    "src",
    "../../../../crates/render/world/mcrs_minecraft_render_layout/src",
    "../../../../crates/render/world/mcrs_minecraft_render_frame/src",
    "../../../../crates/render/world/mcrs_minecraft_render_format/src",
    "../../../../crates/render/shader/mcrs_minecraft_light_render/src",
];

pub(crate) fn packages() -> [ShaderPackage<'static>; 5] {
    let names = [
        "mcrs_minecraft_render",
        "mcrs_minecraft_render_layout",
        "mcrs_minecraft_render_frame",
        "mcrs_minecraft_render_format",
        "mcrs_minecraft_light_render",
    ];
    std::array::from_fn(|index| ShaderPackage {
        name: names[index],
        directory: Path::new(DIRECTORIES[index]),
    })
}

pub(crate) fn wgsl(shader: &str, defs: Vec<ShaderDefVal>) -> String {
    wgsl_at(&["shaders", "core", shader], defs)
}

pub(crate) fn wgsl_at(components: &[&str], defs: Vec<ShaderDefVal>) -> String {
    let shader = components.join("/");
    let mut options = CompileOptions {
        imports: true,
        condcomp: true,
        visibility: false,
        ..CompileOptions::default()
    };
    let mut constants = String::new();
    for def in defs {
        let (name, value) = match def {
            ShaderDefVal::Bool(name, on) => {
                options.features.flags.insert(name.to_string(), on.into());
                continue;
            }
            ShaderDefVal::Int(name, value) => (name, i64::from(value)),
            ShaderDefVal::UInt(name, value) => (name, i64::from(value)),
        };
        options.features.flags.insert(name.to_string(), true.into());
        writeln!(constants, "const {name} = {value};").unwrap();
    }
    let main = ModulePath {
        origin: PathOrigin::Package("mcrs_minecraft_render".to_owned()),
        components: components.iter().map(|&part| part.to_owned()).collect(),
    };
    let packages = packages();
    let sources = ShaderSources {
        packages: &packages,
        constants,
    };
    wesl::compile(&main, &options, &sources)
        .unwrap_or_else(|error| panic!("{shader}: {error}"))
        .to_string()
}

fn compile(shader: &str, defs: Vec<ShaderDefVal>) -> naga::Module {
    naga::front::wgsl::parse_str(&wgsl(shader, defs))
        .unwrap_or_else(|error| panic!("{shader}: {error}"))
}

const ES_310_BUILTINS: [&str; 6] = [
    "bitfieldExtract",
    "bitfieldInsert",
    "bitfieldReverse",
    "bitCount",
    "findLSB",
    "findMSB",
];

const BOTH: &[RenderPath] = &[RenderPath::Full, RenderPath::Minimal];
const FULL: &[RenderPath] = &[RenderPath::Full];

const PIPELINES: [(&str, &[&str], &[RenderPath]); 20] = [
    ("greedy", &[], BOTH),
    ("greedy", &["SOLID"], BOTH),
    ("greedy", &["SOLID", "WIREFRAME"], BOTH),
    ("greedy", &["WIREFRAME"], BOTH),
    ("greedy", &["IMPROVED_FOG"], BOTH),
    ("model", &[], BOTH),
    ("model", &["SOLID"], BOTH),
    ("model", &["SOLID", "WIREFRAME"], BOTH),
    ("model", &["WIREFRAME"], BOTH),
    ("model", &["IMPROVED_FOG"], BOTH),
    ("lighting_pass", &[], BOTH),
    ("lighting_pass", &["LIGHTING_TERM"], BOTH),
    ("lighting_pass", &["IMPROVED"], BOTH),
    ("lighting_pass", &["IMPROVED", "IMPROVED_FOG"], BOTH),
    ("lighting_pass", &["LIGHT_TINT"], BOTH),
    (
        "lighting_pass",
        &["IMPROVED", "IMPROVED_FOG", "LIGHT_TINT"],
        FULL,
    ),
    ("gbuffer_views", &["SHOW_GRID"], BOTH),
    ("show", &[], BOTH),
    ("show", &["PYRAMID"], BOTH),
    ("present", &[], BOTH),
];

const WEBGL2_FRAGMENT_TEXTURES: usize = 16;

#[test]
fn the_world_shaders_compile_for_both_paths_and_the_minimal_one_for_webgl2() {
    for (shader, extra, paths) in PIPELINES {
        for &path in paths {
            let mut defs = world_shader_defs(path);
            defs.extend(extra.iter().map(|&name| ShaderDefVal::from(name)));
            let module = compile(shader, defs);
            let info = Validator::new(ValidationFlags::all(), Capabilities::default())
                .validate(&module)
                .unwrap_or_else(|error| panic!("{shader} {extra:?} on {path:?}: {error:?}"));
            if !path.is_full() {
                let label = format!("{shader} {extra:?}");
                assert_writes_for_webgl2(&label, &module, &info);
                let textures = fragment_textures(&module, &info);
                assert!(
                    textures <= WEBGL2_FRAGMENT_TEXTURES,
                    "{label} samples {textures} textures in a fragment stage"
                );
            }
        }
    }
}

fn fragment_textures(module: &naga::Module, info: &naga::valid::ModuleInfo) -> usize {
    module
        .entry_points
        .iter()
        .enumerate()
        .filter(|(_, entry)| entry.stage == naga::ShaderStage::Fragment)
        .map(|(index, _)| {
            let used = info.get_entry_point(index);
            module
                .global_variables
                .iter()
                .filter(|&(handle, variable)| {
                    !used[handle].is_empty()
                        && matches!(
                            module.types[variable.ty].inner,
                            naga::TypeInner::Image {
                                class: naga::ImageClass::Sampled { .. }
                                    | naga::ImageClass::Depth { .. },
                                ..
                            }
                        )
                })
                .count()
        })
        .max()
        .unwrap_or(0)
}

const SKY_ENTRIES: [&str; 6] = [
    "vertex_occluder",
    "fragment_occluder",
    "vertex_disc",
    "fragment_disc",
    "fragment_clouds",
    "fragment_cloud_image",
];

#[test]
fn the_sky_shader_compiles_with_each_entry_point_for_webgl2() {
    let source = wgsl_at(&["shaders", "sky"], Vec::new());
    let module =
        naga::front::wgsl::parse_str(&source).unwrap_or_else(|error| panic!("sky: {error}"));
    let info = Validator::new(ValidationFlags::all(), Capabilities::default())
        .validate(&module)
        .unwrap_or_else(|error| panic!("sky: {error:?}"));
    for name in SKY_ENTRIES {
        assert!(
            module.entry_points.iter().any(|entry| entry.name == name),
            "the sky shader has no entry point {name}"
        );
    }
    assert_writes_for_webgl2("sky", &module, &info);
}

fn assert_writes_for_webgl2(label: &str, module: &naga::Module, info: &naga::valid::ModuleInfo) {
    let options = glsl::Options {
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
        let written = glsl::Writer::new(
            &mut out,
            module,
            info,
            &options,
            &pipeline,
            naga::proc::BoundsCheckPolicies::default(),
        )
        .and_then(|mut writer| writer.write());
        if let Err(error) = written {
            panic!("{label} {} for WebGL2: {error}", entry.name);
        }
        for builtin in ES_310_BUILTINS {
            assert!(
                !out.contains(builtin),
                "{label} {} calls {builtin}, which WebGL2 does not have",
                entry.name
            );
        }
    }
}

fn assert_bindings(module: &naga::Module, expected: &[(u32, u32)]) {
    let mut actual: Vec<(u32, u32)> = module
        .global_variables
        .iter()
        .filter_map(|(_, var)| var.binding.map(|binding| (binding.group, binding.binding)))
        .collect();
    actual.sort_unstable();
    let mut expected = expected.to_vec();
    expected.sort_unstable();
    assert_eq!(actual, expected, "shader resource bindings mismatch");
}

#[test]
fn the_world_items_shader_compiles_for_both_paths_and_webgl2() {
    let expected: Vec<(u32, u32)> = (0..=7).map(|binding| (0, binding)).collect();
    for &path in BOTH {
        let source = wgsl_at(&["shaders", "world_items"], world_shader_defs(path));
        let module = naga::front::wgsl::parse_str(&source)
            .unwrap_or_else(|error| panic!("world_items {path:?}: {error}"));
        let info = Validator::new(ValidationFlags::all(), Capabilities::default())
            .validate(&module)
            .unwrap_or_else(|error| panic!("world_items {path:?}: {error:?}"));
        assert_bindings(&module, &expected);
        if !path.is_full() {
            assert_writes_for_webgl2("world_items", &module, &info);
            let textures = fragment_textures(&module, &info);
            assert!(
                textures <= WEBGL2_FRAGMENT_TEXTURES,
                "world_items samples {textures} textures in a fragment stage"
            );
        }
    }
}

#[test]
fn the_world_text_shaders_compile_and_gbuffer_views_drops_unread_groups() {
    for (shader, path) in ["world_text", "name_tag"]
        .into_iter()
        .flat_map(|shader| BOTH.iter().map(move |path| (shader, path)))
    {
        let text_source = wgsl_at(&["shaders", shader], world_shader_defs(*path));
        let text_module = naga::front::wgsl::parse_str(&text_source)
            .unwrap_or_else(|error| panic!("{shader} parses: {error}"));
        let text_info = Validator::new(ValidationFlags::all(), Capabilities::default())
            .validate(&text_module)
            .unwrap_or_else(|error| panic!("{shader} validates: {error}"));
        assert_writes_for_webgl2(shader, &text_module, &text_info);
        assert_bindings(
            &text_module,
            &[
                (0, WorldTextViewEntries::FRAME),
                (1, WorldTextTexturesEntries::FONT_PAGE),
                (1, WorldTextTexturesEntries::FONT_SAMPLER),
                (1, WorldTextTexturesEntries::LIGHTMAP_LEVELS),
                (1, WorldTextTexturesEntries::LIGHTMAP_SAMPLER),
            ],
        );
    }

    for def in [
        "SHOW_UNLIT",
        "SHOW_ALBEDO",
        "SHOW_AO",
        "SHOW_NORMAL",
        "SHOW_BLOCK_LIGHT",
        "SHOW_SKY_LIGHT",
        "SHOW_GRID",
    ] {
        let views = compile("gbuffer_views", vec![ShaderDefVal::from(def)]);
        Validator::new(ValidationFlags::all(), Capabilities::default())
            .validate(&views)
            .unwrap_or_else(|error| panic!("gbuffer_views {def}: {error:?}"));
        for (_, var) in views.global_variables.iter() {
            if let Some(binding) = &var.binding {
                assert!(
                    binding.group <= 1,
                    "gbuffer_views {def} must not bind unread groups (saw @group({}) @binding({}))",
                    binding.group,
                    binding.binding
                );
            }
        }
    }
}
