use bevy::math::IVec2;
use bevy::prelude::*;
use mcrs_minecraft_engine_inventory_menu::MenuParts;
use mcrs_minecraft_engine_inventory_menu::Menus;
use mcrs_minecraft_engine_slots::Selected;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_inventory_menu::MenuLayout;
use mcrs_minecraft_item::slots;
use mcrs_minecraft_item_icon::Overlays;
use mcrs_minecraft_player_holders::PlayerHolders;

use crate::hud_visibility::hud_blocked;
use mcrs_minecraft_client_session::HudVisibility;
use mcrs_minecraft_gui_atlas::StitchRequests;
use mcrs_minecraft_gui_item_icon::ItemIcons;
use mcrs_minecraft_gui_item_icon::SlotIcon;
use mcrs_minecraft_gui_scene::GuiBand;
use mcrs_minecraft_gui_scene::GuiLayer;
use mcrs_minecraft_gui_scene::GuiPhase;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_scene::layer_stale;
use mcrs_minecraft_gui_scene::sprite;
use mcrs_minecraft_gui_screen::HidesHud;
use mcrs_minecraft_gui_slots::MenuStacks;
use mcrs_minecraft_gui_slots::redraws_on;

const HOTBAR: &str = "hud/hotbar";
const SELECTION: &str = "hud/hotbar_selection";
const OFFHAND_LEFT: &str = "hud/hotbar_offhand_left";

pub fn hotbar(
    layer: &mut GuiLayer,
    size: GuiSize,
    selected: u8,
    stacks: &MenuStacks,
    icon_of: impl Fn(Entity) -> Option<SlotIcon>,
) {
    let (cx, h) = (size.width / 2, size.height);
    let offhand = stacks.get(slots::OFFHAND);
    layer.push(sprite(
        IVec2::new(cx - 91, h - 22),
        IVec2::new(182, 22),
        HOTBAR,
    ));
    layer.push(sprite(
        IVec2::new(cx - 91 - 1 + i32::from(selected) * 20, h - 22 - 1),
        IVec2::new(24, 23),
        SELECTION,
    ));
    if offhand.is_some() {
        layer.push(sprite(
            IVec2::new(cx - 91 - 29, h - 23),
            IVec2::new(29, 24),
            OFFHAND_LEFT,
        ));
    }
    let y = h - 16 - 3;
    let mut draw = |stack: Option<Entity>, origin: IVec2| {
        if let Some(slot) = stack.and_then(&icon_of) {
            ItemIcons::draw_icon(layer, origin, slot.icon, slot.overlay, Overlays::Stack);
        }
    };
    for i in 0..9u16 {
        let origin = IVec2::new(cx - 90 + i32::from(i) * 20 + 2, y);
        draw(stacks.get(slots::HOTBAR.start + i), origin);
    }
    draw(offhand, IVec2::new(cx - 91 - 26, y));
}

#[derive(Component, Default)]
#[require(GuiLayer = GuiLayer::new(GuiBand::Hud, 2))]
pub struct HotbarLayer;

#[derive(Default)]
pub(crate) struct HotbarStacks(MenuStacks);

pub(crate) fn hotbar_draw(
    player: Query<(&PlayerHolders, &Menus, &Selected, Option<&PlayerGameMode>)>,
    menus: Query<(&MenuLayout, &MenuParts)>,
    holders: Query<&Slots>,
    icons: Query<&SlotIcon>,
    mut stacks: Local<HotbarStacks>,
    (size, hud, hides_hud): (
        Res<GuiSize>,
        Option<Res<HudVisibility>>,
        Query<(), With<HidesHud>>,
    ),
    mut layer: Single<&mut GuiLayer, With<HotbarLayer>>,
) {
    layer.redraw();
    if hud_blocked(hud.as_deref(), &hides_hud) {
        return;
    }
    let Ok((player, player_menus, selected, mode)) = player.single() else {
        return;
    };
    let occupant = |slot: SlotRef| holders.get(slot.holder).ok()?.get(usize::from(slot.index));
    let icon_of = |stack| icons.get(stack).ok().copied();
    if mode.is_some_and(|PlayerGameMode(mode)| *mode == GameMode::Spectator) {
        return;
    }
    let Some((layout, parts)) = player_menus
        .iter()
        .next()
        .and_then(|menu| menus.get(menu).ok())
    else {
        return;
    };
    stacks.0.collect(layout, parts, player.cursor, occupant);
    hotbar(&mut layer, *size, selected.0, &stacks.0, icon_of);
}

