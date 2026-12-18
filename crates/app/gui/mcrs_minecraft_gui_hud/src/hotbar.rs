use bevy::math::{IRect, IVec2};
use bevy::prelude::*;
use mcrs_minecraft_attack_cooldown::AttackCounter;
use mcrs_minecraft_client_options::{AttackIndicatorMode, ClientOptions};
use mcrs_minecraft_client_world::GuiTick;
use mcrs_minecraft_engine_inventory_menu::MenuParts;
use mcrs_minecraft_engine_inventory_menu::Menus;
use mcrs_minecraft_engine_slots::Selected;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_gui_atlas::{StitchRequest, StitchRequests};
use mcrs_minecraft_inventory_menu::MenuLayout;
use mcrs_minecraft_item::slots;
use mcrs_minecraft_item_icon::Overlays;
use mcrs_minecraft_player_holders::PlayerHolders;
use mcrs_minecraft_resource::ResourceLocation;

use crate::attack_indicator::{
    AttackCharge, HOTBAR_INDICATOR, HOTBAR_INDICATOR_ABOVE_BOTTOM, HOTBAR_INDICATOR_GAP, charging,
    hotbar_attack_indicator, indicator_mode,
};
use crate::hud_visibility::{HudVisibility, hud_hidden};
use mcrs_minecraft_gui_item_icon::ItemIcons;
use mcrs_minecraft_gui_item_icon::SlotIcon;
use mcrs_minecraft_gui_scene::GuiBand;
use mcrs_minecraft_gui_scene::GuiLayer;
use mcrs_minecraft_gui_scene::GuiPhase;
use mcrs_minecraft_gui_scene::GuiQuad;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_scene::layer_stale;
use mcrs_minecraft_gui_scene::sprite;
use mcrs_minecraft_gui_session::LevelLoadingScreen;
use mcrs_minecraft_gui_slots::MenuStacks;
use mcrs_minecraft_gui_slots::redraws_on;

