use core::convert::Infallible;
use mcrs_minecraft_gui_menu::{CursorGrab, grab};

use bevy::input::common_conditions::input_just_pressed;
use bevy::prelude::*;
use bevy::window::{CursorOptions, PrimaryWindow};
use mcrs_minecraft_client_connection::ClientNetworkSystems;
use mcrs_minecraft_client_session::{JoinedGame, LocalPlayer};
use mcrs_minecraft_engine_inventory_click::MenuTargets;
use mcrs_minecraft_engine_inventory_menu::{MenuTitle, Menus};
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_game_mode::Abilities;
use mcrs_minecraft_inventory_input::InventoryClientSet;
use mcrs_minecraft_inventory_menu::MenuLayout;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_menu_geometry::MenuGeometry;
use mcrs_minecraft_menu_key::menu_keys::MenuType;

use crate::click_state::{
    ClickOutputs, ClickState, FrameEnd, Gestures, INVENTORY, LocalStacks, OpenMenu, PendingInput,
    ScreenEvent, ScreenPointer, key_event, play_screen_event,
};
use crate::container_draw::{ContainerLayer, container_draw};
use crate::container_screen::{close_menu_screen, follow_open_menu, place_container_figure};
use crate::gesture_input::{GestureInput, MenuStacksView};
use crate::hover::NoGrid;
use crate::item_tooltip_plugin::ItemTooltipPlugin;
use crate::menu_item_tooltip::tooltip_sources_changed;
use crate::menu_screen::{RECIPE_BOOK_SPRITES, slot_sprites};
use crate::menu_screen_kind::ContainerScreen;
use crate::menu_screen_kind::{self, MenuScreenKind, MenuScreenMarkers, MenuScreens};
use mcrs_minecraft_gui_atlas::{StitchRequest, StitchRequests};
use mcrs_minecraft_gui_scene::GuiPhase;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_scene::layer_stale;
use mcrs_minecraft_gui_screen::FigurePlacementSystems;
use mcrs_minecraft_gui_screen::InventoryClickSystems;
use mcrs_minecraft_gui_screen::ScreenStack;
use mcrs_minecraft_gui_screen::ShowsFigure;
use mcrs_minecraft_gui_screen::TopScreen;
use mcrs_minecraft_gui_slots::MenuStacks;
use mcrs_minecraft_gui_slots::ShownDragPreview;
use mcrs_minecraft_gui_slots::redraws_on;
use mcrs_minecraft_gui_slots::slot_view_changed;

pub struct InventoryClicksPlugin;

impl Plugin for InventoryClicksPlugin {
    fn build(&self, app: &mut App) {
        MenuScreenKind::require_screen_entries(app);
        let mut requests = app.world_mut().get_resource_or_init::<StitchRequests>();
        requests.extend(container_backgrounds());
        requests.extend(slot_sprites().chain(RECIPE_BOOK_SPRITES));
        if !app.is_plugin_added::<ItemTooltipPlugin>() {
            app.add_plugins(ItemTooltipPlugin);
        }
        app.init_resource::<ShownDragPreview>()
            .init_resource::<PendingInput>()
            .add_systems(
                Update,
                (
                    open_inventory.run_if(input_just_pressed(INVENTORY)),
                    follow_open_menu,
                    follow_game_mode,
                    click_in_menu.run_if(menu_screen_kind::any_menu_screen),
                )
                    .chain()
                    .in_set(InventoryClickSystems)
                    .after(ClientNetworkSystems::Receive)
                    .before(InventoryClientSet::Predict),
            )
            .add_observer(close_menu_screen)
            .add_observer(menu_screen_kind::leave_stack_with_kind)
            .add_observer(menu_screen_kind::lose_kind_with_entry)
            .add_observer(restart_on_open)
            .add_observer(restart_on_close)
            .add_observer(restart_when_covered)
            .add_systems(
                PostUpdate,
                (
                    place_container_figure
                        .in_set(FigurePlacementSystems)
                        .before(GuiPhase::Draw)
                        .run_if(
                            resource_exists::<GuiSize>.and_then(
                                any_match_filter::<Added<ContainerScreen>>
                                    .or_else(resource_changed::<GuiSize>),
                            ),
                        ),
                    (
                        container_draw,
                        crate::menu_item_tooltip::request_menu_item_tooltip
                            .run_if(resource_exists::<ItemTable>)
                            .run_if(not(MenuScreenKind::Creative.on_any_menu())),
                    )
                        .chain()
                        .in_set(GuiPhase::Draw)
                        .run_if(
                            layer_stale::<ContainerLayer>()
                                .or_else(
                                    redraws_on::<(
                                        ContainerScreen,
                                        TopScreen,
                                        ShowsFigure,
                                        MenuTitle,
                                    )>,
                                )
                                .or_else(tooltip_sources_changed)
                                .or_else(slot_view_changed()),
                        ),
                ),
            );
        app.world_mut().spawn(ContainerLayer);
    }
}

