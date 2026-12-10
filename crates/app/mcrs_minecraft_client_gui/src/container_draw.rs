use crate::menu_label_text::MenuLabelText;
use crate::menu_screen::{MenuContents, menu_screen};
use crate::menu_screen_kind::{MenuScreenKind, MenuScreens};
use bevy::prelude::*;
use mcrs_minecraft_container_gesture::DragPreview;
use mcrs_minecraft_engine_inventory_menu::MenuParts;
use mcrs_minecraft_engine_inventory_menu::MenuTitle;
use mcrs_minecraft_engine_inventory_menu::Menus;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_font::{ClientLanguage, Font};
use mcrs_minecraft_gui_atlas::GuiAtlasLayout;
use mcrs_minecraft_gui_item_icon::SlotIcon;
use mcrs_minecraft_gui_primitives::Tooltip;
use mcrs_minecraft_gui_scene::GuiBand;
use mcrs_minecraft_gui_scene::GuiLayer;
use mcrs_minecraft_gui_scene::GuiPointer;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_screen::ShowsFigure;
use mcrs_minecraft_gui_slots::MenuStacks;
use mcrs_minecraft_gui_slots::ShownDragPreview;
use mcrs_minecraft_inventory_menu::MenuLayout;
use mcrs_minecraft_menu_geometry::MenuGeometry;
use mcrs_minecraft_player_holders::PlayerHolders;

#[derive(Component, Default)]
#[require(GuiLayer = GuiLayer::new(GuiBand::Screen, 3), Tooltip)]
pub struct ContainerLayer;

#[derive(Default)]
pub(crate) struct ContainerStacks {
    open: MenuStacks,
    labels: MenuLabelText,
}