const HOTBAR_ATTACK_INDICATOR_SPRITES: [&str; 2] = [
    "minecraft:hud/hotbar_attack_indicator_background",
    "minecraft:hud/hotbar_attack_indicator_progress",
];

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
        "hud/hotbar",
    ));
    layer.push(sprite(
        IVec2::new(cx - 91 - 1 + i32::from(selected) * 20, h - 22 - 1),
        IVec2::new(24, 23),
        "hud/hotbar_selection",
    ));
    if offhand.is_some() {
        layer.push(sprite(
            IVec2::new(cx - 91 - 29, h - 23),
            IVec2::new(29, 24),
            "hud/hotbar_offhand_left",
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

fn push_hotbar_attack_indicator(layer: &mut GuiLayer, size: GuiSize, progress: i32) {
    let at = IVec2::new(
        (size.width / 2) + 91 + HOTBAR_INDICATOR_GAP,
        size.height - HOTBAR_INDICATOR_ABOVE_BOTTOM,
    );
    layer.push(sprite(
        at,
        HOTBAR_INDICATOR,
        "hud/hotbar_attack_indicator_background",
    ));
    let filled = progress.clamp(0, HOTBAR_INDICATOR.y);
    if filled > 0 {
        layer.push(GuiQuad::Clip {
            rect: IRect::from_corners(
                at + IVec2::new(0, HOTBAR_INDICATOR.y - filled),
                at + HOTBAR_INDICATOR,
            ),
        });
        layer.push(sprite(
            at,
            HOTBAR_INDICATOR,
            "hud/hotbar_attack_indicator_progress",
        ));
        layer.push(GuiQuad::EndClip);
    }
}

#[derive(Component, Default)]
#[require(GuiLayer = GuiLayer::new(GuiBand::Hud, 1))]
pub struct HotbarLayer;

#[derive(Default)]
pub(crate) struct HotbarStacks(MenuStacks);

pub(crate) fn hotbar_draw(
    player: Query<(
        &PlayerHolders,
        &Menus,
        &Selected,
        Option<&PlayerGameMode>,
        Option<&AttackCounter>,
        Option<&AttributeInstances>,
    )>,
    menus: Query<(&MenuLayout, &MenuParts)>,
    holders: Query<&Slots>,
    icons: Query<&SlotIcon>,
    mut stacks: Local<HotbarStacks>,
    (size, hud, options, tick, level_loading): (
        Res<GuiSize>,
        Option<Res<HudVisibility>>,
        Option<Res<ClientOptions>>,
        Option<Res<GuiTick>>,
        Query<(), With<LevelLoadingScreen>>,
    ),
    mut layer: Single<&mut GuiLayer, With<HotbarLayer>>,
) {
    layer.redraw();
    if hud_hidden(hud.as_deref()) || !level_loading.is_empty() {
        return;
    }
    let Ok((player, player_menus, selected, mode, counter, attributes)) = player.single() else {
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
    if indicator_mode(options.as_deref()) == AttackIndicatorMode::Hotbar {
        let attack = AttackCharge::of(counter, attributes, tick.as_deref());
        if let Some(progress) = hotbar_attack_indicator(attack) {
            push_hotbar_attack_indicator(&mut layer, *size, progress);
        }
    }
}

pub struct HotbarPlugin;

impl Plugin for HotbarPlugin {
    fn build(&self, app: &mut App) {
        app.world_mut()
            .get_resource_or_init::<StitchRequests>()
            .extend(
                HOTBAR_ATTACK_INDICATOR_SPRITES
                    .into_iter()
                    .filter_map(|path| ResourceLocation::new_static(path).ok())
                    .map(StitchRequest::Sprite),
            );
        app.world_mut().spawn(HotbarLayer);
        app.add_systems(
            PostUpdate,
            hotbar_draw
                .run_if(
                    layer_stale::<HotbarLayer>()
                        .or_else(any_match_filter::<Added<LevelLoadingScreen>>)
                        .or_else(any_component_removed::<LevelLoadingScreen>)
                        .or_else(resource_exists_and_changed::<HudVisibility>)
                        .or_else(resource_exists_and_changed::<ClientOptions>)
                        .or_else(resource_changed::<GuiTick>.and_then(charging))
                        .or_else(redraws_on::<(AttackCounter, AttributeInstances)>)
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
    use mcrs_minecraft_gui_item_icon::SlotIcon;
    use mcrs_minecraft_gui_primitives::gui_test_assets::{self, ATLAS, MODELS, TABLE, corpus_font};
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
            .add_plugins((ItemPlugin::default(), PlayerHoldersPlugin));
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
            .add_plugins((ItemPlugin::default(), SlotIconPlugin, PlayerHoldersPlugin));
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

    #[test]
    fn hotbar_attack_indicator_renders_only_in_hotbar_mode_while_charging() {
        use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
        use mcrs_minecraft_client_session::Player;
        use mcrs_minecraft_entity::attribute_bases;
        use mcrs_minecraft_entity_attribute::InstanceEdit;
        use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

        let mut app = App::new();
        let mut options = ClientOptions::default();
        options.attack_indicator = AttackIndicatorMode::Hotbar;
        app.insert_resource(*TABLE)
            .insert_resource(SIZE)
            .insert_resource(GuiTick(6))
            .insert_resource(options)
            .init_resource::<Time<Real>>()
            .add_plugins((ItemPlugin::default(), PlayerHoldersPlugin, HotbarPlugin));

        let mut attributes = AttributeInstances::new(attribute_bases(EntityType::Player).unwrap());
        let _ = attributes
            .apply(Attribute::AttackSpeed, &InstanceEdit::SetBase(1.6))
            .unwrap();
        let player = app
            .world_mut()
            .spawn((
                Player,
                PlayerGameMode(GameMode::Survival),
                AttackCounter::default(),
                attributes,
            ))
            .id();
        app.world_mut()
            .run_system_cached_with(restore_holders, (player, PlayerItems::default()))
            .unwrap();
        app.world_mut().flush();
        app.update();

        let has_indicator = |app: &mut App| {
            let mut layers = app
                .world_mut()
                .query_filtered::<&GuiLayer, With<HotbarLayer>>();
            let quads = layers.single(app.world()).unwrap().quads();
            let bg = quads.iter().any(|q| {
                matches!(
                    q,
                    GuiQuad::Sprite {
                        region: "hud/hotbar_attack_indicator_background",
                        ..
                    }
                )
            });
            let prog = quads.iter().any(|q| {
                matches!(
                    q,
                    GuiQuad::Sprite {
                        region: "hud/hotbar_attack_indicator_progress",
                        ..
                    }
                )
            });
            (bg, prog)
        };

        assert_eq!(has_indicator(&mut app), (true, true));

        app.world_mut().resource_mut::<GuiTick>().0 = 13;
        app.update();
        assert_eq!(has_indicator(&mut app), (false, false));

        app.world_mut().resource_mut::<GuiTick>().0 = 6;
        app.world_mut()
            .resource_mut::<ClientOptions>()
            .attack_indicator = AttackIndicatorMode::Off;
        app.update();
        assert_eq!(has_indicator(&mut app), (false, false));

        app.world_mut()
            .resource_mut::<ClientOptions>()
            .attack_indicator = AttackIndicatorMode::Crosshair;
        app.update();
        assert_eq!(has_indicator(&mut app), (false, false));

        app.world_mut()
            .resource_mut::<ClientOptions>()
            .attack_indicator = AttackIndicatorMode::Hotbar;
        app.update();
        assert_eq!(has_indicator(&mut app), (true, true));

        let corpus = mcrs_minecraft_resource_set::resource_set::ResourceSet::corpus().unwrap();
        for sprite_id in HOTBAR_ATTACK_INDICATOR_SPRITES {
            let path = format!(
                "minecraft/textures/gui/sprites/{}.png",
                sprite_id.trim_start_matches("minecraft:")
            );
            assert!(corpus.get(&path).is_some(), "{path} missing from corpus");
        }
    }
}
