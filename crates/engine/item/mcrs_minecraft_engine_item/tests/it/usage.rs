use bevy_app::Update;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use mcrs_minecraft_engine_item::StackCommandsExt;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::Damage;
use mcrs_minecraft_item_stack::ItemStack;

use crate::fixture::LORED;
use crate::fixture::PLAIN;
use crate::fixture::TABLE;
use crate::fixture::app;
use crate::fixture::count;
use crate::fixture::spawn;
use crate::fixture::value;

#[derive(Component)]
struct Held;

fn sign(mut commands: Commands, stacks: Stacks, held: Query<Entity, With<Held>>) {
    for stack in &held {
        let signs = stacks
            .view(stack)
            .and_then(|view| mcrs_minecraft_item_shape::Holds::<Damage>::get(&view))
            .map_or(0, |damage| damage.0);
        commands.entity(stack).set(Damage(signs + 1));
    }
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
