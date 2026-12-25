use crate::batch_glint::{BatchGlint, batch_has_glint};
use crate::gui_batch::GuiBatch;
use crate::gui_batch_build::build_gui_batch;
use crate::gui_glint::{GuiGlint, write_gui_glint};
use crate::panorama_spin::{panorama_shows, spin_panorama};
use crate::project_backdrop::project_backdrop;
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::extract_resource::ExtractResource;
use bevy::render::extract_resource::ExtractResourcePlugin;
use mcrs_minecraft_font::{Font, GlyphCache};
use mcrs_minecraft_gui_atlas::GuiAtlasLayout;
use mcrs_minecraft_gui_atlas::GuiImages;
use mcrs_minecraft_gui_primitives::Tooltip;
use mcrs_minecraft_gui_scene::GuiBand;
use mcrs_minecraft_gui_scene::GuiConfig;
use mcrs_minecraft_gui_scene::GuiLayer;
use mcrs_minecraft_gui_scene::GuiPhase;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_scene::{gui_frame_changed, layer_stale};
use mcrs_minecraft_gui_screen::Backdrop;
use mcrs_minecraft_gui_screen::BackdropInset;
use mcrs_minecraft_gui_screen::GuiFade;
use mcrs_minecraft_gui_screen::ScreenStack;
use mcrs_minecraft_gui_screen::TopScreen;
use mcrs_minecraft_gui_screen::WorldShown;
use mcrs_minecraft_item_icon::{IconLayer, IconMeshes, ItemIcon, models_over_caps};
use mcrs_minecraft_item_model::item_model_bake::ItemModels;
use mcrs_minecraft_render_panorama::PanoramaView;
use mcrs_minecraft_resource_set::atlas::ObjectSprites;

pub struct GuiRenderPlugin;

#[derive(Component, Default)]
#[require(GuiLayer = GuiLayer::new(GuiBand::Overlay, 0))]
struct TooltipLayer;

impl Plugin for GuiRenderPlugin {
    fn build(&self, app: &mut App) {
        app.world_mut().spawn(TooltipLayer);
        app.init_resource::<GuiBatch>()
            .init_resource::<BatchGlint>()
            .init_resource::<GuiGlint>()
            .init_resource::<GlyphCache>()
            .init_resource::<ObjectSprites>()
            .add_plugins(ExtractResourcePlugin::<GuiImages, GuiRenderPlugin>::default())
            .add_plugins(ExtractResourcePlugin::<GuiGlint>::default())
            .add_systems(
                Update,
                build_icon_meshes.run_if(resource_exists_and_changed::<ItemModels>),
            )
            .add_systems(
                PostUpdate,
                (
                    draw_tooltip
                        .in_set(GuiPhase::Batch)
                        .before(build_gui_batch)
                        .run_if(
                            layer_stale::<TooltipLayer>()
                                .or_else(any_match_filter::<Changed<Tooltip>>)
                                .or_else(any_component_removed::<Tooltip>),
                        ),
                    build_gui_batch.in_set(GuiPhase::Batch).run_if(
                        any_match_filter::<Changed<GuiLayer>>
                            .or_else(any_component_removed::<GuiLayer>)
                            .or_else(resource_changed::<GuiFade>)
                            .or_else(resource_changed::<GuiConfig>)
                            .or_else(gui_frame_changed())
                            .or_else(resource_exists_and_changed::<ItemModels>)
                            .or_else(resource_exists_and_changed::<IconMeshes>)
                            .or_else(resource_exists_and_changed::<ObjectSprites>)
                            .or_else(resource_exists_and_changed::<ScreenStack>),
                    ),
                    write_gui_glint
                        .in_set(GuiPhase::Batch)
                        .after(build_gui_batch)
                        .run_if(batch_has_glint),
                    spin_panorama
                        .in_set(GuiPhase::Batch)
                        .run_if(resource_exists::<PanoramaView>.and_then(panorama_shows)),
                    project_backdrop.in_set(GuiPhase::Draw).run_if(
                        resource_exists::<PanoramaView>.and_then(
                            any_match_filter::<Added<TopScreen>>
                                .or_else(any_component_removed::<TopScreen>)
                                .or_else(
                                    any_match_filter::<(
                                        With<TopScreen>,
                                        Or<(Changed<Backdrop>, Changed<BackdropInset>)>,
                                    )>,
                                )
                                .or_else(any_component_removed::<BackdropInset>)
                                .or_else(resource_changed::<WorldShown>)
                                .or_else(resource_changed::<GuiSize>)
                                .or_else(resource_exists_and_changed::<GuiAtlasLayout>),
                        ),
                    ),
                ),
            );
    }
}