pub struct HotbarPlugin;

impl Plugin for HotbarPlugin {
    fn build(&self, app: &mut App) {
        app.world_mut().spawn(HotbarLayer);
        app.world_mut()
            .get_resource_or_init::<StitchRequests>()
            .extend([HOTBAR, SELECTION, OFFHAND_LEFT]);
        app.add_systems(
            PostUpdate,
            hotbar_draw
                .run_if(
                    layer_stale::<HotbarLayer>()
                        .or_else(redraws_on::<(HidesHud,)>)
                        .or_else(resource_exists_and_changed::<HudVisibility>)
                        .or_else(
                            redraws_on::<(
                                PlayerHolders,
                                Menus,
                                Selected,
                                PlayerGameMode,
                                MenuLayout,
                                MenuParts,
                                Slots,
                                SlotIcon,
                            )>,
                        ),
                )
                .in_set(GuiPhase::Draw),
        );
    }
}

#[cfg(test)]
mod tests {
    use std::sync::LazyLock;

    use super::*;
    use bevy::math::{IRect, UVec2};
    use bevy::prelude::{App, World};
    use mcrs_minecraft_engine_item::{ItemCommandsExt, ItemPlugin, StackCommandsExt};
    use mcrs_minecraft_gui_fixtures::gui_test_assets::{self, ATLAS, MODELS, TABLE, corpus_font};
    use mcrs_minecraft_gui_item_icon::SlotIcon;
    use mcrs_minecraft_gui_scene::{GuiQuad, GuiSize, SceneIcon, WHITE};
    use mcrs_minecraft_gui_slots::SlotIconPlugin;
    use mcrs_minecraft_inventory_file::PlayerItems;
    use mcrs_minecraft_item_icon::IconSources;
    use mcrs_minecraft_item_shape::{NameLookup, NameTable};
    use mcrs_minecraft_item_stack::ItemStack;
    use mcrs_minecraft_item_stack::{Count, Kind};
    use mcrs_minecraft_item_table::StackWithTable;
    use mcrs_minecraft_player_holders::{PlayerHoldersPlugin, restore_holders};
    use mcrs_minecraft_resource::ResourceLocation;

    const SIZE: GuiSize = GuiSize {
        width: 427,
        height: 240,
        scale: 2,
        framebuffer: UVec2::new(854, 480),
    };

    static ICON: LazyLock<SlotIcon> = LazyLock::new(|| {
        let stack = stone(1);
        let view = StackWithTable::new(&stack, &*TABLE);
        let sources = IconSources {
            models: &MODELS,
            registries: None,
            links: None,
        };
        SlotIcon::of(view, &sources)
    });

    fn stone(count: u8) -> ItemStack {
        let location = ResourceLocation::read("minecraft:stone").unwrap();
        let kind = Kind(TABLE.id(NameTable::Item, location).unwrap());
        ItemStack::new(kind, Count::new(count).unwrap())
    }

