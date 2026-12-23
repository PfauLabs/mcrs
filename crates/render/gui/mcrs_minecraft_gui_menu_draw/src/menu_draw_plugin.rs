use bevy::prelude::*;
use mcrs_minecraft_gui_menu::Menu;
use mcrs_minecraft_gui_scene::GuiPhase;
use mcrs_minecraft_gui_scene::layer_stale;
use mcrs_minecraft_gui_screen::TopScreen;
use mcrs_minecraft_gui_screen::WorldShown;

use crate::menu_draw::{MenuLayer, draw};

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MenuDrawSystems;

pub struct MenuDrawPlugin;

impl Plugin for MenuDrawPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PostUpdate,
            draw.in_set(GuiPhase::Draw).in_set(MenuDrawSystems).run_if(
                layer_stale::<MenuLayer>()
                    .or_else(any_match_filter::<Changed<Menu>>)
                    .or_else(any_component_removed::<Menu>)
                    .or_else(any_match_filter::<Added<TopScreen>>)
                    .or_else(resource_changed::<WorldShown>),
            ),
        );
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::time::Duration;

    use bevy::time::Real;
    use mcrs_minecraft_client_widget::{GuiInput, Widget, WidgetKind, Widgets};
    use mcrs_minecraft_edit_box::EditBox;
    use mcrs_minecraft_gui_fixtures::gui_test_assets::{ATLAS, GUI, corpus_font};
    use mcrs_minecraft_gui_geometry::{GuiPoint, GuiRect};
    use mcrs_minecraft_gui_scene::GuiLayer;
    use mcrs_minecraft_gui_scene::GuiQuad;
    use mcrs_minecraft_gui_scene::GuiSize;
    use mcrs_minecraft_gui_screen::GuiScreenPlugin;
    use mcrs_minecraft_gui_screen::ScreenEntry;
    use mcrs_minecraft_gui_screen::ScreenReplace;
    use mcrs_minecraft_widget_kernel::WidgetId;

    use super::*;

    const EDIT: WidgetId = WidgetId(1);

    fn edit_box_app() -> App {
        let mut app = App::new();
        app.add_plugins((GuiScreenPlugin, MenuDrawPlugin))
            .insert_resource(ATLAS.layout.clone())
            .insert_resource(corpus_font().clone())
            .insert_resource(GuiSize {
                width: GUI.width,
                height: GUI.height,
                scale: 1,
                framebuffer: UVec2::new(1280, 720),
            })
            .insert_resource(WorldShown::Hidden)
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Time<Real>>();
        let mut widgets = Widgets::new(GUI, GuiInput::new(GuiPoint::new(0, 0)));
        let kind = WidgetKind::EditBox(EditBox::default());
        let rect = GuiRect::new(10, 10, 150, 20);
        widgets
            .push(Widget::new(EDIT, rect, String::new(), kind))
            .unwrap();
        widgets.focus_initial(Some(EDIT), 0, &mut Vec::new());
        app.world_mut().spawn((
            ScreenEntry {
                replace: ScreenReplace::All,
            },
            MenuLayer,
            Menu::new(widgets),
        ));
        app
    }

    fn advance(app: &mut App, ms: u64) {
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .update_with_duration(Duration::from_millis(ms));
        app.update();
    }

    fn quads(app: &mut App) -> Vec<GuiQuad> {
        app.world_mut()
            .query_filtered::<&GuiLayer, With<MenuLayer>>()
            .single(app.world())
            .unwrap()
            .quads()
            .to_vec()
    }

    pub(crate) fn the_caret_of_a_focused_edit_box_blinks_without_any_input() {
        let mut app = edit_box_app();
        advance(&mut app, 0);
        let first = quads(&mut app);
        advance(&mut app, 300);
        let second = quads(&mut app);
        advance(&mut app, 300);
        let third = quads(&mut app);
        assert_ne!(first, second, "the caret goes off after 300 ms");
        assert_eq!(first, third, "the caret is on again after 600 ms");
    }
}
