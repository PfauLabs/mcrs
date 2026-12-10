use bevy::prelude::*;
use bevy::time::Real;
use mcrs_minecraft_client_options::ClientOptions;
use mcrs_minecraft_client_widget::GuiInput;
use mcrs_minecraft_font::{ClientLanguage, Font};
use mcrs_minecraft_gui_geometry::GuiExtent;
use mcrs_minecraft_gui_menu::{Menu, widgets_of};
use mcrs_minecraft_gui_scene::{GuiPointer, GuiSize, gui_clock};
use mcrs_minecraft_gui_screen::{TopScreen, WorldShown};
use mcrs_minecraft_widget_kernel::WidgetEvent;

use crate::select_world_screen::{self, SelectWorldScreen, select_world_screen};

fn select_world_menu(
    extent: GuiExtent,
    input: GuiInput,
    language: &ClientLanguage,
    font: &Font,
) -> Option<Menu> {
    let (widgets, hint) = select_world_screen(extent, language, font)?;
    let mut menu = Menu::new(widgets_of(extent, input, widgets)?);
    menu.hints = vec![hint];
    Some(menu)
}

pub(crate) fn lay_out_select_world(
    mut screens: Query<
        (
            Entity,
            Option<&mut Menu>,
            Has<TopScreen>,
            Option<Ref<TopScreen>>,
        ),
        With<SelectWorldScreen>,
    >,
    (size, pointer, time): (Res<GuiSize>, Res<GuiPointer>, Res<Time<Real>>),
    (language, font): (Res<ClientLanguage>, Res<Font>),
    (options, world): (Res<ClientOptions>, Res<WorldShown>),
    mut commands: Commands,
    mut events: Local<Vec<WidgetEvent>>,
) {
    let extent = GuiExtent::new(size.width, size.height);
    for (screen, menu, is_top, top) in &mut screens {
        if !is_top {
            continue;
        }
        let returned = top.is_some_and(|top| top.is_added())
            && menu.as_ref().is_none_or(|menu| !menu.is_added());
        let input = menu.as_ref().map_or_else(
            || GuiInput::new(pointer.point()),
            |menu| menu.widgets.input(),
        );
        let Some(mut built) = select_world_menu(extent, input, &language, &font) else {
            continue;
        };
        match menu {
            Some(mut menu) if !returned => {
                if menu.widgets.screen() != extent
                    || options.is_changed()
                    || language.is_changed()
                    || world.is_changed()
                {
                    menu.rearrange(built);
                }
            }
            _ => {
                built.widgets.focus_initial(
                    Some(select_world_screen::SEARCH),
                    gui_clock(&time),
                    &mut events,
                );
                events.clear();
                commands.entity(screen).try_insert(built);
            }
        }
    }
}