fn container_backgrounds() -> impl Iterator<Item = StitchRequest> {
    MenuType::ALL
        .iter()
        .filter_map(|kind| MenuLayout::of(*kind))
        .chain([MenuLayout::INVENTORY])
        .filter_map(|layout| MenuGeometry::of_layout(&layout))
        .flat_map(|geometry| geometry.background())
        .filter_map(|part| StitchRequest::background(part.texture))
}

fn restart_on_open(
    event: On<Add<MenuScreenMarkers>>,
    screens: MenuScreens,
    mut input: ResMut<PendingInput>,
) {
    if !screens.swaps(event.entity) {
        input.set_if_neq(PendingInput::Stale);
    }
}

fn restart_on_close(
    event: On<Remove<MenuScreenMarkers>>,
    screens: MenuScreens,
    mut input: ResMut<PendingInput>,
    mut drag_preview: ResMut<ShownDragPreview>,
) {
    if !screens.swaps(event.entity) {
        input.set_if_neq(PendingInput::Stale);
    }
    drag_preview.set_if_neq(ShownDragPreview::default());
}

fn restart_when_covered(
    event: On<Remove<TopScreen>>,
    screens: MenuScreens,
    mut input: ResMut<PendingInput>,
) {
    if screens.contains(event.entity) {
        input.set_if_neq(PendingInput::Stale);
    }
}

fn open_inventory(
    stack: Res<ScreenStack>,
    joined: Query<(), With<JoinedGame>>,
    player: Query<(&Menus, Option<&Abilities>), With<LocalPlayer>>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
    mut commands: Commands,
) {
    if !stack.is_empty() || joined.is_empty() {
        return;
    }
    let Ok((menus, abilities)) = player.single() else {
        return;
    };
    let Some(menu) = menus.open() else {
        return;
    };
    MenuScreenKind::of(menus, abilities).open(commands.entity(menu));
    grab(&mut cursor, CursorGrab::Free);
}

fn follow_game_mode(
    players: Populated<(&Menus, &Abilities), (With<LocalPlayer>, Changed<Abilities>)>,
    screens: MenuScreens,
    mut commands: Commands,
) {
    for (menus, abilities) in &players {
        let (Some(shown), Some(menu)) = (screens.shown(menus), menus.open()) else {
            continue;
        };
        let wanted = MenuScreenKind::of(menus, Some(abilities));
        if shown != wanted {
            wanted.swap_to(commands.entity(menu));
        }
    }
}

