use bevy::prelude::{Commands, Component, Resource, children, *};
use bevy::time::Real;
use mcrs_minecraft_client_local_world::{CreateWorld, ReadWorldList, WorldStoreFailed, WorldTypes};
use mcrs_minecraft_client_options::ClientOptions;
use mcrs_minecraft_client_widget::{
    GuiInput, TooltipDelay, Widget, WidgetKind, WidgetValue, Widgets,
};
use mcrs_minecraft_edit_box::{EditBox, HINT_COLOR, LengthUnit};
use mcrs_minecraft_font::{ClientLanguage, Font, Span};
use mcrs_minecraft_gui_geometry::{GuiExtent, GuiRect};
use mcrs_minecraft_gui_layout::{Child, Grid, GridChild, LayoutCell, Stack, text_line_extent};
use mcrs_minecraft_gui_menu::{
    Menu, MenuEvent, MenuEventKind, MenuSeparators, WidgetHint, WidgetTooltip, option_caption,
    widgets_of,
};
use mcrs_minecraft_gui_menu_draw::MenuLayer;
use mcrs_minecraft_gui_scene::{GuiPointer, GuiSize, gui_clock};
use mcrs_minecraft_gui_screen::{
    BackdropInset, EscapeRule, ScreenEntry, ScreenReplace, TopScreen, WorldShown,
};
use mcrs_minecraft_gui_session::{
    DisconnectReason, DisconnectedScreen, MessageLayer, PreparesWorldCreation, Reason,
    ScreenMessage, WorldScreen, spawn_message_screen,
};
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_save::{NewWorld, NewWorldMode};
use mcrs_minecraft_widget_kernel::{CycleButton, Tab, TabBar, WidgetEvent, WidgetId};
use std::hash::{BuildHasher, Hasher, RandomState};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CreateWorldParent {
    SelectWorld,
    Title,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
#[require(
    ScreenEntry,
    EscapeRule = EscapeRule::Refuse,
    MenuLayer,
    PreparesWorldCreation,
    WorldScreen = WorldScreen::List
)]
pub(crate) struct CreateWorldScreen {
    pub(crate) parent: CreateWorldParent,
}

pub(crate) fn spawn_create_world_screen(mut commands: Commands, parent: CreateWorldParent) {
    let replace = match parent {
        CreateWorldParent::SelectWorld => ScreenReplace::None,
        CreateWorldParent::Title => ScreenReplace::All,
    };
    commands.spawn((
        CreateWorldScreen { parent },
        ScreenEntry { replace },
        children![MessageLayer],
    ));
}

pub(crate) const TABS: WidgetId = WidgetId(0);
pub(crate) const NAME_LABEL: WidgetId = WidgetId(1);
pub(crate) const NAME: WidgetId = WidgetId(2);
pub(crate) const GAME_MODE: WidgetId = WidgetId(3);
pub(crate) const WORLD_TYPE: WidgetId = WidgetId(4);
pub(crate) const SEED_LABEL: WidgetId = WidgetId(5);
pub(crate) const SEED: WidgetId = WidgetId(6);
pub(crate) const CREATE: WidgetId = WidgetId(7);
pub(crate) const CANCEL: WidgetId = WidgetId(8);

const TAB_WIDGETS: [[WidgetId; 3]; 2] = [
    [NAME_LABEL, NAME, GAME_MODE],
    [WORLD_TYPE, SEED_LABEL, SEED],
];

const GAME_MODES: [(NewWorldMode, &str); 3] = [
    (NewWorldMode::Survival, "survival"),
    (NewWorldMode::Hardcore, "hardcore"),
    (NewWorldMode::Creative, "creative"),
];
const DEFAULT_WORLD_TYPE: &str = "minecraft:normal";
const AMPLIFIED: &str = "minecraft:amplified";

