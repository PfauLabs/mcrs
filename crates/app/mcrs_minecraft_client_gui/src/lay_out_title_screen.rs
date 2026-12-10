use bevy::prelude::*;
use bevy::time::Real;
use mcrs_minecraft_client_widget::GuiInput;
use mcrs_minecraft_font::ClientLanguage;
use mcrs_minecraft_gui_geometry::GuiExtent;
use mcrs_minecraft_gui_scene::GuiPointer;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_scene::gui_clock;
use mcrs_minecraft_gui_screen::TopScreen;
use mcrs_minecraft_widget_kernel::WidgetEvent;

use crate::title_screen::{
    self, SingleplayerEntry, TitleScreen, accessibility_tooltip, title_screen,
};
use mcrs_minecraft_gui_menu::Menu;
use mcrs_minecraft_gui_menu::widgets_of;

#[cfg_attr(mcrs_lint, mcrs::alloc_sites(2))]
pub(crate) fn lay_out_title_screen(
    screens: Query<(Entity, &TitleScreen, Option<&Menu>, Option<Ref<TopScreen>>)>,
    (size, pointer, time): (Res<GuiSize>, Res<GuiPointer>, Res<Time<Real>>),
    language: Res<ClientLanguage>,
    singleplayer: Option<Res<SingleplayerEntry>>,
    mut commands: Commands,
    mut events: Local<Vec<WidgetEvent>>,
) {
    let extent = GuiExtent::new(size.width, size.height);
    for (screen, title, shown, top) in &screens {
        let returned = top.is_some_and(|top| top.is_added());
        let (input, focus) = match shown {
            None => (GuiInput::new(pointer.point()), title.initial_focus()),
            Some(menu) => (
                menu.widgets.input(),
                returned.then(|| menu.widgets.focused()).flatten(),
            ),
        };
        let mut widgets = title_screen(extent, &language);
        for widget in &mut widgets {
            if widget.id() == title_screen::SINGLEPLAYER {
                widget.active = singleplayer.is_some();
            }
        }
        let Some(widgets) = widgets_of(extent, input, widgets) else {
            continue;
        };
        let mut built = Menu::new(widgets);
        built.tooltips = vec![accessibility_tooltip(&language)];
        built.icons = vec![title_screen::ACCESSIBILITY_ICON];
        built
            .widgets
            .focus_initial(focus, gui_clock(&time), &mut events);
        events.clear();
        commands.entity(screen).try_insert(built);
    }
}