fn click_in_menu(
    mut gestures: Gestures,
    pointer: ScreenPointer,
    stacks: LocalStacks,
    mut items: Option<Stacks>,
    mut world_and_outputs: ParamSet<(Option<MenuTargets>, ClickOutputs)>,
    mut state: Local<ClickState<ScreenEvent>>,
    mut menu_stacks: Local<MenuStacks>,
) {
    match stacks.clicked() {
        Some(MenuScreenKind::Container) => {}
        Some(MenuScreenKind::Creative) => {
            state.reset(&mut gestures);
            return;
        }
        None => {
            state.reset(&mut gestures);
            return;
        }
    }
    if state.restart_if_stale(&mut gestures, &mut world_and_outputs.p1()) {
        return;
    }
    if state.is_idle(&gestures) {
        return;
    }
    let open = stacks.open_menu();
    let hover = pointer.hover(open.and_then(OpenMenu::geometry));
    state.collect(&mut gestures, hover, |input| key_event(input.key_code));
    gestures.skip_wheel();
    let motion = state.move_pointer(&pointer);
    let end: FrameEnd<Infallible> = match open {
        Some(open) => {
            stacks.collect_stacks(open, &mut menu_stacks);
            let mut targets = world_and_outputs.p0();
            let view = open.read_targets(targets.as_mut(), None);
            let menu = MenuStacksView {
                stacks: &menu_stacks,
                targets: view.as_ref(),
                items: items.as_mut(),
            };
            state.run_frame(
                open,
                menu,
                |frame, viewer, sent| GestureInput {
                    frame,
                    viewer,
                    grid: None::<NoGrid>,
                    creative_area: None,
                    sent,
                },
                hover,
                Some(motion),
                play_screen_event,
            )
        }
        None => state.drain_without_menu(),
    };
    state.finish(end, &stacks, &mut world_and_outputs.p1());
}

#[cfg(test)]
mod tests {
    use bevy::input::InputPlugin;
    use bevy::input::keyboard::Key;
    use bevy::time::Real;
    use bevy::window::CursorGrabMode;
    use mcrs_minecraft_engine_inventory_menu::MenuOf;
    use mcrs_minecraft_game_mode::GameMode;
    use mcrs_minecraft_gui_fixtures::gui_test_app;
    use mcrs_minecraft_gui_scene::GuiPointer;
    use mcrs_minecraft_gui_screen::{EscapeRule, GuiScreenPlugin, ScreenEntry, ScreenReplace};
    use mcrs_minecraft_inventory_input::MenuInput;
    use mcrs_minecraft_player_holders::PlayerHolders;

    use super::*;

    fn key_app() -> App {
        let mut app = App::new();
        app.add_plugins((InputPlugin, GuiScreenPlugin))
            .add_systems(Update, (open_inventory, follow_game_mode).chain());
        app.world_mut().spawn(JoinedGame {
            player_id: 1,
            dimensions: Vec::new(),
        });
        app.world_mut().spawn((
            PrimaryWindow,
            CursorOptions {
                grab_mode: CursorGrabMode::Locked,
                ..default()
            },
        ));
        let player = (app.world_mut())
            .spawn((LocalPlayer, Abilities::new(GameMode::Survival)))
            .id();
        app.world_mut().spawn(MenuOf(player));
        app
    }

    fn click_app() -> App {
        let mut app = key_app();
        app.init_resource::<PendingInput>()
            .init_resource::<ShownDragPreview>()
            .init_resource::<GuiSize>()
            .init_resource::<GuiPointer>()
            .init_resource::<Time<Real>>()
            .add_message::<MenuInput>()
            .add_observer(restart_on_open)
            .add_observer(restart_on_close)
            .add_observer(restart_when_covered)
            .add_systems(Update, click_in_menu.after(follow_game_mode));
        let player = app
            .world_mut()
            .query_filtered::<Entity, With<LocalPlayer>>()
            .single(app.world())
            .unwrap();
        app.world_mut().entity_mut(player).insert(PlayerHolders {
            cursor: Entity::PLACEHOLDER,
            craft_grid: Entity::PLACEHOLDER,
            craft_result: Entity::PLACEHOLDER,
        });
        app
    }

    fn clicked(app: &mut App) -> Option<MenuScreenKind> {
        app.world_mut()
            .run_system_cached(|stacks: LocalStacks| stacks.clicked())
            .unwrap()
    }

    fn shown(app: &mut App) -> Option<MenuScreenKind> {
        app.world_mut()
            .run_system_cached(
                |players: Query<&Menus, With<LocalPlayer>>, screens: MenuScreens| {
                    screens.shown(players.single().ok()?)
                },
            )
            .unwrap()
    }

    fn press_e(app: &mut App) -> (Option<MenuScreenKind>, CursorGrabMode) {
        gui_test_app::press(app, KeyCode::KeyE, Key::Character("e".into()), None);
        let grab_mode = app
            .world_mut()
            .query::<&CursorOptions>()
            .single(app.world())
            .unwrap()
            .grab_mode;
        (shown(app), grab_mode)
    }