const FOOTER_HEIGHT: i32 = 33;
const FOOTER_LINE: i32 = 35;
const FOOTER_ROW_TOP: i32 = 26;
const FOOTER_GAP: i32 = 8;
const ROW_GAP: i32 = 8;
const LABEL_GAP: i32 = 4;
const WORLD_COLUMN_GAP: i32 = 10;
const MAX_LENGTH: usize = 32;
const FOOTER_BUTTON: GuiExtent = GuiExtent::new(150, 20);
const NAME_BOX: GuiExtent = GuiExtent::new(208, 20);
const GAME_ROW: GuiExtent = GuiExtent::new(210, 20);
const HALF_ROW: GuiExtent = GuiExtent::new(150, 20);
const SEED_BOX: GuiExtent = GuiExtent::new(308, 20);
const SWITCHES: GuiExtent = GuiExtent::new(310, 48);

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct NewWorldForm {
    pub(crate) game_mode: NewWorldMode,
    pub(crate) world_type: Option<usize>,
    pub(crate) random_seed: i64,
}

impl NewWorldForm {
    pub(crate) fn opened(elapsed: Duration) -> Self {
        Self {
            random_seed: random_seed(elapsed),
            ..Self::default()
        }
    }

    pub(crate) fn seed_emptied(&mut self, elapsed: Duration) {
        self.random_seed = random_seed(elapsed);
    }

    fn world_type_index(&self, types: &[ResourceLocationBuf]) -> usize {
        self.world_type
            .or_else(|| {
                types
                    .iter()
                    .position(|preset| *preset == DEFAULT_WORLD_TYPE)
            })
            .unwrap_or(0)
    }

    pub(crate) fn write(&mut self, widget: &Widget) {
        let Some(WidgetValue::Choice(index)) = widget.value() else {
            return;
        };
        match widget.id() {
            GAME_MODE => {
                if let Some((mode, _)) = GAME_MODES.get(index) {
                    self.game_mode = *mode;
                }
            }
            WORLD_TYPE => self.world_type = Some(index),
            _ => {}
        }
    }

    pub(crate) fn new_world(
        &self,
        widgets: &Widgets,
        types: &[ResourceLocationBuf],
    ) -> Option<NewWorld> {
        Some(NewWorld {
            name: edit_text(widgets, NAME)?.to_owned(),
            game_mode: self.game_mode,
            world_type: types.get(self.world_type_index(types))?.clone(),
            seed_text: edit_text(widgets, SEED)?.to_owned(),
            random_seed: self.random_seed,
        })
    }
}

struct Choice {
    name_key: &'static str,
    cycle: Option<CycleButton>,
    value_key: Option<String>,
    info_key: Option<String>,
}

impl Choice {
    fn game_mode(form: &NewWorldForm) -> Self {
        let index = GAME_MODES
            .iter()
            .position(|(mode, _)| *mode == form.game_mode)
            .unwrap_or(0);
        let name = GAME_MODES.get(index).map_or("", |(_, name)| name);
        let value_key = format!("selectWorld.gameMode.{name}");
        Self {
            name_key: "selectWorld.gameMode",
            cycle: CycleButton::new(GAME_MODES.len(), index),
            info_key: Some(format!("{value_key}.info")),
            value_key: Some(value_key),
        }
    }

    fn world_type(form: &NewWorldForm, types: &[ResourceLocationBuf]) -> Self {
        let index = form.world_type_index(types);
        let preset = types.get(index);
        Self {
            name_key: "selectWorld.mapType",
            cycle: CycleButton::new(types.len(), index),
            value_key: preset
                .map(|preset| format!("generator.{}.{}", preset.namespace(), preset.path())),
            info_key: preset
                .filter(|preset| **preset == AMPLIFIED)
                .map(|_| "generator.minecraft.amplified.info".to_owned()),
        }
    }

    fn tooltip(&self, widget: WidgetId, language: &ClientLanguage) -> Option<WidgetTooltip> {
        let key = self.info_key.as_deref()?;
        Some(WidgetTooltip::translated(widget, language, key))
    }

