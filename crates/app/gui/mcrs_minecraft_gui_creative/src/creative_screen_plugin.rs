use crate::creative_inventory_clicks::CreativeInventoryClicksPlugin;
use crate::creative_item_tooltip::request_creative_item_tooltip;
use crate::creative_screen_draw::{
    CreativeLayer, CreativeTextTooltip, draw_creative_screen, rebuild_creative_text,
};
use crate::creative_screen_state::{CreativeScreenState, creative_figure};
use crate::creative_tab_content::CreativeInputs;
use crate::creative_tab_content::CreativeTabContent;
use crate::loaded_creative_report::LoadedCreativeReport;
use crate::saved_hotbars::{SavedHotbars, SavedHotbarsPlugin};
use bevy::ecs::system::SystemParam;
use bevy::input::keyboard::KeyboardInput;
use bevy::input::{ButtonState, InputSystems};
use bevy::prelude::*;
use bevy::time::Real;
use mcrs_minecraft_client_connection::ClientNetworkSystems;
use mcrs_minecraft_client_options::ClientOptions;
use mcrs_minecraft_client_player::PermissionLevel;
use mcrs_minecraft_client_session::LocalPlayer;
use mcrs_minecraft_creative_content::OperatorCondition;
use mcrs_minecraft_creative_geometry::CreativeGeometry;
use mcrs_minecraft_creative_geometry::CreativeTabKind;
use mcrs_minecraft_creative_report::CreativeReport;
use mcrs_minecraft_font::ClientLanguage;
use mcrs_minecraft_game_mode::Abilities;
use mcrs_minecraft_gui_atlas::StitchRequest;
use mcrs_minecraft_gui_atlas::StitchRequests;
use mcrs_minecraft_gui_container::container_screen::placed_at;
use mcrs_minecraft_gui_container::item_tooltip_plugin::ItemTooltipPlugin;
use mcrs_minecraft_gui_container::menu_background::background_request;
use mcrs_minecraft_gui_container::menu_item_tooltip::tooltip_sources_changed;
use mcrs_minecraft_gui_menu::capture_key;
use mcrs_minecraft_gui_scene::GuiPhase;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_scene::gui_clock;
use mcrs_minecraft_gui_scene::layer_stale;
use mcrs_minecraft_gui_screen::FigurePlacementSystems;
use mcrs_minecraft_gui_screen::InventoryClickSystems;
use mcrs_minecraft_gui_screen::ShowsFigure;
use mcrs_minecraft_gui_screen::TopScreen;
use mcrs_minecraft_gui_slots::redraws_on;
use mcrs_minecraft_gui_slots::slot_view_changed;
use mcrs_minecraft_inventory_client::CreativeScreen;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_tooltip::EnchantmentTooltips;
use mcrs_minecraft_registries::CurrentRegistries;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CreativeContentSystems;

pub struct CreativeScreenPlugin;

impl Plugin for CreativeScreenPlugin {
    fn build(&self, app: &mut App) {
        app.world_mut()
            .get_resource_or_init::<StitchRequests>()
            .extend(creative_stitch_requests());
        if !app.is_plugin_added::<ItemTooltipPlugin>() {
            app.add_plugins(ItemTooltipPlugin);
        }
        if !app.is_plugin_added::<SavedHotbarsPlugin>() {
            app.add_plugins(SavedHotbarsPlugin);
        }
        app.add_plugins(CreativeInventoryClicksPlugin)
            .insert_resource(LoadedCreativeReport::embedded())
            .init_resource::<CreativeTabContent>()
            .init_resource::<CreativeScreenState>()
            .init_resource::<CreativeTextTooltip>()
            .add_observer(open_creative_screen)
            .add_systems(
                PreUpdate,
                capture_search_keys
                    .after(InputSystems)
                    .run_if(resource_exists::<ButtonInput<KeyCode>>)
                    .run_if(any_with_component::<CreativeScreen>),
            )
            .add_systems(
                Update,
                (
                    rebuild_creative_content.run_if(creative_inputs_changed),
                    sync_saved_hotbars
                        .run_if(any_with_component::<CreativeScreen>)
                        .run_if(saved_hotbars_stale),
                    follow_creative_content
                        .run_if(resource_changed::<CreativeTabContent>)
                        .run_if(any_with_component::<CreativeScreen>),
                )
                    .chain()
                    .in_set(CreativeContentSystems)
                    .after(ClientNetworkSystems::Receive),
            )
            .configure_sets(Update, CreativeContentSystems.before(InventoryClickSystems))
            .add_systems(
                PostUpdate,
                sync_saved_hotbars
                    .before(FigurePlacementSystems)
                    .before(GuiPhase::Draw)
                    .run_if(any_with_component::<CreativeScreen>)
                    .run_if(saved_hotbars_stale),
            )
            .add_systems(
                PostUpdate,
                place_creative_figure
                    .in_set(FigurePlacementSystems)
                    .before(GuiPhase::Draw)
                    .run_if(
                        resource_exists::<GuiSize>.and_then(
                            any_match_filter::<Added<CreativeScreen>>
                                .or_else(resource_changed::<CreativeScreenState>)
                                .or_else(resource_changed::<GuiSize>),
                        ),
                    ),
            )
            .add_systems(
                PostUpdate,
                (
                    rebuild_creative_text
                        .before(draw_creative_screen)
                        .run_if(resource_exists_and_changed::<ClientLanguage>),
                    draw_creative_screen,
                    request_creative_item_tooltip
                        .after(draw_creative_screen)
                        .run_if(resource_exists::<ItemTable>)
                        .run_if(any_with_component::<CreativeScreen>),
                )
                    .chain()
                    .in_set(GuiPhase::Draw)
                    .run_if(
                        layer_stale::<CreativeLayer>()
                            .or_else(redraws_on::<(CreativeScreen, TopScreen, ShowsFigure)>)
                            .or_else(resource_changed::<CreativeScreenState>)
                            .or_else(resource_changed::<CreativeTabContent>)
                            .or_else(resource_changed::<CreativeTextTooltip>)
                            .or_else(tooltip_sources_changed)
                            .or_else(slot_view_changed()),
                    ),
            );
        app.world_mut().spawn(CreativeLayer);
    }
}

