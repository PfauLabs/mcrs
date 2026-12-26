use bevy::math::{IRect, IVec2};
use bevy::prelude::*;
use bevy::window::{CursorOptions, PrimaryWindow};
use mcrs_minecraft_client_connection::ClientNetworkSystems;
use mcrs_minecraft_client_connection::PlayConnection;
use mcrs_minecraft_client_session::JoinedGame;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode, PreviousGameMode};
use mcrs_minecraft_item_icon::Overlays;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_protocol::WritePacket;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChangeGameMode;
use mcrs_minecraft_resource::rl;

use mcrs_minecraft_client_chat::DebugFeedback;
use mcrs_minecraft_client_player::PermissionLevel;
use mcrs_minecraft_client_session::LocalPlayer;
use mcrs_minecraft_font::{ClientLanguage, Font, Span};
use mcrs_minecraft_gui_atlas::{GuiAtlasLayout, StitchRequest, StitchRequests};
use mcrs_minecraft_gui_geometry::GuiPoint;
use mcrs_minecraft_gui_item_icon::ItemIcons;
use mcrs_minecraft_gui_menu::{CursorGrab, grab};
use mcrs_minecraft_gui_primitives::draw_background;
use mcrs_minecraft_gui_primitives::draw_centered_text;
use mcrs_minecraft_gui_scene::GuiBand;
use mcrs_minecraft_gui_scene::GuiLayer;
use mcrs_minecraft_gui_scene::GuiPhase;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_scene::layer_stale;
use mcrs_minecraft_gui_scene::sprite;
use mcrs_minecraft_gui_scene::{
    DEBUG_MODIFIER, DebugChord, DebugChordKeys, DebugChordPlugin, DebugChordPressed,
    DebugChordSystems,
};
use mcrs_minecraft_gui_screen::Backdrop;
use mcrs_minecraft_gui_screen::ScreenEntry;
use mcrs_minecraft_gui_screen::ScreenStack;
use mcrs_minecraft_gui_screen::TopScreen;
use mcrs_minecraft_gui_screen::close_top_screen;
use mcrs_minecraft_gui_screen::despawn_without_entry;
use mcrs_minecraft_menu_geometry::{BackgroundPart, SheetSize, TextureRect};

const SWITCH: KeyCode = KeyCode::F4;
const SPECTATE: KeyCode = KeyCode::KeyN;
const SWITCH_KEY_NAME: &str = "key.keyboard.f4";

const ICONS: [GameMode; 4] = [
    GameMode::Creative,
    GameMode::Survival,
    GameMode::Adventure,
    GameMode::Spectator,
];
const ICON_ITEMS: [Item; ICONS.len()] = [
    Item::GrassBlock,
    Item::IronSword,
    Item::BuriedTreasureMap,
    Item::EnderEye,
];
const WINDOW: BackgroundPart = BackgroundPart::new(
    rl!("minecraft:textures/gui/container/gamemode_switcher.png"),
    TextureRect::new(0, 0, 125, 75),
    GuiPoint::new(0, 0),
    SheetSize::new(128, 128),
);
const SLOT_SPRITE: &str = "gamemode_switcher/slot";
const SELECTION_SPRITE: &str = "gamemode_switcher/selection";
const SLOT_SIZE: i32 = 26;
const ICON_INSET: i32 = 5;
const SLOT_AREA_PADDED: i32 = 31;
const ALL_SLOTS_WIDTH: i32 = ICONS.len() as i32 * SLOT_AREA_PADDED - 5;
const WHITE: u32 = 0xFFFF_FFFF;
const AQUA: u32 = 0xFF55_FFFF;

pub fn next(mode: GameMode) -> GameMode {
    let at = ICONS.iter().position(|&icon| icon == mode).unwrap_or(0);
    ICONS.get((at + 1) % ICONS.len()).copied().unwrap_or(mode)
}

pub fn default_selected(current: GameMode, previous: Option<GameMode>) -> GameMode {
    previous.unwrap_or(if current == GameMode::Creative {
        GameMode::Survival
    } else {
        GameMode::Creative
    })
}

pub fn open_on(
    mode: Option<(&PlayerGameMode, &PreviousGameMode)>,
    permission: Option<&PermissionLevel>,
) -> Option<GameMode> {
    let (current, previous) = mode?;
    (*permission? >= PermissionLevel::GAMEMASTERS).then(|| default_selected(current.0, previous.0))
}