#[cfg_attr(mcrs_lint, mcrs::alloc_sites(14))]
pub(crate) fn container_draw(
    screens: MenuScreens,
    player: Query<(&PlayerHolders, &Menus)>,
    menus: Query<(
        &MenuLayout,
        &MenuParts,
        Option<Ref<MenuTitle>>,
        Option<&ShowsFigure>,
    )>,
    holders: Query<&Slots>,
    atlas: Option<Res<GuiAtlasLayout>>,
    font: Option<Res<Font>>,
    language: Option<Res<ClientLanguage>>,
    drag: Option<Res<ShownDragPreview>>,
    icons: Query<&SlotIcon>,
    mut stacks: Local<ContainerStacks>,
    size: Res<GuiSize>,
    pointer: Res<GuiPointer>,
    mut layer: Single<(&mut GuiLayer, &mut Tooltip), With<ContainerLayer>>,
) {
    let (layer, tooltip) = &mut *layer;
    layer.redraw();
    tooltip.clear();
    let stacks = &mut *stacks;
    let Ok((player, player_menus)) = player.single() else {
        return;
    };
    let occupant = |slot: SlotRef| holders.get(slot.holder).ok()?.get(usize::from(slot.index));
    let icon_of = |stack| icons.get(stack).ok().copied();
    let Some(open) = player_menus.open() else {
        return;
    };
    let Ok((layout, parts, title, figure)) = menus.get(open) else {
        return;
    };
    if let Some(language) = language {
        stacks.labels.follow(open, title, language.into());
    }
    if screens.on_top(player_menus) != Some(MenuScreenKind::Container) {
        return;
    }
    let (Some(atlas), Some(font), Some(geometry)) = (atlas, font, MenuGeometry::of_layout(layout))
    else {
        return;
    };
    stacks.open.collect(layout, parts, player.cursor, occupant);
    let no_drag = DragPreview::default();
    menu_screen(
        layer,
        geometry,
        MenuContents {
            stacks: &stacks.open,
            drag: drag.as_deref().map_or(&no_drag, ShownDragPreview::preview),
            size: *size,
            cursor: pointer.point().ivec2(),
            figure: figure
                .and_then(|figure| figure.0)
                .map(|placement| placement.rect),
        },
        &stacks.labels,
        &atlas,
        &font,
        icon_of,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::container_screen::ContainerScreen;
    use crate::hotbar::{HotbarLayer, hotbar_draw};
    use bevy::prelude::{ButtonInput, KeyCode, UVec2};
    use mcrs_minecraft_engine_inventory_menu::{MenuButtons, MenuCommandsExt};
    use mcrs_minecraft_engine_item::{ItemCommandsExt, ItemPlugin, StackCommandsExt};
    use mcrs_minecraft_gui_primitives::gui_test_assets::{self, MODELS, TABLE};
    use mcrs_minecraft_gui_scene::SceneIcon;
    use mcrs_minecraft_gui_screen::GuiScreenPlugin;
    use mcrs_minecraft_gui_slots::SlotIconPlugin;
    use mcrs_minecraft_inventory_file::PlayerItems;
    use mcrs_minecraft_item_component::{Count, Kind};
    use mcrs_minecraft_item_shape::{NameLookup, NameTable};
    use mcrs_minecraft_item_stack::ItemStack;
    use mcrs_minecraft_menu_key::menu_keys::MenuType;
    use mcrs_minecraft_player_holders::{PlayerHoldersPlugin, restore_holders};
    use mcrs_minecraft_resource::ResourceLocation;

    fn stack(path: &str, count: u8) -> ItemStack {
        let name = format!("minecraft:{path}");
        let location = ResourceLocation::read(&name).unwrap();
        let kind = Kind(TABLE.id(NameTable::Item, location).unwrap());
        ItemStack::new(kind, Count::new(count).unwrap())
    }

    fn icon_app() -> App {
        let mut app = App::new();
        app.insert_resource(*TABLE)
            .insert_resource({
                let mut models = MODELS.clone();
                models.grass_colormap = None;
                models
            })
            .add_plugins((ItemPlugin::default(), SlotIconPlugin));
        app
    }

    #[test]
    fn a_steady_frame_draws_the_slot_icons_of_full_holders_without_allocation() {
        let mut app = icon_app();
        crate::menu_test_app::insert_gui_assets(app.world_mut());
        app.insert_resource(GuiSize {
            width: gui_test_assets::GUI.width,
            height: gui_test_assets::GUI.height,
            scale: 1,
            framebuffer: UVec2::new(
                gui_test_assets::GUI.width.unsigned_abs(),
                gui_test_assets::GUI.height.unsigned_abs(),
            ),
        })
        .insert_resource(GuiPointer::new(bevy::math::DVec2::ZERO))
        .init_resource::<ButtonInput<KeyCode>>()
        .add_plugins((GuiScreenPlugin, PlayerHoldersPlugin));
        let world = app.world_mut();
        world.spawn(HotbarLayer);
        world.spawn(ContainerLayer);
        let player = world.spawn_empty().id();
        world
            .run_system_cached_with(restore_holders, (player, PlayerItems::default()))
            .unwrap();
        world.flush();
        let chest = world.spawn(Slots::new(27)).id();
        let cursor = world.get::<PlayerHolders>(player).unwrap().cursor;
        let mut commands = world.commands();
        commands.entity(player).open_menu(
            MenuLayout::of(MenuType::Generic9x3).unwrap(),
            MenuParts::new([chest, player]).unwrap(),
            MenuButtons::default(),
        );
        let places = (0..27).map(|index| (chest, index));
        let places = places.chain((0..36).map(|index| (player, index)));
        for (holder, index) in places.chain([(cursor, 0)]) {
            commands
                .spawn_stack(stack("stone", 5))
                .put_at(holder, index);
        }
        world.flush();
        let menu = world.get::<Menus>(player).unwrap().open().unwrap();
        world.entity_mut(menu).insert(ContainerScreen);
        app.update();

        let world = app.world_mut();
        let draw_hotbar = world.register_system(hotbar_draw);
        let draw_container = world.register_system(container_draw);
        let mut layers = world.query::<&mut GuiLayer>();
        let mut frame = |world: &mut World| {
            for mut layer in layers.iter_mut(world) {
                layer.redraw();
            }
            world.run_system(draw_hotbar).unwrap();
            world.run_system(draw_container).unwrap();
        };
        frame(world);
        frame(world);
        let before = mcrs_test_alloc::allocations();
        frame(world);
        let allocations = mcrs_test_alloc::allocations() - before;
        let icons: Vec<SceneIcon> = layers
            .iter(world)
            .flat_map(|layer| layer.icons().iter().copied())
            .collect();
        assert_eq!(
            icons.len(),
            9 + 27 + 36 + 1,
            "the hotbar, the chest, the player inventory and the carried stack"
        );
        assert!(
            icons.iter().all(|icon| icon.overlay.count == 5),
            "each icon carries the count of its stack"
        );
        assert_eq!(allocations, 0, "no slot changed since the last frame");
    }
}
