use bevy::app::{App, Plugin, Update};
use bevy::ecs::system::SystemParam;
use bevy::prelude::{
    Added, Changed, Commands, DetectChanges, DetectChangesMut, Entity, IntoScheduleConfigs, Local,
    MessageReader, Query, Res, SystemCondition, With, any_component_removed, any_match_filter,
    on_message, resource_changed, resource_exists, resource_exists_and_changed,
};
use mcrs_minecraft_client_connection::ClientNetworkSystems;
use mcrs_minecraft_client_session::LocalPlayer;
use mcrs_minecraft_engine_inventory_menu::{MenuParts, Menus};
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_slots::{InSlot, SlotChanged, Slots};
use mcrs_minecraft_gui_item_icon::{DynamicIconContext, SlotIcon};
use mcrs_minecraft_gui_screen::ScreenEntry;
use mcrs_minecraft_inventory_input::InventoryClientSet;
use mcrs_minecraft_inventory_menu::MenuLayout;
use mcrs_minecraft_item_icon::IconSources;
use mcrs_minecraft_item_model::case_links::CaseLinks;
use mcrs_minecraft_item_model::item_model_asset::DisplayContext;
use mcrs_minecraft_item_model::item_model_bake::ItemModels;
use mcrs_minecraft_item_model::item_model_context::ItemModelContext;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_menu_geometry::MenuGeometry;
use mcrs_minecraft_player_holders::PlayerHolders;
use mcrs_minecraft_registries::CurrentRegistries;

use crate::dynamic_icons::{self, DynamicIconSystems};

pub struct SlotIconPlugin;

impl Plugin for SlotIconPlugin {
    fn build(&self, app: &mut App) {
        dynamic_icons::add_systems(app);
        app.add_systems(
            Update,
            link_item_models.before(project_slot_icons).run_if(
                resource_exists::<ItemTable>
                    .and_then(resource_exists::<ItemModels>)
                    .and_then(
                        resource_changed::<ItemModels>
                            .or_else(resource_changed::<ItemTable>)
                            .or_else(resource_exists_and_changed::<CurrentRegistries>),
                    ),
            ),
        );
        app.add_systems(
            Update,
            project_slot_icons
                .after(ClientNetworkSystems::Receive)
                .after(InventoryClientSet::Predict)
                .after(DynamicIconSystems)
                .run_if(
                    resource_exists::<ItemTable>
                        .and_then(resource_exists::<ItemModels>)
                        .and_then(
                            on_message::<SlotChanged>
                                .or_else(resource_changed::<ItemModels>)
                                .or_else(resource_changed::<ItemTable>)
                                .or_else(resource_exists_and_changed::<CurrentRegistries>)
                                .or_else(resource_exists_and_changed::<CaseLinks>)
                                .or_else(resource_exists_and_changed::<DynamicIconContext>)
                                .or_else(any_match_filter::<Added<ScreenEntry>>)
                                .or_else(any_component_removed::<ScreenEntry>)
                                .or_else(any_match_filter::<Changed<Menus>>),
                        ),
                ),
        );
    }
}

fn link_item_models(
    models: Res<ItemModels>,
    table: Res<ItemTable>,
    registries: Option<Res<CurrentRegistries>>,
    mut commands: Commands,
) {
    let links = match registries.as_deref() {
        Some(registries) => models.link(&RegistryNames::new(registries, &table), registries),
        None => CaseLinks::default(),
    };
    commands.insert_resource(links);
}

#[derive(SystemParam)]
struct SlotSeedQueries<'w, 's> {
    player:
        Query<'w, 's, (Entity, &'static PlayerHolders, Option<&'static Menus>), With<LocalPlayer>>,
    menus: Query<'w, 's, (&'static MenuLayout, &'static MenuParts), With<ScreenEntry>>,
    in_slots: Query<'w, 's, &'static InSlot>,
}

#[derive(Clone, Copy)]
struct SlotSeedContext<'a> {
    player: Option<(Entity, PlayerHolders)>,
    open_menu: Option<(&'a MenuLayout, &'a MenuParts, MenuGeometry)>,
}

