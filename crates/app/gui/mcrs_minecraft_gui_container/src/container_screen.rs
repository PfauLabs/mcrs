use bevy::prelude::*;
use bevy::window::CursorOptions;
use bevy::window::PrimaryWindow;
use mcrs_minecraft_client_session::LocalPlayer;
use mcrs_minecraft_engine_inventory_menu::Menus;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_gui_menu::{CursorGrab, grab};
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_screen::FigurePlacement;
use mcrs_minecraft_gui_screen::ScreenStack;
use mcrs_minecraft_gui_screen::ShowsFigure;
use mcrs_minecraft_inventory_client::shows_inventory_menu;
use mcrs_minecraft_menu_geometry::MenuGeometry;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundContainerClose;

use crate::menu_screen_kind::ContainerScreen;
use crate::menu_screen_kind::MenuScreenKind;
use crate::menu_screen_kind::MenuScreens;

pub(crate) const SURVIVAL_FIGURE: FigurePlacement = FigurePlacement {
    rect: IRect {
        min: IVec2::new(26, 8),
        max: IVec2::new(75, 78),
    },
    units_per_block: 30.0,
};

#[must_use]
pub fn placed_at(placement: FigurePlacement, origin: IVec2) -> FigurePlacement {
    FigurePlacement {
        rect: IRect::from_corners(origin + placement.rect.min, origin + placement.rect.max),
        ..placement
    }
}

#[must_use]
pub(crate) fn inventory_window_corner(size: GuiSize) -> IVec2 {
    MenuGeometry::INVENTORY
        .window(size.width, size.height)
        .ivec2()
}

pub(crate) fn place_container_figure(
    size: Res<GuiSize>,
    player: Query<&Menus, With<LocalPlayer>>,
    mut screens: Query<(Entity, &mut ShowsFigure), With<ContainerScreen>>,
) {
    let inventory = player
        .single()
        .ok()
        .filter(|menus| shows_inventory_menu(menus))
        .and_then(Menus::open);
    let placement = placed_at(SURVIVAL_FIGURE, inventory_window_corner(*size));
    for (screen, mut figure) in &mut screens {
        figure.set_if_neq(ShowsFigure(
            (inventory == Some(screen)).then_some(placement),
        ));
    }
}

pub(crate) fn follow_open_menu(
    stack: Res<ScreenStack>,
    player: Populated<Ref<Menus>, (With<LocalPlayer>, Changed<Menus>)>,
    screens: MenuScreens,
    mut cursor: Query<&mut CursorOptions, With<PrimaryWindow>>,
    mut commands: Commands,
) {
    let Ok(menus) = player.single() else {
        return;
    };
    let Some(open) = menus.open() else {
        return;
    };
    let shows_container = menus.first() != Some(open);
    if shows_container {
        for shown in screens.iter().filter(|&shown| shown != open) {
            MenuScreenKind::close(commands.entity(shown));
        }
        commands.entity(open).try_insert(ContainerScreen);
    } else if menus.is_added() || !stack.is_empty() {
        return;
    }
    if let Ok(mut cursor) = cursor.single_mut() {
        grab(
            &mut cursor,
            if !shows_container {
                CursorGrab::Grabbed
            } else {
                CursorGrab::Free
            },
        );
    }
}

pub(crate) fn close_menu_screen(
    received: On<Received<ClientboundContainerClose>>,
    screens: MenuScreens,
    mut cursor: Query<&mut CursorOptions, With<PrimaryWindow>>,
    mut commands: Commands,
) {
    if received.packet().is_none() || screens.is_empty() {
        return;
    }
    for screen in screens.iter() {
        MenuScreenKind::close(commands.entity(screen));
    }
    if let Ok(mut cursor) = cursor.single_mut() {
        grab(&mut cursor, CursorGrab::Grabbed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_engine_inventory_menu::MenuButtons;
    use mcrs_minecraft_engine_inventory_menu::MenuCommandsExt;
    use mcrs_minecraft_engine_inventory_menu::MenuParts;
    use mcrs_minecraft_engine_item::ItemPlugin;
    use mcrs_minecraft_engine_slots::Slots;
    use mcrs_minecraft_inventory_file::PlayerItems;
    use mcrs_minecraft_inventory_menu::MenuLayout;
    use mcrs_minecraft_menu_key::menu_keys::MenuType;
    use mcrs_minecraft_player_holders::PlayerHoldersPlugin;
    use mcrs_minecraft_player_holders::restore_holders;

    fn shown_figure(app: &mut App, player: Entity) -> Option<FigurePlacement> {
        let menu = app.world().get::<Menus>(player).unwrap().open().unwrap();
        app.world_mut().entity_mut(menu).insert(ContainerScreen);
        app.update();
        app.world().get::<ShowsFigure>(menu).unwrap().0
    }

    #[test]
    fn only_the_inventory_menu_shows_the_survival_figure() {
        let mut app = App::new();
        app.insert_resource(GuiSize {
            width: 427,
            height: 240,
            scale: 1,
            framebuffer: UVec2::new(427, 240),
        })
        .add_plugins((ItemPlugin, PlayerHoldersPlugin))
        .add_systems(Update, place_container_figure);
        let world = app.world_mut();
        let player = world.spawn(LocalPlayer).id();
        world
            .run_system_cached_with(restore_holders, (player, PlayerItems::default()))
            .unwrap();
        world.flush();

        assert_eq!(
            shown_figure(&mut app, player),
            Some(FigurePlacement {
                rect: IRect::new(151, 45, 200, 115),
                units_per_block: 30.0,
            }),
            "the figure rectangle of the experiment"
        );

        let world = app.world_mut();
        let chest = world.spawn(Slots::new(27)).id();
        world.commands().entity(player).open_menu(
            MenuLayout::of(MenuType::Generic9x3).unwrap(),
            MenuParts::new([chest, player]).unwrap(),
            MenuButtons::default(),
        );
        world.flush();
        assert_eq!(shown_figure(&mut app, player), None);
    }
}