    fn widget(self, id: WidgetId, rect: GuiRect, language: &ClientLanguage) -> Widget {
        let value = self
            .value_key
            .as_deref()
            .map_or("", |key| language.get(key));
        let caption = option_caption(language, "options.generic_value", self.name_key, value);
        let (kind, active) = self.cycle.map_or((WidgetKind::Button, false), |cycle| {
            (WidgetKind::CycleButton(cycle), true)
        });
        let mut widget = Widget::new(id, rect, caption, kind);
        widget.active = active;
        widget.tooltip = Some(TooltipDelay::default());
        widget
    }
}

fn random_seed(elapsed: Duration) -> i64 {
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u128(elapsed.as_nanos());
    i64::from_ne_bytes(hasher.finish().to_ne_bytes())
}

pub(crate) fn show_tab(widgets: &mut Widgets, tab: usize, events: &mut Vec<WidgetEvent>) {
    for (index, ids) in TAB_WIDGETS.iter().enumerate() {
        for id in ids {
            if index != tab {
                widgets.hide(*id, events);
            } else if let Some(widget) = widgets.get_mut(*id) {
                widget.visible = true;
            }
        }
    }
}

pub(crate) fn edit_text(widgets: &Widgets, id: WidgetId) -> Option<&str> {
    match widgets.value(id)? {
        WidgetValue::Text(text) => Some(text),
        _ => None,
    }
}

pub(crate) fn create_world_menu(
    screen: GuiExtent,
    input: GuiInput,
    language: &ClientLanguage,
    font: &Font,
    types: &[ResourceLocationBuf],
    form: &NewWorldForm,
) -> Option<Menu> {
    let tab = |key| Tab {
        label: language.get(key).to_owned(),
        active: true,
    };
    let tabs = TabBar::new(vec![
        tab("createWorld.tab.game.title"),
        tab("createWorld.tab.world.title"),
    ]);
    let name_label = language.get("selectWorld.enterName");
    let seed_label = language.get("selectWorld.enterSeed");
    let label_size = |text| text_line_extent(font.str_width(text), None);
    let [
        name_label_at,
        name,
        game_mode,
        world_type,
        seed_label_at,
        seed,
        create,
        cancel,
    ] = layout(screen, label_size(name_label), label_size(seed_label))?;
    let mode = Choice::game_mode(form);
    let preset = Choice::world_type(form, types);
    let tooltips = [(GAME_MODE, &mode), (WORLD_TYPE, &preset)]
        .into_iter()
        .filter_map(|(widget, choice)| choice.tooltip(widget, language))
        .collect();
    let text = |id, rect, caption: &str| {
        let kind = WidgetKind::LABEL;
        Widget::new(id, rect, caption.to_owned(), kind)
    };
    let edit_box = |id, rect, text: Option<&str>| {
        let mut edit = EditBox::default();
        edit.set_max_length(MAX_LENGTH, LengthUnit::CodeUnits);
        if let Some(text) = text {
            edit.set(text);
        }
        Widget::new(id, rect, String::new(), WidgetKind::EditBox(edit))
    };
    let button =
        |id, rect, key| Widget::new(id, rect, language.get(key).to_owned(), WidgetKind::Button);
    let mut widgets = [
        Widget::new(
            TABS,
            tabs.menu_rect(screen.width),
            String::new(),
            WidgetKind::TabBar(tabs),
        ),
        text(NAME_LABEL, name_label_at, name_label),
        edit_box(NAME, name, Some(language.get("selectWorld.newWorld"))),
        mode.widget(GAME_MODE, game_mode, language),
        preset.widget(WORLD_TYPE, world_type, language),
        text(SEED_LABEL, seed_label_at, seed_label),
        edit_box(SEED, seed, None),
        button(CREATE, create, "selectWorld.create"),
        button(CANCEL, cancel, "gui.cancel"),
    ];
    for widget in &mut widgets {
        let id = widget.id();
        widget.visible = !TAB_WIDGETS[1].contains(&id);
        if matches!(id, CREATE | CANCEL) {
            widget.tab_group = 1;
        }
    }
    let mut menu = menu_of(screen, input, widgets)?;
    menu.tooltips = tooltips;
    menu.hints = vec![WidgetHint {
        widget: SEED,
        text: vec![Span::new(language.get("selectWorld.seedInfo"), HINT_COLOR)],
    }];
    Some(menu)
}

