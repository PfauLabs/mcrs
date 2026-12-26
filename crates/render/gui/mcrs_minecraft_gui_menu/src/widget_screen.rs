use bevy::ecs::system::{StaticSystemParam, SystemParam, SystemParamItem};
use bevy::prelude::*;
use bevy::time::Real;
use mcrs_minecraft_client_widget::{GuiInput, Widget};
use mcrs_minecraft_font::{ClientLanguage, Font};
use mcrs_minecraft_gui_geometry::GuiExtent;
use mcrs_minecraft_gui_scene::GuiPointer;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_scene::gui_clock;
use mcrs_minecraft_widget_kernel::WidgetEvent;

use crate::menu::Menu;
use crate::widgets_of::widgets_of;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rearrange {
    Rebuild,
    KeepWidgets,
}

pub trait WidgetScreen: Component {
    type Source: SystemParam;

    const REARRANGE: Rearrange = Rearrange::Rebuild;

    fn build_widgets(
        &self,
        extent: GuiExtent,
        language: &ClientLanguage,
        font: &Font,
        source: &SystemParamItem<'_, '_, Self::Source>,
    ) -> Option<impl IntoIterator<Item = Widget>>;
}

pub fn lay_out_widget_screen<K: WidgetScreen>(
    mut screens: Query<(Entity, &K, Option<&mut Menu>)>,
    (size, pointer, time): (Res<GuiSize>, Res<GuiPointer>, Res<Time<Real>>),
    (language, font): (Res<ClientLanguage>, Res<Font>),
    source: StaticSystemParam<K::Source>,
    mut commands: Commands,
    mut events: Local<Vec<WidgetEvent>>,
) {
    let extent = GuiExtent::new(size.width, size.height);
    for (screen, kind, shown) in &mut screens {
        let input = shown.as_ref().map_or_else(
            || GuiInput::new(pointer.point()),
            |menu| menu.widgets.input(),
        );
        let Some(widgets) = kind
            .build_widgets(extent, &language, &font, &source)
            .and_then(|widgets| widgets_of(extent, input, widgets))
        else {
            continue;
        };
        let mut built = Menu::new(widgets);
        if K::REARRANGE == Rearrange::KeepWidgets
            && let Some(mut shown) = shown
        {
            shown.rearrange(built);
            continue;
        }
        built
            .widgets
            .focus_initial(None, gui_clock(&time), &mut events);
        events.clear();
        commands.entity(screen).try_insert(built);
    }
}
