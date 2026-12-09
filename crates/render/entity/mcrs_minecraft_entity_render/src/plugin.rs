use bevy::core_pipeline::schedule::Core3d;
use bevy::prelude::*;
use bevy::render::renderer::{RenderAdapter, RenderDevice};
use bevy::render::{ExtractSchedule, Render, RenderApp, RenderSystems};
use mcrs_minecraft_entity_gpu::passes_fit;
use mcrs_minecraft_entity_view::{EntityPasses, entity_passes};
use mcrs_minecraft_render_frame::{RenderPath, WorldPass};

use crate::render_world::{
    EntityRenderState, draw_entities, extract_entities, figure_requested, prepare_entities,
    run_figure_view,
};

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct FigureViewSystems;

pub struct EntityRenderPlugin;

impl Plugin for EntityRenderPlugin {
    fn build(&self, app: &mut App) {
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .init_resource::<EntityRenderState>()
            .add_systems(ExtractSchedule, extract_entities.run_if(entity_passes))
            .add_systems(
                Render,
                prepare_entities
                    .in_set(RenderSystems::Prepare)
                    .run_if(entity_passes),
            )
            .add_systems(
                Core3d,
                (
                    draw_entities
                        .in_set(WorldPass::Entities)
                        .run_if(entity_passes),
                    run_figure_view.in_set(FigureViewSystems),
                ),
            )
            .configure_sets(
                Core3d,
                FigureViewSystems
                    .after(WorldPass::Entities)
                    .run_if(entity_passes)
                    .run_if(figure_requested),
            );
    }

    fn finish(&self, app: &mut App) {
        let world = app.world();
        let passes = if let (Some(device), Some(adapter)) = (
            world.get_resource::<RenderDevice>(),
            world.get_resource::<RenderAdapter>(),
        ) {
            RenderPath::of(device, adapter).is_full() && passes_fit(&device.limits())
        } else {
            warn!("the entity plugin finished before the renderer: entities are not drawn");
            false
        };
        if !passes {
            info!("this device draws no entity: it cannot bind the entity passes");
        }
        app.insert_resource(EntityPasses(passes));
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app.insert_resource(EntityPasses(passes));
        }
    }
}