fn menu_of(screen: GuiExtent, input: GuiInput, widgets: [Widget; 9]) -> Option<Menu> {
    let mut menu = Menu::new(widgets_of(screen, input, widgets)?);
    menu.separators = Some(MenuSeparators {
        header_height: None,
        footer_height: FOOTER_LINE,
    });
    Some(menu)
}

fn layout(screen: GuiExtent, name_label: GuiExtent, seed_label: GuiExtent) -> Option<[GuiRect; 8]> {
    let labelled = |label, element| {
        [
            Child::new(label, LayoutCell::default()),
            Child::new(element, LayoutCell::default()),
        ]
    };
    let name_column = labelled(name_label, NAME_BOX);
    let name_column = Stack::column(LABEL_GAP, &name_column);
    let seed_column = labelled(seed_label, SEED_BOX);
    let seed_column = Stack::column(LABEL_GAP, &seed_column);
    let cell = |size, cell, row, column, column_span| GridChild {
        child: Child::new(size, cell),
        row,
        column,
        row_span: 1,
        column_span,
    };
    let game = [
        cell(name_column.size(), LayoutCell::TOP_CENTER, 0, 0, 1),
        cell(GAME_ROW, LayoutCell::TOP_CENTER, 1, 0, 1),
        cell(GAME_ROW, LayoutCell::TOP_CENTER, 2, 0, 1),
        cell(GAME_ROW, LayoutCell::TOP_CENTER, 3, 0, 1),
        cell(GAME_ROW, LayoutCell::TOP_CENTER, 4, 0, 1),
    ];
    let game = Grid {
        row_gap: ROW_GAP,
        column_gap: 0,
        children: &game,
    };
    let world = [
        cell(HALF_ROW, LayoutCell::default(), 0, 0, 1),
        cell(HALF_ROW, LayoutCell::default(), 0, 1, 1),
        cell(seed_column.size(), LayoutCell::default(), 1, 0, 2),
        cell(SWITCHES, LayoutCell::default(), 2, 0, 2),
    ];
    let world = Grid {
        row_gap: ROW_GAP,
        column_gap: WORLD_COLUMN_GAP,
        children: &world,
    };
    let at = TabBar::content_origin(screen, FOOTER_HEIGHT, game.size());
    let mut game = game.rects(at.x, at.y);
    let (name, game_mode) = (game.next()?, game.next()?);
    let mut name = name_column.rects(name.x, name.y);
    let at = TabBar::content_origin(screen, FOOTER_HEIGHT, world.size());
    let mut world = world.rects(at.x, at.y);
    let (world_type, seed) = (world.next()?, world.nth(1)?);
    let mut seed = seed_column.rects(seed.x, seed.y);
    let footer = [Child::new(FOOTER_BUTTON, LayoutCell::default()); 2];
    let mut footer = Stack::row(FOOTER_GAP, &footer).rects(
        (screen.width - 2 * FOOTER_BUTTON.width - FOOTER_GAP) / 2,
        screen.height - FOOTER_ROW_TOP,
    );
    Some([
        name.next()?,
        name.next()?,
        game_mode,
        world_type,
        seed.next()?,
        seed.next()?,
        footer.next()?,
        footer.next()?,
    ])
}

