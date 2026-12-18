use std::path::Path;
use std::time::{Duration, Instant};

use bevy::asset::io::Reader;
use bevy::asset::io::memory::Dir;
use bevy::asset::{AssetLoader, AssetPlugin, LoadContext, LoadState};
use bevy::prelude::*;
use bevy::reflect::TypePath;
use glam::{Mat4, Vec3};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_item_model::item_model_asset::{ChestType, HeadKind, SpecialModel};
use mcrs_minecraft_render_fixtures::{ShaderPackage, ShaderSources};
use mcrs_minecraft_render_viewmodel::{
    ArmBuildInput, ArmModel, DEFAULT_SLIM_SKIN_PATH, DEFAULT_WIDE_SKIN_PATH, HandSide,
    HeldItemRender, HeldMapMode, ItemUsePose, ItemVertex, SpecialQuad, SpecialVertex,
    ViewmodelPlugin, ViewmodelState, WorldHeldItems, WorldItemVertex, WorldSpecialVertex,
    append_held_map_quads, append_special_model_quads, bare_arm_base_transform,
    bare_arm_swing_transform, build_arm_mesh, build_held_map_quads, build_special_model_quads,
    equip_offset, held_item_base_transform, item_swing_transform, load_default_viewmodel_skins,
    should_show_viewmodel, sync_extracted_viewmodel_state, sync_extracted_world_held_items,
    use_item_transform, viewmodel_projection, walk_bob_transform,
};
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_resource_set::vanilla_source;
use naga::back::glsl;
use naga::valid::{Capabilities, ValidationFlags, Validator};
use wesl::CompileOptions;
use wesl::syntax::{ModulePath, PathOrigin};

const ES_310_BUILTINS: [&str; 6] = [
    "bitfieldExtract",
    "bitfieldInsert",
    "bitfieldReverse",
    "bitCount",
    "findLSB",
    "findMSB",
];

#[test]
fn viewmodel_arm_geometry_supports_wide_and_slim_with_sleeve_layer() {
    let wide = build_arm_mesh(ArmBuildInput {
        model: ArmModel::Wide,
        side: HandSide::Right,
        transform: Mat4::IDENTITY,
        include_sleeve: true,
    });
    let slim = build_arm_mesh(ArmBuildInput {
        model: ArmModel::Slim,
        side: HandSide::Right,
        transform: Mat4::IDENTITY,
        include_sleeve: true,
    });
    let left = build_arm_mesh(ArmBuildInput {
        model: ArmModel::Wide,
        side: HandSide::Left,
        transform: Mat4::IDENTITY,
        include_sleeve: true,
    });

    assert_eq!(wide.inner_vertices.len(), 36);
    assert_eq!(wide.sleeve_vertices.len(), 36);
    assert_eq!(slim.inner_vertices.len(), 36);
    assert_eq!(slim.sleeve_vertices.len(), 36);

    let width = |verts: &[mcrs_minecraft_render_viewmodel::ArmVertex]| {
        let min_x = verts.iter().map(|v| v.pos[0]).fold(f32::INFINITY, f32::min);
        let max_x = verts
            .iter()
            .map(|v| v.pos[0])
            .fold(f32::NEG_INFINITY, f32::max);
        max_x - min_x
    };
    assert!((width(&wide.inner_vertices) - 4.0 / 16.0).abs() < 1e-5);
    assert!((width(&slim.inner_vertices) - 3.0 / 16.0).abs() < 1e-5);
    assert!(
        width(&wide.sleeve_vertices) > width(&wide.inner_vertices),
        "sleeve overlay inflates outside the inner arm"
    );

    for vertex in &wide.sleeve_vertices {
        let u = vertex.uv[0] * 64.0;
        let v = vertex.uv[1] * 64.0;
        assert!(
            (40.0..=56.0).contains(&u) && (32.0..=48.0).contains(&v),
            "right sleeve UV must lie inside [40..56, 32..48], got ({u}, {v})"
        );
    }
    for vertex in &left.sleeve_vertices {
        let u = vertex.uv[0] * 64.0;
        let v = vertex.uv[1] * 64.0;
        assert!(
            (48.0..=64.0).contains(&u) && (48.0..=64.0).contains(&v),
            "left sleeve UV must lie inside [48..64, 48..64], got ({u}, {v})"
        );
    }

    let projection = viewmodel_projection(16.0 / 9.0);
    let placed_right = build_arm_mesh(ArmBuildInput {
        model: ArmModel::Wide,
        side: HandSide::Right,
        transform: bare_arm_base_transform(HandSide::Right),
        include_sleeve: false,
    });
    let mut visible_in_lower_right = false;
    for vertex in &placed_right.inner_vertices {
        let ndc = projection.project_point3(Vec3::from_array(vertex.pos));
        if (0.2..=1.0).contains(&ndc.x)
            && (-1.0..=0.0).contains(&ndc.y)
            && (0.0..=1.0).contains(&ndc.z)
        {
            visible_in_lower_right = true;
        }
    }
    assert!(
        visible_in_lower_right,
        "right bare arm must project prominently inside the lower-right viewport"
    );
}