impl SlotSeedContext<'_> {
    fn context<'a>(
        &self,
        dynamic: Option<&'a DynamicIconContext>,
        in_slot: Option<InSlot>,
    ) -> ItemModelContext<'a> {
        let Some(dynamic) = dynamic else {
            return ItemModelContext::new(DisplayContext::Gui);
        };
        let Some(in_slot) = in_slot else {
            return dynamic.context(0);
        };
        if let Some((_, holders)) = self.player {
            if in_slot.holder() == holders.craft_result {
                return dynamic.preview_context();
            }
            if in_slot.holder() == holders.cursor {
                return dynamic.context(0);
            }
        }
        if let Some((layout, parts, geometry)) = self.open_menu {
            let target = in_slot.slot_ref();
            for menu_index in 0..layout.len() {
                if layout.entry(menu_index).and_then(|entry| parts.slot(entry)) == Some(target)
                    && let Some(corner) = geometry.entry(menu_index)
                {
                    return dynamic.context(
                        corner
                            .x
                            .wrapping_add(corner.y.wrapping_mul(geometry.width())),
                    );
                }
            }
        }
        if let Some((player, _)) = self.player
            && in_slot.holder() == player
        {
            let index = in_slot.index();
            if index < 9 {
                return dynamic.context(i32::from(index) + 1);
            }
            if index == 40 {
                return dynamic.context(10);
            }
        }
        dynamic.context(i32::from(in_slot.index()).wrapping_add(11))
    }
}

fn project_slot_icons(
    models: Res<ItemModels>,
    table: Res<ItemTable>,
    registries: Option<Res<CurrentRegistries>>,
    links: Option<Res<CaseLinks>>,
    dynamic: Option<Res<DynamicIconContext>>,
    mut changes: MessageReader<SlotChanged>,
    holders: Query<&Slots>,
    seed_queries: SlotSeedQueries,
    mut icons: Query<(Entity, &mut SlotIcon)>,
    stacks: Stacks,
    mut dirty: Local<Vec<Entity>>,
    mut last_open_menu: Local<Option<Entity>>,
    mut commands: Commands,
) {
    dirty.clear();
    let registries_changed = registries.as_ref().is_some_and(DetectChanges::is_changed);
    let links_changed = links.as_ref().is_some_and(DetectChanges::is_changed);
    let dynamic_changed = dynamic.as_ref().is_some_and(DetectChanges::is_changed);
    let full_rebuild =
        models.is_changed() || table.is_changed() || registries_changed || links_changed;
    if full_rebuild {
        changes.clear();
        for slots in &holders {
            dirty.extend(slots.occupied());
        }
    } else {
        for change in changes.read() {
            let slot = change.slot;
            let occupant = holders
                .get(slot.holder)
                .ok()
                .and_then(|slots| slots.get(usize::from(slot.index)));
            dirty.extend(occupant);
        }
    }
    let sources = IconSources {
        models: &models,
        registries: registries.as_deref().map(|registries| &**registries),
        links: links.as_deref(),
    };
    let (player, open_menu) = match seed_queries.player.single() {
        Ok((entity, player_holders, player_menus)) => {
            let open = player_menus
                .and_then(Menus::open)
                .and_then(|menu| {
                    seed_queries
                        .menus
                        .get(menu)
                        .ok()
                        .map(|(layout, parts)| (menu, layout, parts))
                })
                .and_then(|(menu, layout, parts)| {
                    MenuGeometry::of_layout(layout).map(|geometry| (menu, layout, parts, geometry))
                });
            (Some((entity, *player_holders)), open)
        }
        Err(_) => (None, None),
    };
    let open_menu_entity = open_menu.map(|(menu, _, _, _)| menu);
    let screen_changed = open_menu_entity != *last_open_menu;
    *last_open_menu = open_menu_entity;
    let seed_ctx = SlotSeedContext {
        player,
        open_menu: open_menu.map(|(_, layout, parts, geometry)| (layout, parts, geometry)),
    };
    if !dirty.is_empty() {
        dirty.sort_unstable();
        dirty.dedup();
        for &stack in &dirty {
            let Some(view) = stacks.view(stack) else {
                continue;
            };
            let in_slot = seed_queries.in_slots.get(stack).ok().copied();
            let context = seed_ctx.context(dynamic.as_deref(), in_slot);
            let projected = SlotIcon::of_context(view, &sources, &context);
            match icons.get_mut(stack) {
                Ok((_, mut slot)) => {
                    slot.set_if_neq(projected);
                }
                Err(_) => {
                    commands.entity(stack).try_insert(projected);
                }
            }
        }
    }
    if (dynamic_changed || screen_changed) && !full_rebuild {
        for (entity, mut slot) in &mut icons {
            if !slot.icon.is_dynamic() {
                continue;
            }
            let Some(view) = stacks.view(entity) else {
                continue;
            };
            let in_slot = seed_queries.in_slots.get(entity).ok().copied();
            let context = seed_ctx.context(dynamic.as_deref(), in_slot);
            let projected = SlotIcon::of_context(view, &sources, &context);
            slot.set_if_neq(projected);
        }
    }
}

#[cfg(test)]
mod tests {

