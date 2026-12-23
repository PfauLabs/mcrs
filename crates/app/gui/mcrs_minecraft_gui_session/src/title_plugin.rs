use crate::title_draw::TitleLayer;
use crate::title_screen::{
    self, SingleplayerEntry, TitleScreen, accessibility_tooltip, title_screen,
};
use bevy::prelude::*;
use bevy::time::Real;
use mcrs_minecraft_client_session::LocalPlayer;
use mcrs_minecraft_client_widget::GuiInput;
use mcrs_minecraft_font::ClientLanguage;
use mcrs_minecraft_gui_geometry::GuiExtent;
use mcrs_minecraft_gui_menu::Menu;
use mcrs_minecraft_gui_menu::MenuEvent;
use mcrs_minecraft_gui_menu::MenuEventKind;
use mcrs_minecraft_gui_menu::MenuInputSystems;
use mcrs_minecraft_gui_menu::widgets_of;
use mcrs_minecraft_gui_menu::{lays_out, spawned_without_menu};
use mcrs_minecraft_gui_options::{AccessibilitySettingsScreen, OptionsScreen, VideoSettingsScreen};
use mcrs_minecraft_gui_scene::GuiPointer;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_scene::gui_clock;
use mcrs_minecraft_gui_scene::{GuiPhase, GuiPointerSystems};
use mcrs_minecraft_gui_screen::despawn_without_entry;
use mcrs_minecraft_gui_screen::{ScreenStack, TopScreen};
use mcrs_minecraft_widget_kernel::WidgetEvent;

pub struct TitlePlugin;

impl Plugin for TitlePlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(despawn_without_entry::<TitleScreen>)
            .add_systems(
                PreUpdate,
                (
                    lay_out_title_screen
                        .run_if(lays_out::<TitleScreen>())
                        .after(GuiPointerSystems)
                        .before(MenuInputSystems),
                    follow_title_screen
                        .run_if(on_message::<MenuEvent>)
                        .after(MenuInputSystems),
                    show_title_screen
                        .run_if(
                            resource_changed::<ScreenStack>
                                .or_else(any_component_removed::<LocalPlayer>),
                        )
                        .after(follow_title_screen),
                ),
            )
            .add_systems(
                PostUpdate,
                lay_out_title_screen
                    .run_if(spawned_without_menu::<TitleScreen>())
                    .before(GuiPhase::Draw),
            )
            .add_systems(
                Update,
                open_start_options.run_if(
                    resource_exists::<StartOptions>.and_then(any_match_filter::<Added<TopScreen>>),
                ),
            );
    }
}

pub(crate) fn follow_title_screen(
    mut events: MessageReader<MenuEvent>,
    titles: Query<(), With<TitleScreen>>,
    singleplayer: Option<Res<SingleplayerEntry>>,
    mut exit: MessageWriter<AppExit>,
    mut commands: Commands,
) {
    for event in events.read() {
        if !titles.contains(event.screen) {
            continue;
        }
        let MenuEventKind::Widget(WidgetEvent::Activated { widget, .. }) = event.kind else {
            continue;
        };
        match widget {
            title_screen::OPTIONS => {
                commands.spawn(OptionsScreen);
            }
            title_screen::ACCESSIBILITY => {
                commands.spawn(AccessibilitySettingsScreen);
            }
            title_screen::QUIT => {
                exit.write(AppExit::Success);
            }
            title_screen::SINGLEPLAYER => {
                if let Some(entry) = &singleplayer {
                    (entry.0)(commands.reborrow());
                }
            }
            _ => {}
        }
    }
}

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

#[cfg(test)]
pub(crate) mod tests {
    use mcrs_minecraft_gui_fixtures::gui_test_assets::GUI;
    use mcrs_minecraft_gui_scene::GuiSize;

    use super::*;
    use crate::session_test_app::session_app;
    use mcrs_minecraft_gui_fixtures::gui_test_app::click;

    pub(crate) fn a_click_in_a_resize_frame_hits_the_new_layout() {
        let mut app = session_app();
        let player = app
            .world_mut()
            .query_filtered::<Entity, With<LocalPlayer>>()
            .single(app.world())
            .unwrap();
        app.world_mut().despawn(player);
        app.update();
        app.world_mut()
            .resource_mut::<GuiSize>()
            .set_if_neq(GuiSize {
                width: GUI.width,
                height: 400,
                scale: 1,
                framebuffer: UVec2::new(GUI.width.unsigned_abs(), 400),
            });
        click(&mut app, 220, 205);
        assert_eq!(app.should_exit(), Some(AppExit::Success));
    }
}

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartOptions {
    Options,
    VideoSettings,
    AccessibilitySettings,
}

fn open_start_options(
    _title: Single<(), (With<TitleScreen>, With<TopScreen>)>,
    start: Res<StartOptions>,
    mut commands: Commands,
) {
    commands.spawn(OptionsScreen);
    match *start {
        StartOptions::Options => {}
        StartOptions::VideoSettings => {
            commands.spawn(VideoSettingsScreen);
        }
        StartOptions::AccessibilitySettings => {
            commands.spawn(AccessibilitySettingsScreen);
        }
    }
    commands.remove_resource::<StartOptions>();
}

pub fn show_title_screen(
    stack: Res<ScreenStack>,
    players: Query<(), With<LocalPlayer>>,
    titles: Query<(), With<TitleScreen>>,
    mut shown_before: Local<bool>,
    commands: Commands,
) {
    if !stack.is_empty() || !players.is_empty() || !titles.is_empty() {
        return;
    }
    let title = if *shown_before {
        TitleScreen::AGAIN
    } else {
        TitleScreen::FIRST
    };
    *shown_before = true;
    spawn_title_screen(commands, title);
}

pub fn spawn_title_screen(mut commands: Commands, title: TitleScreen) {
    commands.spawn((title, children![TitleLayer]));
}