#[test]
fn viewmodel_swing_equip_and_use_animation_curves_match_vanilla_bounds() {
    let start_arm = bare_arm_swing_transform(0.0, HandSide::Right);
    let mid_arm = bare_arm_swing_transform(0.35, HandSide::Right);
    let end_arm = bare_arm_swing_transform(1.0, HandSide::Right);
    assert!(start_arm.abs_diff_eq(Mat4::IDENTITY, 1e-4));
    assert!(end_arm.abs_diff_eq(Mat4::IDENTITY, 1e-4));
    assert!(!mid_arm.abs_diff_eq(Mat4::IDENTITY, 1e-2));

    let start_item = item_swing_transform(0.0, HandSide::Right);
    let mid_item = item_swing_transform(0.25, HandSide::Right);
    let end_item = item_swing_transform(1.0, HandSide::Right);
    assert!(start_item.abs_diff_eq(Mat4::IDENTITY, 1e-4));
    assert!(end_item.abs_diff_eq(Mat4::IDENTITY, 1e-4));
    assert!(
        mid_item.w_axis.truncate().length() > 0.1,
        "item swing must peak clearly mid-arc"
    );

    let dipped = equip_offset(0.0);
    let raised = equip_offset(1.0);
    assert!((dipped.y + 0.6).abs() < 1e-4);
    assert!(raised.abs_diff_eq(Vec3::ZERO, 1e-5));

    assert!(walk_bob_transform(2.5, 1.0, false).abs_diff_eq(Mat4::IDENTITY, 1e-6));
    assert!(walk_bob_transform(2.5, 0.0, true).abs_diff_eq(Mat4::IDENTITY, 1e-6));
    assert!(!walk_bob_transform(0.5, 0.1, true).abs_diff_eq(Mat4::IDENTITY, 1e-4));
    let bob_walk = walk_bob_transform(0.5, 0.1, true);
    let bob_t = bob_walk.w_axis.truncate();
    assert!((bob_t.x + 0.05).abs() < 1e-4, "negated phase tx={bob_t:?}");
    assert!(bob_t.y <= 1e-5 && bob_t.y >= -0.1001, "ty={bob_t:?}");
    let (_, bob_rot, _) = bob_walk.to_scale_rotation_translation();
    let bob_angle_deg = bob_rot.to_axis_angle().1.to_degrees();
    assert!(
        bob_angle_deg < 0.7,
        "bobView rotation at bob=0.1 must stay subtle (~0.3-0.5 deg), got {bob_angle_deg} deg"
    );
    let bob_crest = walk_bob_transform(1.0, 0.1, true);
    assert!(
        (bob_crest.w_axis.y + 0.1).abs() < 1e-4,
        "at integer stride ty must reach -bob (-0.1), got {}",
        bob_crest.w_axis.y
    );

    let bow_start = use_item_transform(ItemUsePose::Bow, 0.0, HandSide::Right);
    let bow_drawn = use_item_transform(ItemUsePose::Bow, 20.0, HandSide::Right);
    assert!(
        bow_drawn.w_axis.z > bow_start.w_axis.z + 0.05,
        "bow pull draws backward along +Z"
    );

    let eat_a = use_item_transform(ItemUsePose::Eat, 6.0, HandSide::Right);
    let eat_b = use_item_transform(ItemUsePose::Eat, 8.0, HandSide::Right);
    assert!(eat_a.w_axis.y > 0.1, "eating raises toward mouth");
    assert!(
        !eat_a.abs_diff_eq(eat_b, 1e-4),
        "eating oscillates while chewing"
    );

    let shield = use_item_transform(ItemUsePose::Block, 5.0, HandSide::Right);
    assert!(shield.w_axis.x < -0.05, "blocking shifts shield inward");

    let trident = use_item_transform(ItemUsePose::Trident, 10.0, HandSide::Right);
    assert!(
        trident.w_axis.y > 0.1,
        "trident charge raises and pulls back"
    );

    assert!(should_show_viewmodel(true, GameMode::Survival, false));
    assert!(!should_show_viewmodel(true, GameMode::Spectator, false));
    assert!(!should_show_viewmodel(true, GameMode::Survival, true));
    assert!(!should_show_viewmodel(false, GameMode::Survival, false));
}

