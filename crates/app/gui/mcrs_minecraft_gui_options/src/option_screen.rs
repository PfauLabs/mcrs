use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::time::Real;
use mcrs_minecraft_client_options::ClientOptions;
use mcrs_minecraft_client_widget::{GuiInput, Widget};
use mcrs_minecraft_font::{ClientLanguage, Font};
use mcrs_minecraft_gui_geometry::GuiExtent;
use mcrs_minecraft_gui_menu::{Menu, MenuEvent, MenuEventKind, modifiers};
use mcrs_minecraft_gui_scene::{GuiPointer, GuiSize, gui_clock};
use mcrs_minecraft_gui_screen::ScreenStack;
use mcrs_minecraft_widget_kernel::{KeyModifiers, WidgetEvent, WidgetId};

use crate::option_toggle::OptionToggle;

#[derive(Clone, Copy)]
pub(crate) struct OptionLayout<'a> {
    pub(crate) language: &'a ClientLanguage,
    pub(crate) font: &'a Font,
    pub(crate) options: &'a ClientOptions,
    pub(crate) max_gui_scale: u32,
}

#[derive(Clone, Copy)]
pub(crate) struct OptionInput {
    pub(crate) max_gui_scale: u32,
    pub(crate) modifiers: KeyModifiers,
}

pub(crate) trait OptionScreen: Component {
    const DONE: WidgetId;
    const TOGGLES: &'static [OptionToggle];

    fn menu(layout: OptionLayout, extent: GuiExtent, input: GuiInput) -> Option<Menu>;

    fn write_option(_options: &mut ClientOptions, _widget: &Widget, _input: OptionInput) {}

    fn open(_widget: WidgetId, _commands: Commands) -> bool {
        false
    }
}

#[derive(SystemParam)]
pub(crate) struct OptionSource<'w> {
    size: Res<'w, GuiSize>,
    pointer: Res<'w, GuiPointer>,
    options: Res<'w, ClientOptions>,
    language: Res<'w, ClientLanguage>,
    font: Res<'w, Font>,
    time: Res<'w, Time<Real>>,
}

impl OptionSource<'_> {
    fn layout(&self) -> OptionLayout<'_> {
        OptionLayout {
            language: &self.language,
            font: &self.font,
            options: &self.options,
            max_gui_scale: GuiSize::auto_scale(self.size.framebuffer).get(),
        }
    }

    fn pointer_input(&self) -> GuiInput {
        GuiInput::new(self.pointer.point())
    }

    fn now(&self) -> u64 {
        gui_clock(&self.time)
    }

    fn extent(&self) -> GuiExtent {
        GuiExtent::new(self.size.width, self.size.height)
    }

    fn rearranges(&self, menu: &Menu, extent: GuiExtent) -> bool {
        menu.widgets.screen() != extent
            || self.size.is_changed()
            || self.options.is_changed()
            || self.language.is_changed()
    }
}

fn opener_input(stack: &ScreenStack, menus: &Query<&mut Menu>, screen: Entity) -> Option<GuiInput> {
    let below = stack.index_of(screen)?.checked_sub(1)?;
    let opener = stack.iter().nth(below)?;
    menus.get(opener).ok().map(|menu| menu.widgets.input())
}

pub(crate) fn lay_out_option_screen<K: OptionScreen>(
    screens: Query<Entity, With<K>>,
    mut menus: Query<&mut Menu>,
    stack: Res<ScreenStack>,
    source: OptionSource,
    mut commands: Commands,
    mut events: Local<Vec<WidgetEvent>>,
) {
    let extent = source.extent();
    let layout = source.layout();
    for screen in &screens {
        if let Ok(mut menu) = menus.get_mut(screen) {
            if !source.rearranges(&menu, extent) {
                continue;
            }
            if let Some(built) = K::menu(layout, extent, menu.widgets.input()) {
                menu.rearrange(built);
            }
            continue;
        }
        let input = opener_input(&stack, &menus, screen).unwrap_or_else(|| source.pointer_input());
        let Some(mut built) = K::menu(layout, extent, input) else {
            continue;
        };
        built.widgets.focus_initial(None, source.now(), &mut events);
        events.clear();
        commands.entity(screen).try_insert(built);
    }
}

pub(crate) fn follow_option_screen<K: OptionScreen>(
    mut events: MessageReader<MenuEvent>,
    mut screens: Query<&mut Menu, With<K>>,
    mut options: ResMut<ClientOptions>,
    keys: Res<ButtonInput<KeyCode>>,
    size: Res<GuiSize>,
    mut commands: Commands,
    mut changes: Local<Vec<WidgetEvent>>,
) {
    let input = OptionInput {
        max_gui_scale: GuiSize::auto_scale(size.framebuffer).get(),
        modifiers: modifiers(&keys),
    };
    let mut next = *options;
    for event in events.read() {
        let Ok(mut menu) = screens.get_mut(event.screen) else {
            continue;
        };
        let leaves = match event.kind {
            MenuEventKind::Widget(change @ WidgetEvent::ValueChanged { .. }) => {
                changes.push(change);
                false
            }
            MenuEventKind::Widget(WidgetEvent::Activated { widget, .. }) if widget == K::DONE => {
                commands.entity(event.screen).try_despawn();
                true
            }
            MenuEventKind::Widget(WidgetEvent::Activated { widget, .. }) => {
                K::open(widget, commands.reborrow())
            }
            MenuEventKind::CloseRequested => true,
            MenuEventKind::Widget(_) | MenuEventKind::Confirmed => false,
            _ => false,
        };
        if leaves {
            menu.widgets.apply_deferred(u64::MAX, &mut changes);
        }
        for change in changes.drain(..) {
            let WidgetEvent::ValueChanged { widget } = change else {
                continue;
            };
            if let Some(toggle) = K::TOGGLES.iter().find(|toggle| toggle.id == widget) {
                toggle.flip(&mut next);
            } else if let Some(widget) = menu.widgets.get(widget) {
                K::write_option(&mut next, widget, input);
            }
        }
    }
    options.set_if_neq(next);
}