fn report_models_over_caps(models: &ItemModels, mut report: impl FnMut(&str)) {
    let mut over: Vec<_> = models_over_caps(models).collect();
    over.sort_by_key(|id| id.as_str());
    for id in over {
        report(id.as_str());
    }
}

fn build_icon_meshes(models: Res<ItemModels>, mut commands: Commands) {
    report_models_over_caps(&models, |id| {
        warn!(
            model = id,
            max_layers = ItemIcon::MAX_LAYERS,
            max_tints = IconLayer::MAX_TINTS,
            "item model exceeds item icon caps and will not be held whole"
        );
    });
    commands.insert_resource(IconMeshes::build(&models));
}

fn draw_tooltip(
    atlas: Option<Res<GuiAtlasLayout>>,
    font: Option<Res<Font>>,
    size: Res<GuiSize>,
    tooltips: Query<(&GuiLayer, &Tooltip), Without<TooltipLayer>>,
    mut layer: Single<&mut GuiLayer, With<TooltipLayer>>,
) {
    let mut out = layer.redraw();
    let (Some(atlas), Some(font)) = (atlas, font) else {
        return;
    };
    let first = tooltips
        .iter()
        .filter(|(_, tooltip)| tooltip.lines().is_some())
        .min_by_key(|(layer, _)| layer.order());
    let Some((_, request)) = first else {
        return;
    };
    request.draw(*size, &atlas, &font, &mut out);
}

impl ExtractResource<RenderApp, GuiRenderPlugin> for GuiImages {
    type Source = GuiImages;

    fn extract_resource(source: &Self::Source) -> Self {
        *source
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_gui_fixtures::gui_test_assets::MODELS;
    use mcrs_minecraft_item_model::item_model_asset::TintSource;
    use mcrs_minecraft_item_model::item_model_bake::BakedNode;
    use mcrs_minecraft_resource::ResourceLocationBuf;

    fn models_with(entries: Vec<(&str, &str, BakedNode)>) -> ItemModels {
        let mut models = MODELS.clone();
        models.by_id.clear();
        for (namespace, name, node) in entries {
            models
                .by_id
                .insert(ResourceLocationBuf::new(namespace, name).unwrap(), node);
        }
        models
    }

    fn sample_nodes() -> Vec<(&'static str, &'static str, BakedNode)> {
        let BakedNode::Model { model, .. } = MODELS.missing else {
            panic!("the missing item model is one model");
        };
        let tinted = |count: usize| BakedNode::Model {
            model,
            tints: vec![
                TintSource::Grass {
                    temperature: 0.5,
                    downfall: 0.5,
                };
                count
            ],
        };
        let layers = |count: usize| BakedNode::Composite(vec![tinted(0); count]);
        vec![
            ("zeta", "b", tinted(IconLayer::MAX_TINTS + 1)),
            ("beta", "c", layers(ItemIcon::MAX_LAYERS + 1)),
            ("alpha", "z", tinted(IconLayer::MAX_TINTS + 1)),
            ("pack", "middle_ok", tinted(1)),
            ("alpha", "a", layers(ItemIcon::MAX_LAYERS + 1)),
            ("beta", "a", tinted(IconLayer::MAX_TINTS + 1)),
            ("alpha", "m", layers(ItemIcon::MAX_LAYERS + 1)),
        ]
    }

    #[test]
    fn report_models_over_caps_returns_only_over_cap_keys_in_sorted_order() {
        let models = models_with(sample_nodes());
        let mut logged = Vec::new();
        report_models_over_caps(&models, |id| logged.push(id.to_owned()));
        assert_eq!(
            logged,
            [
                "alpha:a", "alpha:m", "alpha:z", "beta:a", "beta:c", "zeta:b",
            ]
        );
    }

    #[test]
    fn build_icon_meshes_runs_once_per_item_models_change() {
        let mut app = App::new();
        app.add_systems(
            Update,
            build_icon_meshes.run_if(resource_exists_and_changed::<ItemModels>),
        );
        app.insert_resource(models_with(sample_nodes()));
        app.update();
        let first_change = app.world().resource_ref::<IconMeshes>().last_changed();
        app.update();
        let idle_change = app.world().resource_ref::<IconMeshes>().last_changed();
        assert_eq!(first_change, idle_change);

        app.insert_resource(models_with(sample_nodes()));
        app.update();
        let second_change = app.world().resource_ref::<IconMeshes>().last_changed();
        assert_ne!(second_change, idle_change);
    }
}