pub fn mode_to_send(
    selected: GameMode,
    mode: Option<&PlayerGameMode>,
    permission: Option<&PermissionLevel>,
) -> Option<GameMode> {
    let mode = mode?;
    (selected != mode.0 && *permission? >= PermissionLevel::GAMEMASTERS).then_some(selected)
}

fn spectate_target(current: GameMode, previous: Option<GameMode>) -> GameMode {
    if current == GameMode::Spectator {
        previous.unwrap_or(GameMode::Creative)
    } else {
        GameMode::Spectator
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
#[require(
    ScreenEntry,
    Backdrop = Backdrop::None,
    GuiLayer = GuiLayer::new(GuiBand::Screen, 5)
)]
pub struct GameModeSwitcher(pub GameMode);

pub struct GameModeSwitcherPlugin;

impl Plugin for GameModeSwitcherPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<DebugChordPlugin>() {
            app.add_plugins(DebugChordPlugin);
        }
        let mut keys = app.world_mut().get_resource_or_init::<DebugChordKeys>();
        keys.register(SWITCH);
        keys.register(SPECTATE);
        let mut requests = app.world_mut().get_resource_or_init::<StitchRequests>();
        requests.extend(StitchRequest::background(WINDOW.texture));
        requests.extend([SLOT_SPRITE, SELECTION_SPRITE]);
        app.add_message::<DebugFeedback>()
            .init_resource::<SwitcherText>()
            .add_observer(despawn_without_entry::<GameModeSwitcher>)
            .add_systems(
                Update,
                (
                    switch_game_mode.before(close_top_screen),
                    cycle_spectator.run_if(on_message::<DebugChordPressed>),
                )
                    .after(ClientNetworkSystems::Receive)
                    .before(ClientNetworkSystems::Flush)
                    .in_set(DebugChordSystems::Handle),
            )
            .add_systems(
                PostUpdate,
                ((
                    rebuild_switcher_text
                        .before(draw)
                        .run_if(resource_exists_and_changed::<ClientLanguage>),
                    draw,
                )
                    .chain()
                    .in_set(GuiPhase::Draw)
                    .run_if(
                        layer_stale::<GameModeSwitcher>()
                            .or_else(any_match_filter::<Changed<GameModeSwitcher>>)
                            .or_else(any_match_filter::<Added<TopScreen>>)
                            .or_else(resource_exists_and_changed::<ClientLanguage>)
                            .or_else(ItemIcons::changed())
                            .or_else(resource_changed::<SwitcherText>),
                    ),),
            );
    }
}

fn switch_game_mode(
    keys: Res<ButtonInput<KeyCode>>,
    stack: Res<ScreenStack>,
    mut chord: DebugChord,
    player: Query<
        (
            Option<(&PlayerGameMode, &PreviousGameMode)>,
            Option<&PermissionLevel>,
        ),
        With<LocalPlayer>,
    >,
    mut switchers: Query<(Entity, &mut GameModeSwitcher)>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
    connection: Option<Single<PlayConnection, With<JoinedGame>>>,
    mut feedback: MessageWriter<DebugFeedback>,
    mut commands: Commands,
) {
    let switches = chord.presses(SWITCH);
    let Ok((mode, permission)) = player.single() else {
        return;
    };
    if let Ok((entity, mut switcher)) = switchers.single_mut() {
        let selected = switcher.0;
        if keys.just_released(DEBUG_MODIFIER) {
            if let Some(send) = mode_to_send(selected, mode.map(|(current, _)| current), permission)
                && let Some(mut connection) =
                    connection.and_then(|connection| connection.into_inner().writer())
            {
                connection.write_packet(&ServerboundChangeGameMode { mode: send });
            }
            commands.entity(entity).try_despawn();
            grab(&mut cursor, CursorGrab::Grabbed);
        } else if keys.just_pressed(KeyCode::Escape) {
            grab(&mut cursor, CursorGrab::Grabbed);
        } else if switches > 0 {
            let selected = (0..switches).fold(selected, |mode, _| next(mode));
            switcher.set_if_neq(GameModeSwitcher(selected));
        }
        return;
    }
    if !stack.is_empty() || mode.is_none() || switches == 0 {
        return;
    }
    match open_on(mode, permission) {
        Some(selected) => {
            commands.spawn(GameModeSwitcher(selected));
            grab(&mut cursor, CursorGrab::Free);
        }
        None => {
            feedback.write(DebugFeedback("debug.gamemodes.error"));
        }
    }
}