#[test]
fn viewmodel_special_models_generate_geometry_for_shield_trident_map_chest_head() {
    let shield = build_special_model_quads(&SpecialModel::Shield);
    assert!(
        shield.len() >= 18,
        "shield needs plate, rim, and handle quads, got {}",
        shield.len()
    );

    let trident = build_special_model_quads(&SpecialModel::Trident);
    assert!(
        trident.len() >= 24,
        "trident needs pole, crossguard, and 3 prong quads, got {}",
        trident.len()
    );
    let handheld_display = Mat4::from_translation(Vec3::new(1.13, 3.2, 1.13) / 16.0)
        * Mat4::from_rotation_y((-90.0_f32).to_radians())
        * Mat4::from_rotation_z(25.0_f32.to_radians())
        * Mat4::from_scale(Vec3::splat(0.68))
        * Mat4::from_translation(Vec3::splat(-0.5));
    let held_xform = held_item_base_transform(HandSide::Right) * handheld_display;
    let axe_blade = held_xform.transform_point3(Vec3::new(6.0 / 16.0, 14.0 / 16.0, 0.5));
    let axe_back = held_xform.transform_point3(Vec3::new(13.0 / 16.0, 13.0 / 16.0, 0.5));
    assert!(
        axe_blade.z < axe_back.z,
        "1P axe blade must face forward (-Z) away from camera: blade={axe_blade:?}, back={axe_back:?}"
    );
    let trident_display = Mat4::from_translation(Vec3::new(-3.0, 17.0, 1.0) / 16.0)
        * Mat4::from_rotation_y((-90.0_f32).to_radians())
        * Mat4::from_rotation_z(25.0_f32.to_radians())
        * Mat4::from_translation(Vec3::splat(-0.5))
        * Mat4::from_scale(Vec3::new(1.0, -1.0, -1.0));
    let trident_tip = (held_item_base_transform(HandSide::Right) * trident_display)
        .transform_point3(Vec3::new(0.0, -4.0 / 16.0, 0.0));
    let trident_ndc = viewmodel_projection(16.0 / 9.0).project_point3(trident_tip);
    assert!(
        (0.4..=1.0).contains(&trident_ndc.x) && (-0.2..=0.6).contains(&trident_ndc.y),
        "1P trident prongs must project in the right-hand viewport: ndc={trident_ndc:?}"
    );

    let map_two = build_held_map_quads(HeldMapMode::TwoHanded);
    let map_one = build_held_map_quads(HeldMapMode::SingleHanded(HandSide::Right));
    assert!(!map_two.is_empty());
    assert!(!map_one.is_empty());

    let chest = build_special_model_quads(&SpecialModel::Chest {
        texture: ResourceLocationBuf::read("minecraft:normal").unwrap(),
        openness: 0.0,
        chest_type: ChestType::Single,
    });
    assert!(
        chest.len() >= 18,
        "chest needs base, lid, and latch quads, got {}",
        chest.len()
    );

    let shulker = build_special_model_quads(&SpecialModel::ShulkerBox {
        texture: ResourceLocationBuf::read("minecraft:shulker_purple").unwrap(),
        openness: 0.0,
    });
    assert!(shulker.len() >= 12);

    let head = build_special_model_quads(&SpecialModel::Head {
        kind: HeadKind::Creeper,
        texture: None,
        animation: 0.0,
    });
    let player_head = build_special_model_quads(&SpecialModel::PlayerHead);
    assert!(head.len() >= 6);
    assert!(player_head.len() >= 6);
}