pub(crate) fn follow_create_world(
    mut events: MessageReader<MenuEvent>,
    mut reason: ResMut<DisconnectReason>,
    screen: Single<(Entity, &CreateWorldScreen, &mut Menu), With<TopScreen>>,
    mut form: ResMut<NewWorldForm>,
    (types, time): (Res<WorldTypes>, Res<Time<Real>>),
    (mut creates, mut reads): (MessageWriter<CreateWorld>, MessageWriter<ReadWorldList>),
    mut changes: Local<Vec<WidgetEvent>>,
    mut commands: Commands,
) {
    let types = match &*types {
        WorldTypes::Ready(types) => types.as_slice(),
        WorldTypes::Loading => &[],
        WorldTypes::Failed(error) => {
            reason.0 = Some(Reason::WorldStore(*error));
            commands.spawn(DisconnectedScreen);
            return;
        }
    };
    let (screen, kind, mut menu) = screen.into_inner();
    let mut next = *form;
    let mut left = false;
    for event in events.read() {
        if left || event.screen != screen {
            continue;
        }
        match event.kind {
            MenuEventKind::Widget(WidgetEvent::ValueChanged { widget: SEED }) => {
                if edit_text(&menu.widgets, SEED).is_some_and(str::is_empty) {
                    next.seed_emptied(time.elapsed());
                }
            }
            MenuEventKind::Widget(WidgetEvent::ValueChanged { widget }) => {
                if let Some(widget) = menu.widgets.get(widget) {
                    next.write(widget);
                }
            }
            MenuEventKind::Widget(WidgetEvent::TabChanged { tab, .. }) => {
                show_tab(&mut menu.widgets, tab, &mut changes);
            }
            MenuEventKind::Widget(WidgetEvent::Activated { widget: CREATE, .. })
            | MenuEventKind::Confirmed => {
                if let Some(world) = next.new_world(&menu.widgets, types) {
                    creates.write(CreateWorld(world));
                    spawn_message_screen(
                        commands.reborrow(),
                        ScreenMessage::PreparingWorldCreation,
                    );
                    left = true;
                }
            }
            MenuEventKind::Widget(WidgetEvent::Activated { widget: CANCEL, .. })
            | MenuEventKind::CloseRequested => {
                if kind.parent == CreateWorldParent::SelectWorld {
                    reads.write(ReadWorldList);
                }
                commands.entity(screen).try_despawn();
                left = true;
            }
            _ => {}
        }
    }
    changes.clear();
    form.set_if_neq(next);
}

pub(crate) fn show_failed_start(
    mut failures: MessageReader<WorldStoreFailed>,
    mut reason: ResMut<DisconnectReason>,
    mut commands: Commands,
) {
    let failed = failures.read().find_map(|failure| match failure {
        WorldStoreFailed::Create(error) | WorldStoreFailed::Play { error, .. } => Some(*error),
        WorldStoreFailed::Delete { .. } => None,
    });
    if let Some(error) = failed {
        reason.0 = Some(Reason::WorldStore(error));
        commands.spawn(DisconnectedScreen);
    }
}

fn tab_bar_bottom(menu: &Menu) -> Option<BackdropInset> {
    let bar = menu
        .widgets
        .iter()
        .find(|widget| widget.visible && matches!(widget.kind(), WidgetKind::TabBar(_)))?;
    let rect = bar.rect();
    Some(BackdropInset(rect.y.saturating_add(rect.height)))
}

fn create_menu(
    extent: GuiExtent,
    input: GuiInput,
    language: &ClientLanguage,
    font: &Font,
    types: &WorldTypes,
    form: &NewWorldForm,
) -> Option<Menu> {
    match types {
        WorldTypes::Ready(types) => create_world_menu(extent, input, language, font, types, form),
        WorldTypes::Loading | WorldTypes::Failed(_) => {
            Some(Menu::new(widgets_of(extent, input, [])?))
        }
    }
}