    #[test]
    fn e_opens_the_inventory() {
        let mut app = key_app();
        assert_eq!(
            press_e(&mut app),
            (Some(MenuScreenKind::Container), CursorGrabMode::None)
        );
    }

    #[test]
    fn e_does_nothing_before_the_join() {
        let mut app = key_app();
        let joined = app
            .world_mut()
            .query_filtered::<Entity, With<JoinedGame>>()
            .single(app.world())
            .unwrap();
        app.world_mut().despawn(joined);
        assert_eq!(press_e(&mut app), (None, CursorGrabMode::Locked));
    }

    #[test]
    fn the_open_inventory_follows_a_game_mode_change() {
        let mut app = key_app();
        press_e(&mut app);
        let (player, menu) = app
            .world_mut()
            .query_filtered::<(Entity, &Menus), With<LocalPlayer>>()
            .single(app.world())
            .map(|(player, menus)| (player, menus.open().unwrap()))
            .unwrap();
        for (mode, kind) in [
            (GameMode::Creative, MenuScreenKind::Creative),
            (GameMode::Survival, MenuScreenKind::Container),
        ] {
            app.world_mut()
                .entity_mut(player)
                .insert(Abilities::new(mode));
            app.update();
            assert_eq!(shown(&mut app), Some(kind), "{mode:?}");
            let stack: Vec<Entity> = app.world().resource::<ScreenStack>().iter().collect();
            assert_eq!(stack, [menu], "the swap keeps one entry of the menu");
            let screen = app.world().entity(menu);
            assert!(screen.contains::<TopScreen>(), "the menu stays on top");
            assert_eq!(screen.get::<EscapeRule>(), Some(&EscapeRule::Refuse));
        }
    }

    #[test]
    fn a_replaced_or_closed_inventory_leaves_the_stack_and_keeps_its_menu() {
        enum Close {
            Replace,
            Kind,
        }
        for (case, close) in [("replace", Close::Replace), ("close", Close::Kind)] {
            let mut app = key_app();
            app.add_observer(menu_screen_kind::leave_stack_with_kind)
                .add_observer(menu_screen_kind::lose_kind_with_entry);
            press_e(&mut app);
            let menu = app.world().resource::<ScreenStack>().top().unwrap();
            match close {
                Close::Replace => {
                    app.world_mut().spawn(ScreenEntry {
                        replace: ScreenReplace::All,
                    });
                }
                Close::Kind => {
                    MenuScreenKind::close(app.world_mut().commands().entity(menu));
                    app.world_mut().flush();
                }
            }
            let screen = app.world().entity(menu);
            assert!(!screen.contains::<ContainerScreen>(), "{case}: the kind");
            assert!(!screen.contains::<ScreenEntry>(), "{case}: the entry");
            assert!(!screen.contains::<ShowsFigure>(), "{case}: the figure");
            let stack = app.world().resource::<ScreenStack>();
            assert_eq!(stack.index_of(menu), None, "{case}: the stack");
        }
    }

    #[test]
    fn a_covered_inventory_takes_no_clicks_and_restarts_its_input_when_it_returns() {
        let mut app = click_app();
        press_e(&mut app);
        let pending = |app: &App| *app.world().resource::<PendingInput>();
        assert_eq!(clicked(&mut app), Some(MenuScreenKind::Container));
        assert_eq!(pending(&app), PendingInput::Live, "the open inventory");
        let cover = app.world_mut().spawn(ScreenEntry::default()).id();
        app.update();
        assert_eq!(clicked(&mut app), None, "the covered inventory");
        assert_eq!(pending(&app), PendingInput::Stale, "the covered inventory");
        app.world_mut().despawn(cover);
        assert_eq!(clicked(&mut app), Some(MenuScreenKind::Container));
        assert_eq!(pending(&app), PendingInput::Stale, "the returned inventory");
        app.update();
        assert_eq!(pending(&app), PendingInput::Live, "after one frame on top");
    }
}