fn assert_webgl2_compatible(shader: &str, module: &naga::Module, info: &naga::valid::ModuleInfo) {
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
        let written = glsl::Writer::new(
            &mut out,
            module,
            info,
            &glsl_options,
            &pipeline,
            naga::proc::BoundsCheckPolicies::default(),
        )
        .and_then(|mut writer| writer.write());
        assert!(
            written.is_ok(),
            "{shader} {} WebGL2: {:?}",
            entry.name,
            written.err()
        );
        for builtin in ES_310_BUILTINS {
            assert!(
                !out.contains(builtin),
                "{shader} {} calls {builtin}, unsupported in WebGL2",
                entry.name
            );
        }
    }
}

#[test]
fn viewmodel_shaders_validate_for_webgpu_and_webgl2() {
    let packages = [
        ShaderPackage {
            name: "mcrs_minecraft_render_viewmodel",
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

    let shaders: [(&str, &[&str]); 3] = [
        ("viewmodel_arm", &["vertex", "fragment"]),
        (
            "viewmodel_item",
            &["vertex_viewmodel", "vertex_world", "fragment"],
        ),
        (
            "viewmodel_special",
            &["vertex_viewmodel", "vertex_world", "fragment"],
        ),
    ];

    for minimal in [false, true] {
        let mut options = CompileOptions {
            imports: true,
            condcomp: true,
            visibility: false,
            ..CompileOptions::default()
        };
        if minimal {
            options
                .features
                .flags
                .insert("MINIMAL".to_owned(), wesl::Feature::Enable);
        }
        let sources = ShaderSources {
            packages: &packages,
            constants: if minimal {
                "const WORD_ROW_BITS: u32 = 11u;\n".to_owned()
            } else {
                String::new()
            },
        };
        for (shader, entries) in shaders {
            let main = ModulePath {
                origin: PathOrigin::Package("mcrs_minecraft_render_viewmodel".to_owned()),
                components: vec!["shaders".to_owned(), shader.to_owned()],
            };
            let wgsl = wesl::compile(&main, &options, &sources)
                .unwrap_or_else(|error| panic!("{shader} (minimal={minimal}): {error}"))
                .to_string();
            let module = naga::front::wgsl::parse_str(&wgsl)
                .unwrap_or_else(|error| panic!("{shader} parse (minimal={minimal}): {error}"));
            let info = Validator::new(ValidationFlags::all(), Capabilities::default())
                .validate(&module)
                .unwrap_or_else(|error| panic!("{shader} validate (minimal={minimal}): {error:?}"));
            for name in entries {
                assert!(
                    module.entry_points.iter().any(|entry| entry.name == *name),
                    "{shader} missing entry point {name}"
                );
            }
            if minimal {
                assert_webgl2_compatible(shader, &module, &info);
            }
        }
    }
}

#[derive(Default, TypePath)]
struct StubPngLoader;

impl AssetLoader for StubPngLoader {
    type Asset = Image;
    type Settings = ();
    type Error = std::io::Error;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _settings: &Self::Settings,
        _load_context: &mut LoadContext<'_>,
    ) -> Result<Self::Asset, Self::Error> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        Ok(Image::default())
    }

    fn extensions(&self) -> &[&str] {
        &["png"]
    }
}

fn wait_until(app: &mut App, mut predicate: impl FnMut(&World) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !predicate(app.world()) {
        assert!(Instant::now() < deadline, "timed out waiting for assets");
        app.update();
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn startup_does_not_load_viewmodel_skins_until_requested() {
    let dir = Dir::default();
    let mut app = App::new();
    vanilla_source::register_source(&mut app, dir.clone());
    app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()))
        .init_asset::<Shader>()
        .init_asset::<Image>()
        .register_asset_loader(StubPngLoader)
        .add_plugins(ViewmodelPlugin);
    app.update();

    let state = app.world().resource::<ViewmodelState>();
    assert!(state.default_wide_skin.is_none());
    assert!(state.default_slim_skin.is_none());

    dir.insert_asset(Path::new(DEFAULT_WIDE_SKIN_PATH), vec![1u8]);
    dir.insert_asset(Path::new(DEFAULT_SLIM_SKIN_PATH), vec![1u8]);
    app.world_mut()
        .run_system_cached(load_default_viewmodel_skins)
        .unwrap();
    wait_until(&mut app, |world| {
        let server = world.resource::<AssetServer>();
        let state = world.resource::<ViewmodelState>();
        state
            .default_wide_skin
            .as_ref()
            .is_some_and(|h| matches!(server.load_state(h.id()), LoadState::Loaded))
            && state
                .default_slim_skin
                .as_ref()
                .is_some_and(|h| matches!(server.load_state(h.id()), LoadState::Loaded))
    });
}