pub(crate) fn lay_out_create_world(
    mut screens: Query<
        (
            Entity,
            Option<&mut Menu>,
            Ref<TopScreen>,
            Option<&BackdropInset>,
        ),
        With<CreateWorldScreen>,
    >,
    (size, pointer, time): (Res<GuiSize>, Res<GuiPointer>, Res<Time<Real>>),
    (language, font): (Res<ClientLanguage>, Res<Font>),
    (options, world): (Res<ClientOptions>, Res<WorldShown>),
    (types, form): (Res<WorldTypes>, Res<NewWorldForm>),
    mut commands: Commands,
    mut events: Local<Vec<WidgetEvent>>,
) {
    let extent = GuiExtent::new(size.width, size.height);
    for (screen, menu, top, inset) in &mut screens {
        let returned = top.is_added() && menu.as_ref().is_none_or(|menu| !menu.is_added());
        let input = menu.as_ref().map_or_else(
            || GuiInput::new(pointer.point()),
            |menu| menu.widgets.input(),
        );
        let Some(mut built) = create_menu(extent, input, &language, &font, &types, &form) else {
            commands
                .entity(screen)
                .try_remove::<(Menu, BackdropInset)>();
            continue;
        };
        let next_inset = tab_bar_bottom(&built);
        match menu {
            Some(mut menu) if !returned && !types.is_changed() => {
                if menu.widgets.screen() != extent
                    || options.is_changed()
                    || language.is_changed()
                    || form.is_changed()
                    || world.is_changed()
                {
                    menu.rearrange(built);
                }
            }
            _ => {
                built
                    .widgets
                    .focus_initial(Some(NAME), gui_clock(&time), &mut events);
                events.clear();
                commands.entity(screen).try_insert(built);
            }
        }
        if inset != next_inset.as_ref() {
            match next_inset {
                Some(next) => commands.entity(screen).try_insert(next),
                None => commands.entity(screen).try_remove::<BackdropInset>(),
            };
        }
    }
}

#[cfg(test)]
pub(crate) mod follow_create_world_tests {
    pub(crate) mod jar {
        use mcrs_minecraft_client_local_world::{
            ReadWorldList, WorldList, WorldStoreError, WorldStoreFailed,
        };
        use mcrs_minecraft_resource::ResourceLocationBuf;
        use mcrs_minecraft_save::{NewWorld, NewWorldMode};

        use mcrs_minecraft_widget_kernel::WidgetId;

        use super::super::*;
        use crate::worlds_test_app::{
            Stacked, read_like_the_store, stacked, title_app, top, world, world_types,
        };
        use mcrs_minecraft_gui_fixtures::gui_test_app::{
            caption, click, drained, tap_escape, type_text,
        };

