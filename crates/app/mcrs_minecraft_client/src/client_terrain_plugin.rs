use bevy::input::common_conditions::input_just_pressed;
use bevy::prelude::*;
use mcrs_minecraft_client_terrain::cave::CavePlugin;
use mcrs_minecraft_client_terrain::stream;
use mcrs_minecraft_client_terrain::terrain_debug_entry::TerrainDebugEntryPlugin;

use crate::config;
use mcrs_minecraft_client_entity_view::{ClientEntityRenderPlugin, NameTagPlugin, SignTextPlugin};

pub struct ClientTerrainPlugin {
    pub limits: config::TerrainLimits,
    pub cull_keys: CullKeys,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CullKeys {
    #[default]
    Bound,
    Unbound,
}

impl Plugin for ClientTerrainPlugin {
    fn build(&self, app: &mut App) {
        let knobs = config::Knobs::of(app);
        let (budget, uploads, cave) = knobs.terrain(self.limits);
        app.add_plugins(mcrs_minecraft_render::TerrainPlugin {
            budget: budget.clone(),
            uploads: uploads.clone(),
        })
        .add_plugins(mcrs_minecraft_render_probe::ProbePlugin {
            heat: knobs.gpu_hot(),
            timestamps: knobs.pass_timestamps(),
        })
        .add_plugins(mcrs_minecraft_gui_render::GuiItemsPlugin)
        .add_plugins(ClientEntityRenderPlugin)
        .add_plugins(SignTextPlugin)
        .add_plugins(NameTagPlugin)
        .insert_resource(mcrs_minecraft_render_terrain::Occlusion(knobs.occlusion()))
        .add_plugins(stream::StreamPlugin::new(
            budget,
            uploads,
            stream::MeshPacing {
                per_frame: knobs.mesh_per_frame(),
                in_flight: knobs.mesh_in_flight(),
            },
        ))
        .insert_resource(cave)
        .add_plugins(CavePlugin)
        .add_plugins(TerrainDebugEntryPlugin)
        .add_systems(
            Update,
            step_debug_view.run_if(input_just_pressed(KeyCode::F10)),
        );
        if self.cull_keys == CullKeys::Bound {
            app.add_systems(
                Update,
                toggle_culls.run_if(
                    input_just_pressed(KeyCode::KeyO).or_else(input_just_pressed(KeyCode::F8)),
                ),
            );
        }
        #[cfg(not(target_family = "wasm"))]
        app.add_plugins(mcrs_minecraft_client_terrain::title::TitlePanoramaPlugin);
    }
}

fn step_debug_view(
    keys: Res<ButtonInput<KeyCode>>,
    views: Res<mcrs_minecraft_render::DebugViews>,
    mut selected: ResMut<mcrs_minecraft_render::SelectedView>,
) {
    if keys.just_pressed(KeyCode::F10) {
        let back = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
        selected.set_if_neq(mcrs_minecraft_render::SelectedView(
            views.step(selected.0, back),
        ));
    }
}

fn toggle_culls(
    keys: Res<ButtonInput<KeyCode>>,
    mut occlusion: ResMut<mcrs_minecraft_render_terrain::Occlusion>,
    mut quad_cull: ResMut<mcrs_minecraft_render_terrain::QuadCull>,
) {
    if keys.just_pressed(KeyCode::KeyO) {
        occlusion.0 = !occlusion.0;
        info!(on = occlusion.0, "occlusion culling");
    }
    if keys.just_pressed(KeyCode::F8) {
        quad_cull.0 = !quad_cull.0;
        info!(on = quad_cull.0, "per-quad culling");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::InputPlugin;
    use bevy::input::keyboard::Key;
    use mcrs_minecraft_gui_fixtures::gui_test_app::{hold, release};
    use mcrs_minecraft_render::{DebugViews, SelectedView};

    #[test]
    fn f10_steps_forward_and_shift_f10_steps_back() {
        let mut views = DebugViews::default();
        let first = views.register("first");
        let second = views.register("second");
        let mut app = App::new();
        app.add_plugins(InputPlugin)
            .init_resource::<SelectedView>()
            .insert_resource(views)
            .add_systems(
                Update,
                step_debug_view.run_if(input_just_pressed(KeyCode::F10)),
            );
        let selected = |app: &App| app.world().resource::<SelectedView>().0;

        hold(&mut app, KeyCode::F10, Key::F10);
        assert_eq!(selected(&app), Some(first));
        release(&mut app, KeyCode::F10, Key::F10);
        hold(&mut app, KeyCode::F10, Key::F10);
        assert_eq!(selected(&app), Some(second));
        release(&mut app, KeyCode::F10, Key::F10);
        hold(&mut app, KeyCode::F10, Key::F10);
        assert_eq!(selected(&app), None);
        release(&mut app, KeyCode::F10, Key::F10);

        hold(&mut app, KeyCode::ShiftLeft, Key::Shift);
        hold(&mut app, KeyCode::F10, Key::F10);
        assert_eq!(selected(&app), Some(second));
    }
}