#[test]
fn extract_viewmodel_and_world_held_items_reuse_buffers_across_revisions() {
    let mut source = ViewmodelState {
        visible: true,
        revision: 1,
        skin_revision: 1,
        skin_rgba: Some(vec![200u8; 64 * 64 * 4]),
        ..ViewmodelState::default()
    };
    source.main_hand.render = HeldItemRender::Baked {
        items: vec![ItemVertex::default(); 24],
        specials: vec![SpecialVertex::default(); 12],
    };

    let mut target = ViewmodelState::default();
    sync_extracted_viewmodel_state(&mut target, &source);
    assert_eq!(target.revision, 1);
    assert_eq!(target.skin_revision, 1);

    let (items_ptr, items_cap) = match &target.main_hand.render {
        HeldItemRender::Baked { items, .. } => (items.as_ptr(), items.capacity()),
        other => panic!("expected baked hand, got {other:?}"),
    };
    let skin_ptr = target.skin_rgba.as_ref().unwrap().as_ptr();

    source.animation.main_swing_progress = 0.5;
    sync_extracted_viewmodel_state(&mut target, &source);
    assert_eq!(target.animation.main_swing_progress, 0.5);
    let HeldItemRender::Baked { items, .. } = &target.main_hand.render else {
        panic!("expected baked hand");
    };
    assert_eq!(items.as_ptr(), items_ptr);
    assert_eq!(target.skin_rgba.as_ref().unwrap().as_ptr(), skin_ptr);

    source.revision = 2;
    source.skin_revision = 2;
    source.main_hand.render = HeldItemRender::Baked {
        items: vec![ItemVertex::default(); 12],
        specials: vec![SpecialVertex::default(); 6],
    };
    source.skin_rgba = Some(vec![128u8; 64 * 64 * 4]);
    sync_extracted_viewmodel_state(&mut target, &source);
    assert_eq!(target.revision, 2);
    assert_eq!(target.skin_revision, 2);
    let HeldItemRender::Baked { items, specials } = &target.main_hand.render else {
        panic!("expected baked hand");
    };
    assert_eq!(items.len(), 12);
    assert_eq!(specials.len(), 6);
    assert_eq!(items.as_ptr(), items_ptr);
    assert_eq!(items.capacity(), items_cap);
    assert_eq!(target.skin_rgba.as_ref().unwrap().as_ptr(), skin_ptr);
    assert_eq!(target.skin_rgba.as_ref().unwrap()[0], 128);

    let mut world_source = WorldHeldItems {
        item_vertices: vec![WorldItemVertex::default(); 18],
        special_vertices: vec![WorldSpecialVertex::default(); 12],
        revision: 1,
    };
    let mut world_target = WorldHeldItems::default();
    sync_extracted_world_held_items(&mut world_target, &world_source);
    let world_items_ptr = world_target.item_vertices.as_ptr();
    let world_specials_ptr = world_target.special_vertices.as_ptr();

    sync_extracted_world_held_items(&mut world_target, &world_source);
    assert_eq!(world_target.item_vertices.as_ptr(), world_items_ptr);

    world_source.revision = 2;
    world_source.item_vertices.truncate(6);
    world_source.special_vertices.truncate(6);
    sync_extracted_world_held_items(&mut world_target, &world_source);
    assert_eq!(world_target.revision, 2);
    assert_eq!(world_target.item_vertices.len(), 6);
    assert_eq!(world_target.special_vertices.len(), 6);
    assert_eq!(world_target.item_vertices.as_ptr(), world_items_ptr);
    assert_eq!(world_target.special_vertices.as_ptr(), world_specials_ptr);

    let mut quad_scratch: Vec<SpecialQuad> = Vec::with_capacity(64);
    let quad_ptr = quad_scratch.as_ptr();
    append_special_model_quads(&SpecialModel::Shield, &mut quad_scratch);
    assert!(!quad_scratch.is_empty());
    quad_scratch.clear();
    append_held_map_quads(HeldMapMode::TwoHanded, &mut quad_scratch);
    assert!(!quad_scratch.is_empty());
    assert_eq!(quad_scratch.as_ptr(), quad_ptr);
}