        pub(crate) fn create_new_world_writes_the_values_of_both_tabs() {
            let mut app = title_app();
            let version = mcrs_minecraft_core::VERSION.world_version;
            app.insert_resource(WorldList::Ready(vec![world(
                "alpha", "Alpha", false, version,
            )]))
            .insert_resource(WorldTypes::Ready(world_types()));
            click(&mut app, 213, 118);
            click(&mut app, 292, 198);
            drained::<ReadWorldList>(&mut app);
            click(&mut app, 292, 224);
            assert_eq!(top(&app), Stacked::SelectWorld);
            assert_eq!(drained::<ReadWorldList>(&mut app), [ReadWorldList]);

            tap_escape(&mut app);
            app.add_systems(
                Update,
                read_like_the_store.run_if(on_message::<ReadWorldList>),
            );
            click(&mut app, 213, 118);
            app.insert_resource(WorldList::Ready(Vec::new()));
            app.update();
            assert_eq!(top(&app), Stacked::CreateWorld(CreateWorldParent::Title));
            tap_escape(&mut app);
            assert_eq!(stacked(&app), [Stacked::Title]);

            click(&mut app, 213, 118);
            app.insert_resource(WorldList::Ready(Vec::new()));
            app.update();
            type_text(&mut app, " 2");
            click(&mut app, 213, 81);
            assert_eq!(caption(&app, GAME_MODE), "Game Mode: Hardcore");
            click(&mut app, 307, 12);
            click(&mut app, 133, 45);
            assert_eq!(caption(&app, WORLD_TYPE), "World Type: Superflat");
            click(&mut app, 213, 86);
            type_text(&mut app, "123");
            drained::<CreateWorld>(&mut app);
            let create = |app: &mut App| {
                click(app, 134, 224);
                (top(app), drained::<CreateWorld>(app))
            };
            let first = create(&mut app);
            let random_seed = app.world().resource::<NewWorldForm>().random_seed;
            let preparing = Stacked::Message(ScreenMessage::PreparingWorldCreation);
            assert_eq!(
                [first, create(&mut app)],
                [
                    (
                        preparing,
                        vec![CreateWorld(NewWorld {
                            name: "New World 2".to_owned(),
                            game_mode: NewWorldMode::Hardcore,
                            world_type: ResourceLocationBuf::read("minecraft:flat").unwrap(),
                            seed_text: "123".to_owned(),
                            random_seed,
                        })]
                    ),
                    (preparing, Vec::new())
                ]
            );

            app.world_mut()
                .write_message(WorldStoreFailed::Create(WorldStoreError::Encode));
            app.update();
            app.update();
            assert_eq!(
                (stacked(&app), caption(&app, WidgetId(0))),
                (
                    vec![Stacked::Disconnected],
                    "Failed to access world".to_owned()
                )
            );
        }
    }
}

#[cfg(test)]
mod create_world_menu_tests {
    mod jar {
        use mcrs_minecraft_gui_fixtures::gui_test_assets::{GUI, corpus_font, corpus_language};
        use mcrs_minecraft_gui_geometry::GuiPoint;

        use super::super::*;
        use crate::worlds_test_app::world_types;

        #[test]
        fn the_create_world_screen_sits_where_its_rules_place_it() {
            let create = create_world_menu(
                GUI,
                GuiInput::new(GuiPoint::new(0, 0)),
                corpus_language(),
                corpus_font(),
                &world_types(),
                &NewWorldForm::default(),
            )
            .unwrap();
            let mut placed = Vec::new();
            for widget in create.widgets.iter() {
                let rect = widget.rect();
                match widget.kind() {
                    WidgetKind::TabBar(bar) => {
                        placed.extend(bar.tabs().iter().enumerate().map(|(index, tab)| {
                            (
                                tab.label.clone(),
                                bar.tab_frame(rect, index, 0, 0).unwrap().bounds,
                            )
                        }));
                    }
                    WidgetKind::Text { .. } => {
                        placed.push((widget.caption.clone(), GuiRect::new(rect.x, rect.y, 0, 0)));
                    }
                    _ => placed.push((widget.caption.clone(), rect)),
                }
            }
            let expected = [
                ("Game", GuiRect::new(28, 0, 186, 24)),
                ("World", GuiRect::new(214, 0, 186, 24)),
                ("World Name", GuiRect::new(109, 30, 0, 0)),
                ("", GuiRect::new(109, 43, 208, 20)),
                ("Game Mode: Survival", GuiRect::new(108, 71, 210, 20)),
                ("World Type: Default", GuiRect::new(58, 35, 150, 20)),
                ("Seed for the world generator", GuiRect::new(58, 63, 0, 0)),
                ("", GuiRect::new(58, 76, 308, 20)),
                ("Create New World", GuiRect::new(59, 214, 150, 20)),
                ("Cancel", GuiRect::new(217, 214, 150, 20)),
            ]
            .map(|(caption, rect)| (caption.to_owned(), rect));
            assert_eq!(placed, expected);
        }
    }
}