#[derive(SystemParam)]
struct CreativeSession<'w, 's> {
    registries: Option<Res<'w, CurrentRegistries>>,
    items: Option<Res<'w, ItemTable>>,
    enchantments: Res<'w, EnchantmentTooltips>,
    language: Option<Res<'w, ClientLanguage>>,
    options: Option<Res<'w, ClientOptions>>,
    player: Query<
        'w,
        's,
        (Option<&'static Abilities>, Option<&'static PermissionLevel>),
        With<LocalPlayer>,
    >,
}

impl CreativeSession<'_, '_> {
    fn operator(&self) -> OperatorCondition {
        let Ok((abilities, permission)) = self.player.single() else {
            return OperatorCondition::NotMet;
        };
        let creative = abilities.is_some_and(|abilities| abilities.instant_build);
        let gamemaster = permission.is_some_and(|level| *level >= PermissionLevel::GAMEMASTERS);
        let tab_on = self
            .options
            .as_ref()
            .is_some_and(|options| options.operator_items_tab);
        if creative && gamemaster && tab_on {
            OperatorCondition::Met
        } else {
            OperatorCondition::NotMet
        }
    }

    fn inputs_changed(&self, shown_operator: OperatorCondition) -> bool {
        let (Some(registries), Some(items)) = (&self.registries, &self.items) else {
            return false;
        };
        registries.is_changed()
            || items.is_changed()
            || self.enchantments.is_changed()
            || self
                .language
                .as_ref()
                .is_some_and(DetectChanges::is_changed)
            || self.operator() != shown_operator
    }

    fn build(&self, report: Option<&CreativeReport>) -> Option<CreativeTabContent> {
        let (Some(registries), Some(items)) = (&self.registries, &self.items) else {
            return None;
        };
        Some(CreativeTabContent::build(CreativeInputs {
            report,
            registries,
            items,
            enchantments: &self.enchantments,
            language: self.language.as_deref(),
            operator: self.operator(),
        }))
    }
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
fn creative_inputs_changed(session: CreativeSession, content: Res<CreativeTabContent>) -> bool {
    session.inputs_changed(content.operator())
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
fn saved_hotbars_stale(
    screen: Res<CreativeScreenState>,
    content: Res<CreativeTabContent>,
    saved: Res<SavedHotbars>,
    registries: Option<Res<CurrentRegistries>>,
    items: Option<Res<ItemTable>>,
) -> bool {
    screen.selected().kind() == CreativeTabKind::SavedHotbars
        && registries.is_some()
        && items.is_some()
        && (saved.needs_load()
            || (saved.is_loaded() && content.saved_hotbars_revision() != Some(saved.revision())))
}

fn sync_saved_hotbars(
    mut saved: ResMut<SavedHotbars>,
    registries: Option<Res<CurrentRegistries>>,
    items: Option<Res<ItemTable>>,
    mut content: ResMut<CreativeTabContent>,
    mut screen: ResMut<CreativeScreenState>,
) {
    let (Some(registries), Some(items)) = (registries, items) else {
        return;
    };
    saved.start_load();
    if !saved.is_loaded() {
        return;
    }
    let stacks = saved.tab_stacks(&registries, &items);
    content.set_saved_hotbars(saved.revision(), stacks);
    screen.content_changed(&content);
}

fn rebuild_creative_content(
    session: CreativeSession,
    report: Res<LoadedCreativeReport>,
    mut content: ResMut<CreativeTabContent>,
) {
    if let Some(built) = session.build(report.0.as_ref()) {
        *content = built;
    }
}

pub(crate) fn place_creative_figure(
    size: Res<GuiSize>,
    (state, content): (Res<CreativeScreenState>, Res<CreativeTabContent>),
    mut screens: Query<&mut ShowsFigure, With<CreativeScreen>>,
) {
    let origin = state.geometry(*size, &content).window().ivec2();
    let placement =
        creative_figure(state.selected().kind()).map(|placement| placed_at(placement, origin));
    for mut figure in &mut screens {
        figure.set_if_neq(ShowsFigure(placement));
    }
}

fn capture_search_keys(
    screen: Res<CreativeScreenState>,
    mut keyboard: MessageReader<KeyboardInput>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
) {
    if screen.selected().kind() != CreativeTabKind::Search {
        keyboard.clear();
        return;
    }
    for key in keyboard.read() {
        if key.state == ButtonState::Pressed {
            capture_key(&mut keys, key.key_code);
        }
    }
}

fn follow_creative_content(
    content: Res<CreativeTabContent>,
    mut screen: ResMut<CreativeScreenState>,
) {
    screen.content_changed(&content);
}

pub(crate) fn creative_stitch_requests() -> impl Iterator<Item = StitchRequest> {
    CreativeGeometry::sprites()
        .filter_map(StitchRequest::sprite)
        .chain(CreativeTabKind::backgrounds().filter_map(background_request))
}

pub(crate) fn open_creative_screen(
    _: On<Add<CreativeScreen>>,
    content: Res<CreativeTabContent>,
    time: Option<Res<Time<Real>>>,
    mut creative: ResMut<CreativeScreenState>,
) {
    creative.open(&content);
    if let Some(time) = time {
        creative.focus_search(gui_clock(&time));
    }
}