    fn player_stacks(filled: &[u16]) -> MenuStacks {
        let mut app = App::new();
        app.insert_resource(*TABLE)
            .add_plugins((ItemPlugin, PlayerHoldersPlugin));
        let world = app.world_mut();
        let player = world.spawn_empty().id();
        world
            .run_system_cached_with(restore_holders, (player, PlayerItems::default()))
            .unwrap();
        world.flush();
        let holders = *world.get::<PlayerHolders>(player).unwrap();
        let menu = world.get::<Menus>(player).unwrap().iter().next().unwrap();
        let layout = world.get::<MenuLayout>(menu).unwrap().clone();
        let parts = *world.get::<MenuParts>(menu).unwrap();
        for &index in filled {
            let stack = ItemStack::new(Kind(0), Count::new(1).unwrap());
            world.commands().spawn_stack(stack).put_at(player, index);
            world.flush();
        }
        let mut stacks = MenuStacks::default();
        stacks.collect(&layout, &parts, holders.cursor, |slot| {
            app.world()
                .get::<Slots>(slot.holder)?
                .get(usize::from(slot.index))
        });
        stacks
    }

    #[test]
    fn the_hotbar_lists_the_vanilla_rectangles_in_order() {
        let table = player_stacks(&[3, 40]);
        let mut layer = GuiLayer::new(GuiBand::Screen, 0);
        hotbar(&mut layer, SIZE, 3, &table, |_| Some(*ICON));
        let out = &layer.quads();
        let cx = 213;
        assert_eq!(
            out[0],
            GuiQuad::Sprite {
                rect: IRect::new(cx - 91, 218, cx + 91, 240),
                region: "hud/hotbar",
                color: WHITE
            }
        );
        assert_eq!(
            out[1],
            GuiQuad::Sprite {
                rect: IRect::new(cx - 92 + 60, 217, cx - 92 + 60 + 24, 240),
                region: "hud/hotbar_selection",
                color: WHITE
            }
        );
        assert!(
            matches!(out[2], GuiQuad::Sprite { rect, region: "hud/hotbar_offhand_left", .. } if rect.min == IVec2::new(cx - 120, 217))
        );
        assert!(
            matches!(out[3], GuiQuad::Icon { origin, .. } if origin == IVec2::new(cx - 90 + 62, 221))
        );
        assert!(
            matches!(out[4], GuiQuad::Icon { origin, .. } if origin == IVec2::new(cx - 117, 221))
        );
        assert_eq!(out.len(), 5);
    }

    #[test]
    fn a_steady_frame_draws_the_hotbar_icons_without_allocation() {
        let mut app = App::new();
        app.insert_resource(*TABLE)
            .insert_resource({
                let mut models = MODELS.clone();
                models.grass_colormap = None;
                models
            })
            .insert_resource(ATLAS.layout.clone())
            .insert_resource(corpus_font().clone())
            .insert_resource(GuiSize {
                width: gui_test_assets::GUI.width,
                height: gui_test_assets::GUI.height,
                scale: 1,
                framebuffer: UVec2::new(
                    gui_test_assets::GUI.width.unsigned_abs(),
                    gui_test_assets::GUI.height.unsigned_abs(),
                ),
            })
            .add_plugins((ItemPlugin, SlotIconPlugin, PlayerHoldersPlugin));
        let world = app.world_mut();
        world.spawn(HotbarLayer);
        let player = world.spawn_empty().id();
        world
            .run_system_cached_with(restore_holders, (player, PlayerItems::default()))
            .unwrap();
        world.flush();
        for index in 0..9 {
            world.commands().spawn_stack(stone(5)).put_at(player, index);
        }
        world.flush();
        app.update();

        let world = app.world_mut();
        let draw = world.register_system(hotbar_draw);
        let mut layers = world.query::<&mut GuiLayer>();
        let mut frame = |world: &mut World| {
            for mut layer in layers.iter_mut(world) {
                layer.redraw();
            }
            world.run_system(draw).unwrap();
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
        assert_eq!(icons.len(), 9, "one icon for each hotbar slot");
        assert!(
            icons.iter().all(|icon| icon.overlay.count == 5),
            "each icon carries the count of its stack"
        );
        assert_eq!(allocations, 0, "no slot changed since the last frame");
    }
}