    use bevy::app::App;
    use bevy::math::DVec3;
    use bevy::prelude::DetectChanges;
    use mcrs_minecraft_engine_item::HolderCommandsExt;
    use mcrs_minecraft_engine_item::ItemCommandsExt;
    use mcrs_minecraft_engine_item::ItemPlugin;
    use mcrs_minecraft_engine_item::StackCommandsExt;
    use mcrs_minecraft_gui_item_icon::DynamicTickInput;
    use mcrs_minecraft_item_component_key::component_type::ComponentType;
    use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
    use mcrs_minecraft_item_model::item_model_context::TickingState;
    use mcrs_minecraft_item_shape::NameLookup;
    use mcrs_minecraft_item_shape::NameTable;
    use mcrs_minecraft_item_stack::Count;
    use mcrs_minecraft_item_stack::ItemStack;
    use mcrs_minecraft_item_stack::Kind;
    use mcrs_minecraft_item_stack::PatchEntry;
    use mcrs_minecraft_item_stack::UndecodedWireValue;
    use mcrs_minecraft_model_file::model_file::GuiLight;
    use mcrs_minecraft_registry_fixtures::test_registries;
    use mcrs_minecraft_resource::ResourceLocation;

    use mcrs_minecraft_gui_fixtures::gui_test_assets::{MODELS, TABLE};
    use mcrs_minecraft_item_icon::resolve;
    use mcrs_minecraft_item_table::StackWithTable;

    use super::*;

    const GUI: ItemModelContext<'static> = ItemModelContext::new(DisplayContext::Gui);

    fn stack(path: &str, count: u8) -> ItemStack {
        let name = format!("minecraft:{path}");
        let location = ResourceLocation::read(&name).unwrap();
        let kind = Kind(TABLE.id(NameTable::Item, location).unwrap());
        ItemStack::new(kind, Count::new(count).unwrap())
    }

    fn with_wire(stack: ItemStack, kind: DataComponentType, bytes: Vec<u8>) -> ItemStack {
        let mut template = stack.into_template();
        template.put_entry(PatchEntry::Value(UndecodedWireValue::new(
            ComponentType(kind.id().number()),
            bytes,
        )));
        ItemStack::normalize(template, &*TABLE)
    }

    fn icon_app() -> App {
        let mut app = App::new();
        app.insert_resource(*TABLE)
            .insert_resource({
                let mut models = MODELS.clone();
                models.grass_colormap = None;
                models
            })
            .add_plugins((ItemPlugin, SlotIconPlugin));
        app
    }

    fn load(app: &mut App, stacks: Vec<Option<ItemStack>>) -> Entity {
        let world = app.world_mut();
        let holder = world.spawn_empty().id();
        world.commands().entity(holder).load_inventory(stacks);
        world.flush();
        app.update();
        holder
    }

    fn occupant(app: &App, holder: Entity, index: usize) -> Entity {
        app.world()
            .get::<Slots>(holder)
            .unwrap()
            .get(index)
            .unwrap()
    }

    mod jar {
        use super::*;

        fn the_system_rebuilds_only_the_stacks_of_changed_slots() {
            let mut app = icon_app();
            let holder = load(&mut app, vec![Some(stack("stick", 1)); 3]);
            let (first, second) = (occupant(&app, holder, 0), occupant(&app, holder, 1));
            let changed = |app: &App, stack: Entity| {
                let slot = app.world().entity(stack).get_ref::<SlotIcon>().unwrap();
                (slot.icon.gui_light(), slot.last_changed())
            };
            let (light, built) = changed(&app, second);
            assert_eq!(light, GuiLight::Front);
            let (_, first_built) = changed(&app, first);
            let third = occupant(&app, holder, 2);
            let untouched = changed(&app, third);

            app.update();
            assert_eq!(changed(&app, first), (GuiLight::Front, first_built));
            assert_eq!(changed(&app, second), (GuiLight::Front, built));

            let world = app.world_mut();
            let model = [&[15][..], b"minecraft:stone"].concat();
            world.commands().entity(first).despawn();
            world
                .commands()
                .spawn_stack(with_wire(
                    stack("stick", 1),
                    DataComponentType::ItemModel,
                    model,
                ))
                .put_at(holder, 0);
            world
                .commands()
                .entity(second)
                .insert(Count::new(2).unwrap())
                .touch();
            world.flush();
            app.update();
            let replaced = occupant(&app, holder, 0);
            assert_ne!(replaced, first);
            assert_eq!(changed(&app, replaced).0, GuiLight::Side);
            let (light, rebuilt) = changed(&app, second);
            assert_eq!(light, GuiLight::Front);
            assert_ne!(
                rebuilt, built,
                "a count change of a slot rebuilds its stack"
            );
            assert_eq!(
                app.world().get::<SlotIcon>(second).unwrap().overlay.count,
                2
            );
            assert_eq!(
                changed(&app, third),
                untouched,
                "an unchanged slot keeps its icon"
            );
        }