fn cycle_spectator(
    mut chord: DebugChord,
    player: Query<
        (
            Option<&PlayerGameMode>,
            Option<&PreviousGameMode>,
            Option<&PermissionLevel>,
        ),
        With<LocalPlayer>,
    >,
    connection: Option<Single<PlayConnection, With<JoinedGame>>>,
    mut feedback: MessageWriter<DebugFeedback>,
) {
    let presses = chord.presses(SPECTATE);
    let mut connection = connection.and_then(|connection| connection.into_inner().writer());
    let target = player
        .single()
        .ok()
        .filter(|(_, _, permission)| {
            permission.is_some_and(|permission| *permission >= PermissionLevel::GAMEMASTERS)
        })
        .map(|(current, previous, _)| {
            spectate_target(
                current.map_or(GameMode::Survival, |current| current.0),
                previous.and_then(|previous| previous.0),
            )
        });
    for _ in 0..presses {
        match (target, connection.as_mut()) {
            (Some(mode), Some(connection)) => {
                connection.write_packet(&ServerboundChangeGameMode { mode });
            }
            (Some(_), None) => {}
            (None, _) => {
                feedback.write(DebugFeedback("debug.creative_spectator.error"));
            }
        }
    }
}

type IconStacks = [Option<ItemStack>; ICONS.len()];

fn icon_stacks(table: &ItemTable) -> IconStacks {
    ICON_ITEMS.map(|item| {
        let id = table.id(NameTable::Item, item.location())?;
        Some(ItemStack::new(Kind(id), Count::new(1)?))
    })
}

pub fn draw(
    atlas: Option<Res<GuiAtlasLayout>>,
    font: Option<Res<Font>>,
    language: Option<Res<ClientLanguage>>,
    table: Option<Res<ItemTable>>,
    icons: ItemIcons,
    mut stacks: Local<IconStacks>,
    text: Res<SwitcherText>,
    size: Res<GuiSize>,
    mut switchers: Query<(&GameModeSwitcher, &mut GuiLayer)>,
) {
    if let Some(table) = table.filter(DetectChanges::is_changed) {
        *stacks = icon_stacks(&table);
    }
    for (switcher, mut layer) in &mut switchers {
        layer.redraw();
        if let (Some(atlas), Some(font), Some(_)) =
            (atlas.as_deref(), font.as_deref(), language.as_deref())
        {
            let frame = SwitcherFrame {
                size: *size,
                selected: switcher.0,
                background: atlas.find_background(WINDOW.texture),
            };
            draw_switcher(&mut layer, frame, font, &text, &icons, &stacks);
        }
    }
}

#[derive(Resource, Default)]
pub struct SwitcherText {
    names: Vec<(GameMode, Vec<Span>)>,
    hint: Vec<Span>,
}

pub fn rebuild_switcher_text(language: Res<ClientLanguage>, mut text: ResMut<SwitcherText>) {
    text.names.clear();
    for mode in ICONS {
        let name = vec![Span::new(language.get(mode.translation_key()), WHITE)];
        text.names.push((mode, name));
    }
    let key = vec![Span::new(language.get(SWITCH_KEY_NAME), AQUA)];
    let hint = language.translate("debug.gamemodes.select_next", WHITE, &[key]);
    text.map_unchanged(|text| &mut text.hint).set_if_neq(hint);
}

struct SwitcherFrame {
    size: GuiSize,
    selected: GameMode,
    background: Option<IRect>,
}

