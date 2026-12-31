use bevy::ecs::system::{StaticSystemParam, SystemParam, SystemParamItem};
use bevy::prelude::*;
use bevy::time::Real;
use mcrs_minecraft_client_widget::{GuiInput, Widget};
use mcrs_minecraft_font::{ClientLanguage, Font};
use mcrs_minecraft_gui_geometry::GuiExtent;
use mcrs_minecraft_gui_scene::GuiPointer;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_scene::gui_clock;
use mcrs_minecraft_gui_scene::{GuiPhase, GuiPointerSystems};
use mcrs_minecraft_gui_screen::despawn_without_entry;
use mcrs_minecraft_widget_kernel::WidgetEvent;

use crate::lays_out::{lays_out, spawned_without_menu};
use crate::menu::Menu;
use crate::menu_input_systems::MenuInputSystems;
use crate::widgets_of::widgets_of;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WidgetScreenLayoutSystems;

pub fn add_widget_screen<K: WidgetScreen>(app: &mut App) {
    app.configure_sets(
        PreUpdate,
        WidgetScreenLayoutSystems
            .after(GuiPointerSystems)
            .before(MenuInputSystems),
    )
    .add_observer(despawn_without_entry::<K>)
    .add_systems(
        PreUpdate,
        lay_out_widget_screen::<K>
            .run_if(lays_out::<K>())
            .in_set(WidgetScreenLayoutSystems),
    )
    .add_systems(
        PostUpdate,
        lay_out_widget_screen::<K>
            .run_if(spawned_without_menu::<K>())
            .before(GuiPhase::Draw),
    );
}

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

fn lay_out_widget_screen<K: WidgetScreen>(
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