        fn new_registries_rebuild_the_icon_of_a_trimmed_armour_piece() {
            let mut app = icon_app();
            let chestplate = with_wire(
                stack("iron_chestplate", 1),
                DataComponentType::Trim,
                vec![1, 1],
            );
            let holder = load(&mut app, vec![Some(chestplate.clone())]);
            let projected = occupant(&app, holder, 0);
            let icon = |app: &App| app.world().get::<SlotIcon>(projected).unwrap().icon;
            let expected = |registries| {
                let view = StackWithTable::new(&chestplate, &*TABLE);
                let sources = IconSources {
                    models: &MODELS,
                    registries,
                    links: None,
                };
                resolve(view, &sources, &GUI)
            };
            let (plain, trimmed) = (expected(None), expected(Some(test_registries())));
            assert_ne!(plain, trimmed, "the trim material picks its own model");
            assert_eq!(icon(&app), plain);

            app.insert_resource(CurrentRegistries::new(test_registries().clone()));
            app.update();
            assert_eq!(icon(&app), trimmed);
        }

        fn slot_seed_context_follows_preview_cursor_menu_and_hotbar_rules() {
            let mut app = App::new();
            let world = app.world_mut();
            let player = world.spawn_empty().id();
            let cursor = world.spawn_empty().id();
            let craft_grid = world.spawn_empty().id();
            let craft_result = world.spawn_empty().id();
            let holders = PlayerHolders {
                cursor,
                craft_grid,
                craft_result,
            };
            let mut dynamic = DynamicIconContext::default();
            dynamic.set_dimension(ResourceLocation::read("minecraft:overworld").unwrap());
            dynamic.apply_tick(DynamicTickInput {
                position: DVec3::new(0.5, 64.0, 0.5),
                yaw_deg: 0.0,
                ticking: TickingState::Running,
                game_time: 10,
                sun_angle_turns: 0.0,
                moon_phase_turns: 0.0,
            });
            let seed_of = |ctx: &SlotSeedContext<'_>, in_slot: InSlot| {
                ctx.context(Some(&dynamic), Some(in_slot))
                    .holder
                    .map(|holder| holder.seed)
            };
            let closed = SlotSeedContext {
                player: Some((player, holders)),
                open_menu: None,
            };
            let craft_result_ctx =
                closed.context(Some(&dynamic), Some(InSlot::new_raw(craft_result, 0)));
            assert_eq!(craft_result_ctx.holder, None);
            assert_eq!(
                craft_result_ctx.dimension,
                Some(ResourceLocation::read("minecraft:overworld").unwrap())
            );
            assert_eq!(seed_of(&closed, InSlot::new_raw(craft_result, 0)), None);
            assert_eq!(seed_of(&closed, InSlot::new_raw(cursor, 0)), Some(0));
            assert_eq!(seed_of(&closed, InSlot::new_raw(player, 0)), Some(1));
            assert_eq!(seed_of(&closed, InSlot::new_raw(player, 8)), Some(9));
            assert_eq!(seed_of(&closed, InSlot::new_raw(player, 40)), Some(10));
            assert_eq!(seed_of(&closed, InSlot::new_raw(player, 15)), Some(26));

            let layout = MenuLayout::INVENTORY;
            let parts = MenuParts::new([player, craft_grid, craft_result]).unwrap();
            let geometry = MenuGeometry::of_layout(&layout).unwrap();
            let open = SlotSeedContext {
                player: Some((player, holders)),
                open_menu: Some((&layout, &parts, geometry)),
            };
            assert_eq!(seed_of(&open, InSlot::new_raw(craft_result, 0)), None);
            assert_eq!(seed_of(&open, InSlot::new_raw(cursor, 0)), Some(0));
            let expected_menu_seed = |menu_index: u16| {
                let corner = geometry.entry(menu_index).unwrap();
                Some(
                    corner
                        .x
                        .wrapping_add(corner.y.wrapping_mul(geometry.width())),
                )
            };
            let hotbar_0_entry = (0..layout.len())
                .find(|&i| {
                    layout.entry(i).and_then(|e| parts.slot(e))
                        == Some(InSlot::new_raw(player, 0).slot_ref())
                })
                .unwrap();
            let offhand_entry = (0..layout.len())
                .find(|&i| {
                    layout.entry(i).and_then(|e| parts.slot(e))
                        == Some(InSlot::new_raw(player, 40).slot_ref())
                })
                .unwrap();
            assert_eq!(
                seed_of(&open, InSlot::new_raw(player, 0)),
                expected_menu_seed(hotbar_0_entry)
            );
            assert_eq!(
                seed_of(&open, InSlot::new_raw(player, 40)),
                expected_menu_seed(offhand_entry)
            );
        }

        #[test]
        fn slot_icons_rebuild_for_changed_slots_and_new_registries() {
            the_system_rebuilds_only_the_stacks_of_changed_slots();
            new_registries_rebuild_the_icon_of_a_trimmed_armour_piece();
            slot_seed_context_follows_preview_cursor_menu_and_hotbar_rules();
        }
    }
}