fn draw_switcher(
    layer: &mut GuiLayer,
    frame: SwitcherFrame,
    font: &Font,
    text: &SwitcherText,
    icons: &ItemIcons,
    stacks: &IconStacks,
) {
    let (cx, cy) = (frame.size.width / 2, frame.size.height / 2);
    let mut out = layer.redraw();
    if let Some(region) = frame.background {
        let at = IVec2::new(cx - 62, cy - SLOT_AREA_PADDED - 27);
        draw_background(region, at, WINDOW, &mut out);
    }
    let name = text
        .names
        .iter()
        .find(|(mode, _)| *mode == frame.selected)
        .map_or(&[][..], |(_, name)| name.as_slice());
    draw_centered_text(font, cx, cy - SLOT_AREA_PADDED - 20, name, &mut out);
    draw_centered_text(font, cx, cy + 5, &text.hint, &mut out);
    for (index, (&mode, stack)) in ICONS.iter().zip(stacks).enumerate() {
        let at = IVec2::new(
            cx - ALL_SLOTS_WIDTH / 2 + index as i32 * SLOT_AREA_PADDED,
            cy - SLOT_AREA_PADDED,
        );
        layer.push(sprite(at, IVec2::splat(SLOT_SIZE), SLOT_SPRITE));
        if mode == frame.selected {
            layer.push(sprite(at, IVec2::splat(SLOT_SIZE), SELECTION_SPRITE));
        }
        if let Some(stack) = stack {
            icons.draw_stack(layer, at + ICON_INSET, stack, Overlays::None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::InputPlugin;
    use bevy::input::keyboard::Key;
    use bevy::math::Rect;
    use bevy::window::CursorGrabMode;
    use mcrs_minecraft_gui_debug::DebugOverlayPlugin;
    use mcrs_minecraft_gui_fixtures::gui_test_app::{drained, hold, release};
    use mcrs_minecraft_gui_scene::DebugOverlay;
    use mcrs_minecraft_gui_scene::GuiQuad;
    use mcrs_minecraft_gui_screen::GuiScreenPlugin;

    fn key_app(permission: u8) -> App {
        let mut app = App::new();
        app.add_plugins((
            InputPlugin,
            GuiScreenPlugin,
            GameModeSwitcherPlugin,
            DebugOverlayPlugin,
        ))
        .init_resource::<GuiSize>()
        .init_resource::<Time<Real>>();
        app.world_mut().spawn((
            LocalPlayer,
            PlayerGameMode(GameMode::Survival),
            PreviousGameMode(None),
            PermissionLevel(permission),
        ));
        app.world_mut().spawn((
            PrimaryWindow,
            CursorOptions {
                grab_mode: CursorGrabMode::Locked,
                ..default()
            },
        ));
        app
    }

    fn selected(app: &mut App) -> Option<GameMode> {
        let world = app.world_mut();
        let mut switchers = world.query::<&GameModeSwitcher>();
        switchers.iter(world).next().map(|switcher| switcher.0)
    }

    fn overlay(app: &App) -> bool {
        **app.world().resource::<DebugOverlay>()
    }

    #[test]
    fn f3_alone_toggles_the_overlay_on_release() {
        let mut app = key_app(0);
        hold(&mut app, DEBUG_MODIFIER, Key::F3);
        assert!(!overlay(&app));
        release(&mut app, DEBUG_MODIFIER, Key::F3);
        assert!(overlay(&app));
    }

    #[test]
    fn f3_f4_cycles_the_switcher_and_leaves_the_overlay_alone() {
        let mut app = key_app(2);
        hold(&mut app, DEBUG_MODIFIER, Key::F3);
        hold(&mut app, KeyCode::F4, Key::F4);
        assert_eq!(selected(&mut app), Some(GameMode::Creative));
        release(&mut app, KeyCode::F4, Key::F4);
        hold(&mut app, KeyCode::F4, Key::F4);
        assert_eq!(selected(&mut app), Some(GameMode::Survival));
        release(&mut app, DEBUG_MODIFIER, Key::F3);
        assert_eq!(selected(&mut app), None);
        assert!(app.world().resource::<ScreenStack>().is_empty());
        assert!(!overlay(&app));

        hold(&mut app, DEBUG_MODIFIER, Key::F3);
        release(&mut app, DEBUG_MODIFIER, Key::F3);
        assert!(overlay(&app));
    }

    #[test]
    fn without_permission_f3_f4_reports_instead_of_opening() {
        let mut app = key_app(1);
        hold(&mut app, DEBUG_MODIFIER, Key::F3);
        hold(&mut app, KeyCode::F4, Key::F4);
        release(&mut app, DEBUG_MODIFIER, Key::F3);
        assert_eq!(selected(&mut app), None);
        assert!(!overlay(&app));
        assert_eq!(
            drained::<DebugFeedback>(&mut app),
            vec![DebugFeedback("debug.gamemodes.error")]
        );
    }

    mod jar {

        use mcrs_minecraft_item_icon::{IconSources, StackOverlay, resolve};
        use mcrs_minecraft_item_model::item_model_asset::DisplayContext;
        use mcrs_minecraft_item_model::item_model_context::ItemModelContext;
        use mcrs_minecraft_item_table::StackWithTable;
        use mcrs_minecraft_resource::ResourceLocation;

        use super::*;
        use mcrs_minecraft_gui_fixtures::gui_test_assets::{
            ATLAS, MODELS, TABLE, atlas_for, corpus_font, corpus_language,
        };
        use mcrs_minecraft_gui_scene::GuiSize;
        use mcrs_minecraft_gui_scene::SceneIcon;

        fn expected_icon(name: &str) -> SceneIcon {
            let location = ResourceLocation::read(name).unwrap();
            let kind = Kind(TABLE.id(NameTable::Item, location).unwrap());
            let stack = ItemStack::new(kind, Count::new(1).unwrap());
            let view = StackWithTable::new(&stack, &*TABLE);
            let sources = IconSources {
                models: &MODELS,
                registries: None,
                links: None,
            };
            SceneIcon {
                icon: resolve(view, &sources, &ItemModelContext::new(DisplayContext::Gui)),
                overlay: StackOverlay {
                    count: 1,
                    durability: None,
                },
                overlays: Overlays::None,
            }
        }

        #[test]
        fn the_switcher_draws_the_icon_stack_of_each_entry_over_its_slot() {
            let mut app = App::new();
            app.insert_resource(ATLAS.layout.clone())
                .insert_resource(corpus_font().clone());
            app.insert_resource(GuiSize {
                width: 427,
                height: 240,
                scale: 1,
                framebuffer: UVec2::new(427, 240),
            })
            .insert_resource(corpus_language().clone())
            .insert_resource(*TABLE)
            .insert_resource(MODELS.clone())
            .init_resource::<SwitcherText>()
            .add_systems(
                Update,
                (
                    rebuild_switcher_text.run_if(resource_exists_and_changed::<ClientLanguage>),
                    draw,
                )
                    .chain(),
            );
            app.world_mut().spawn(GameModeSwitcher(GameMode::Survival));
            app.update();

            let world = app.world_mut();
            let layer = world.query::<&GuiLayer>().single(world).unwrap();
            let items = [
                "minecraft:grass_block",
                "minecraft:iron_sword",
                "minecraft:buried_treasure_map",
                "minecraft:ender_eye",
            ];
            assert_eq!(layer.icons(), items.map(expected_icon));
            let slot = |x: i32, region| sprite(IVec2::new(x, 89), IVec2::splat(26), region);
            let icon = |x: i32, index| GuiQuad::Icon {
                origin: IVec2::new(x + 5, 94),
                index,
            };
            let drawn: Vec<GuiQuad> = layer
                .quads()
                .iter()
                .copied()
                .filter(|quad| match quad {
                    GuiQuad::Sprite { region, .. } => region.starts_with("gamemode_switcher/"),
                    GuiQuad::Icon { .. } => true,
                    _ => false,
                })
                .collect();
            assert_eq!(
                drawn,
                [
                    slot(154, "gamemode_switcher/slot"),
                    icon(154, 0),
                    slot(185, "gamemode_switcher/slot"),
                    slot(185, "gamemode_switcher/selection"),
                    icon(185, 1),
                    slot(216, "gamemode_switcher/slot"),
                    icon(216, 2),
                    slot(247, "gamemode_switcher/slot"),
                    icon(247, 3),
                ]
            );
        }

        #[test]
        fn the_switcher_background_scales_to_the_region_and_draws_when_the_atlas_arrives() {
            const SIZE: GuiSize = GuiSize {
                width: 427,
                height: 240,
                scale: 1,
                framebuffer: UVec2::new(427, 240),
            };
            fn draw_with_region(
                In(background): In<Option<IRect>>,
                font: Res<Font>,
                text: Res<SwitcherText>,
                icons: ItemIcons,
            ) -> Vec<GuiQuad> {
                let mut layer = GuiLayer::new(GuiBand::Screen, 5);
                let frame = SwitcherFrame {
                    size: SIZE,
                    selected: GameMode::Creative,
                    background,
                };
                let stacks = [const { None }; ICONS.len()];
                draw_switcher(&mut layer, frame, &font, &text, &icons, &stacks);
                layer
                    .quads()
                    .iter()
                    .copied()
                    .filter(|quad| matches!(quad, GuiQuad::Texels { .. }))
                    .collect()
            }

            let at = IVec2::new(427 / 2 - 62, 240 / 2 - SLOT_AREA_PADDED - 27);
            let rect = IRect::from_corners(at, at + IVec2::new(125, 75));
            let mut app = App::new();
            app.add_plugins((InputPlugin, GuiScreenPlugin, GameModeSwitcherPlugin))
                .insert_resource(corpus_font().clone())
                .insert_resource(corpus_language().clone())
                .insert_resource(*TABLE)
                .insert_resource(MODELS.clone())
                .insert_resource(SIZE)
                .init_resource::<Time<Real>>();
            app.world_mut().spawn(GameModeSwitcher(GameMode::Creative));
            app.update();
            let texels = |app: &mut App| -> Vec<GuiQuad> {
                app.world_mut()
                    .query::<&GuiLayer>()
                    .single(app.world())
                    .unwrap()
                    .quads()
                    .iter()
                    .copied()
                    .filter(|quad| matches!(quad, GuiQuad::Texels { .. }))
                    .collect()
            };
            assert_eq!(texels(&mut app), vec![]);

            let layout = atlas_for(GameModeSwitcherPlugin).layout;
            app.insert_resource(layout.clone());
            app.update();
            let switcher = layout.find_background(WINDOW.texture).unwrap();
            assert_eq!(switcher.size(), IVec2::splat(128));
            let switcher_origin = switcher.min.as_vec2();
            assert_eq!(
                texels(&mut app),
                vec![GuiQuad::Texels {
                    rect,
                    texels: Rect::from_corners(
                        switcher_origin,
                        switcher_origin + Vec2::new(125.0, 75.0),
                    ),
                    color: WHITE,
                }]
            );

            let origin = IVec2::new(10, 20);
            for (sheet, expected) in [
                (
                    Some(IRect::from_corners(origin, origin + IVec2::splat(256))),
                    vec![GuiQuad::Texels {
                        rect,
                        texels: Rect::from_corners(Vec2::new(10.0, 20.0), Vec2::new(260.0, 170.0)),
                        color: WHITE,
                    }],
                ),
                (
                    Some(IRect::from_corners(origin, origin + IVec2::splat(16))),
                    vec![GuiQuad::Texels {
                        rect,
                        texels: Rect::from_corners(
                            Vec2::new(10.0, 20.0),
                            Vec2::new(25.625, 29.375),
                        ),
                        color: WHITE,
                    }],
                ),
                (None, Vec::new()),
            ] {
                let quads = app
                    .world_mut()
                    .run_system_cached_with(draw_with_region, sheet)
                    .unwrap();
                assert_eq!(quads, expected, "{sheet:?}");
            }
        }
    }

    fn mode(current: GameMode, previous: Option<GameMode>) -> (PlayerGameMode, PreviousGameMode) {
        (PlayerGameMode(current), PreviousGameMode(previous))
    }

    #[test]
    fn the_switcher_opens_on_the_previous_mode() {
        assert_eq!(
            default_selected(GameMode::Survival, Some(GameMode::Spectator)),
            GameMode::Spectator
        );
        assert_eq!(
            default_selected(GameMode::Creative, None),
            GameMode::Survival
        );
        assert_eq!(
            default_selected(GameMode::Survival, None),
            GameMode::Creative
        );
        assert_eq!(
            default_selected(GameMode::Spectator, None),
            GameMode::Creative
        );
    }

    #[test]
    fn opening_needs_a_joined_game_master() {
        let survival = mode(GameMode::Survival, None);
        assert_eq!(open_on(None, Some(&PermissionLevel(4))), None);
        assert_eq!(open_on(Some((&survival.0, &survival.1)), None), None);
        assert_eq!(
            open_on(Some((&survival.0, &survival.1)), Some(&PermissionLevel(1))),
            None
        );
        assert_eq!(
            open_on(
                Some((&survival.0, &survival.1)),
                Some(&PermissionLevel::GAMEMASTERS)
            ),
            Some(GameMode::Creative)
        );
        assert_eq!(
            open_on(Some((&survival.0, &survival.1)), Some(&PermissionLevel(4))),
            Some(GameMode::Creative)
        );
    }

    #[test]
    fn releasing_sends_only_a_different_mode() {
        let creative = mode(GameMode::Creative, Some(GameMode::Survival));
        let op = PermissionLevel::GAMEMASTERS;
        assert_eq!(
            mode_to_send(GameMode::Creative, Some(&creative.0), Some(&op)),
            None
        );
        assert_eq!(
            mode_to_send(GameMode::Spectator, Some(&creative.0), Some(&op)),
            Some(GameMode::Spectator)
        );
        assert_eq!(
            mode_to_send(
                GameMode::Spectator,
                Some(&creative.0),
                Some(&PermissionLevel(1))
            ),
            None
        );
    }
}
