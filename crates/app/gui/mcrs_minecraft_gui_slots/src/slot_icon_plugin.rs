use bevy::app::{App, Plugin, Update};
use bevy::prelude::{
    Commands, DetectChanges, DetectChangesMut, Entity, IntoScheduleConfigs, Local, MessageReader,
    Query, Res, SystemCondition, on_message, resource_changed, resource_exists,
    resource_exists_and_changed,
};
use mcrs_minecraft_client_connection::ClientNetworkSystems;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_slots::SlotChanged;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_gui_item_icon::SlotIcon;
use mcrs_minecraft_inventory_input::InventoryClientSet;
use mcrs_minecraft_item_icon::IconSources;
use mcrs_minecraft_item_model::case_links::CaseLinks;
use mcrs_minecraft_item_model::item_model_bake::ItemModels;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::StackWithTable;
use mcrs_minecraft_registries::CurrentRegistries;

pub struct SlotIconPlugin;

impl Plugin for SlotIconPlugin {
    fn build(&self, app: &mut App) {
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
                .run_if(
                    resource_exists::<ItemTable>
                        .and_then(resource_exists::<ItemModels>)
                        .and_then(
                            on_message::<SlotChanged>
                                .or_else(resource_changed::<ItemModels>)
                                .or_else(resource_changed::<ItemTable>)
                                .or_else(resource_exists_and_changed::<CurrentRegistries>)
                                .or_else(resource_exists_and_changed::<CaseLinks>),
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

fn project_slot_icons(
    models: Res<ItemModels>,
    table: Res<ItemTable>,
    registries: Option<Res<CurrentRegistries>>,
    links: Option<Res<CaseLinks>>,
    mut changes: MessageReader<SlotChanged>,
    holders: Query<&Slots>,
    mut icons: Query<&mut SlotIcon>,
    mut stacks: Stacks,
    mut dirty: Local<Vec<Entity>>,
    mut commands: Commands,
) {
    dirty.clear();
    let registries_changed = registries.as_ref().is_some_and(DetectChanges::is_changed);
    let links_changed = links.as_ref().is_some_and(DetectChanges::is_changed);
    if models.is_changed() || table.is_changed() || registries_changed || links_changed {
        changes.clear();
        for slots in &holders {
            dirty.extend(slots.occupied());
        }
    } else {
        for change in changes.read() {
            let slot = change.slot;
            dirty.extend(slot.stack(&holders));
        }
    }
    dirty.sort_unstable();
    dirty.dedup();
    let sources = IconSources {
        models: &models,
        registries: registries.as_deref().map(|registries| &**registries),
        links: links.as_deref(),
    };
    for &stack in &dirty {
        let Some(value) = stacks.to_value(stack) else {
            continue;
        };
        let view = StackWithTable::new(&value, &*table);
        let projected = SlotIcon::of(view, &sources);
        match icons.get_mut(stack) {
            Ok(mut slot) => {
                slot.set_if_neq(projected);
            }
            Err(_) => {
                commands.entity(stack).try_insert(projected);
            }
        }
    }
}

#[cfg(test)]
mod tests {

    use bevy::app::App;
    use bevy::prelude::DetectChanges;
    use mcrs_minecraft_engine_item::HolderCommandsExt;
    use mcrs_minecraft_engine_item::ItemCommandsExt;
    use mcrs_minecraft_engine_item::ItemPlugin;
    use mcrs_minecraft_engine_item::StackCommandsExt;
    use mcrs_minecraft_item_component_key::component_type::ComponentType;
    use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;

    use mcrs_minecraft_item_stack::Count;
    use mcrs_minecraft_item_stack::ItemStack;
    use mcrs_minecraft_item_stack::Kind;
    use mcrs_minecraft_item_stack::PatchEntry;
    use mcrs_minecraft_item_stack::UndecodedWireValue;
    use mcrs_minecraft_registry_fixtures::test_registries;
    use mcrs_minecraft_resource::ResourceLocation;

    use mcrs_minecraft_gui_fixtures::gui_test_assets::{MODELS, TABLE};
    use mcrs_minecraft_item_icon::resolve;
    use mcrs_minecraft_item_model::item_model_asset::DisplayContext;
    use mcrs_minecraft_item_model::item_model_context::ItemModelContext;

    use super::*;

    const GUI: ItemModelContext = ItemModelContext::new(DisplayContext::Gui);

    fn stack(path: &str, count: u8) -> ItemStack {
        let name = format!("minecraft:{path}");
        let location = ResourceLocation::read(&name).unwrap();
        let kind = Kind(TABLE.id(location).unwrap());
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
                (slot.icon, slot.last_changed())
            };
            let expected = |path| {
                let stack = stack(path, 1);
                let view = StackWithTable::new(&stack, &*TABLE);
                let sources = IconSources {
                    models: &MODELS,
                    registries: None,
                    links: None,
                };
                resolve(view, &sources, &GUI)
            };
            let (stick, stone) = (expected("stick"), expected("stone"));
            assert_ne!(stick, stone);
            let (icon, built) = changed(&app, second);
            assert_eq!(icon, stick);
            let (_, first_built) = changed(&app, first);
            let third = occupant(&app, holder, 2);
            let untouched = changed(&app, third);

            app.update();
            assert_eq!(changed(&app, first), (stick, first_built));
            assert_eq!(changed(&app, second), (stick, built));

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
            assert_eq!(changed(&app, replaced).0, stone);
            let (icon, rebuilt) = changed(&app, second);
            assert_eq!(icon, stick);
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

        #[test]
        fn slot_icons_rebuild_for_changed_slots_and_new_registries() {
            the_system_rebuilds_only_the_stacks_of_changed_slots();
            new_registries_rebuild_the_icon_of_a_trimmed_armour_piece();
        }
    }
}
