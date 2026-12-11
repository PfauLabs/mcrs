use bevy_app::Update;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::query::Changed;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_engine_item::StackCommandsExt;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::Damage;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack::MaxDamage;
use mcrs_minecraft_item_stack::Patch;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::StackWithTable;

use crate::fixture::LORED;
use crate::fixture::PLAIN;
use crate::fixture::SWORD;
use crate::fixture::TABLE;
use crate::fixture::app;
use crate::fixture::count;
use crate::fixture::spawn;
use crate::fixture::value;

#[derive(Component)]
struct Held;

#[derive(Resource, Default)]
struct Sent(Vec<ItemStack>);

fn wear(
    mut commands: Commands,
    table: Res<ItemTable>,
    mut stacks: Stacks,
    tools: Query<(Entity, &Kind, &Count, &Patch)>,
) {
    for (stack, kind, count, patch) in &tools {
        let view = StackWithTable::from_parts(*kind, *count, patch, &*table);
        let max: Option<MaxDamage> = mcrs_minecraft_item_shape::Holds::get(&view);
        let damage: Option<Damage> = mcrs_minecraft_item_shape::Holds::get(&view);
        let (Some(max), Some(damage)) = (max, damage) else {
            continue;
        };
        let worn = damage.0 + 1;
        if worn >= max.0 {
            commands.entity(stack).consume(1);
        } else if let Some(value) = stacks.to_value(stack)
            && let Ok(worn_value) = value.set_typed(Damage(worn), &NoNames, &*table)
        {
            commands
                .entity(stack)
                .insert(worn_value.as_template().patch().clone());
        }
    }
}

fn sign(mut commands: Commands, stacks: Stacks, held: Query<Entity, With<Held>>) {
    for stack in &held {
        let signs = stacks
            .view(stack)
            .and_then(|view| mcrs_minecraft_item_shape::Holds::<Damage>::get(&view))
            .map_or(0, |damage| damage.0);
        commands.entity(stack).set(Damage(signs + 1));
    }
}

fn send_slots(mut stacks: Stacks, changed: Query<Entity, Changed<Count>>, mut sent: ResMut<Sent>) {
    for stack in &changed {
        sent.0.extend(stacks.to_value(stack));
    }
}

#[test]
fn wear_breaks_the_tool_at_its_max_damage() {
    let mut app = app();
    app.add_systems(Update, wear);
    let sword = spawn(app.world_mut(), ItemStack::new(SWORD, count(1)));

    app.update();
    assert_eq!(
        value(app.world_mut(), sword),
        Some(
            ItemStack::new(SWORD, count(1))
                .set_typed(Damage(1), &NoNames, &*TABLE)
                .expect("a value in range")
        )
    );
    app.update();
    app.update();
    assert!(app.world().get_entity(sword).is_err());
}

#[test]
fn consume_lowers_the_count_and_despawns_at_zero() {
    let mut app = app();
    let stack = spawn(app.world_mut(), ItemStack::new(PLAIN, count(5)));

    app.world_mut().commands().entity(stack).consume(2);
    app.world_mut().flush();
    assert_eq!(app.world().get::<Count>(stack), Some(&count(3)));

    app.world_mut().commands().entity(stack).consume(3);
    app.world_mut().flush();
    assert!(app.world().get_entity(stack).is_err());
}

#[test]
fn sign_raises_the_damage_or_sets_one() {
    let mut app = app();
    app.add_systems(Update, sign);
    let lored = spawn(
        app.world_mut(),
        ItemStack::new(LORED, count(1))
            .set_typed(Damage(1), &NoNames, &*TABLE)
            .expect("a value in range"),
    );
    let plain = spawn(app.world_mut(), ItemStack::new(PLAIN, count(1)));
    app.world_mut().entity_mut(lored).insert(Held);
    app.world_mut().entity_mut(plain).insert(Held);

    app.update();

    let world = app.world_mut();
    assert_eq!(
        value(world, lored),
        Some(
            ItemStack::new(LORED, count(1))
                .set_typed(Damage(2), &NoNames, &*TABLE)
                .expect("a value in range")
        )
    );
    assert_eq!(
        value(world, plain),
        Some(
            ItemStack::new(PLAIN, count(1))
                .set_typed(Damage(1), &NoNames, &*TABLE)
                .expect("a value in range")
        )
    );
}

#[test]
fn send_slots_sends_the_value_of_each_changed_count() {
    let mut app = app();
    app.init_resource::<Sent>().add_systems(Update, send_slots);
    let stack = spawn(app.world_mut(), ItemStack::new(PLAIN, count(2)));

    app.update();
    app.world_mut().commands().entity(stack).consume(1);
    app.update();
    app.update();

    let sent = &app.world().resource::<Sent>().0;
    let expected = [
        ItemStack::new(PLAIN, count(2)),
        ItemStack::new(PLAIN, count(1)),
    ];
    assert_eq!(sent.len(), expected.len(), "{sent:?}");
    assert_eq!(sent[..], expected, "{sent:?}");
}
