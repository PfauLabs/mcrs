use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_item::{ItemCommandsExt, StackCommandsExt};
use mcrs_minecraft_engine_player_swing::PlayerSwingPlugin;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_slots::Selected;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack_saved::read_saved;
use mcrs_minecraft_player_holders::HandAction;
use mcrs_minecraft_registry_fixtures::test_registries;
use mcrs_minecraft_snbt::parse_compound;
use mcrs_minecraft_swing::SwingTracker;
use mcrs_minecraft_vanilla_inventory::PlayerInventoryCommandsExt;

use crate::fixture::TABLE;
use crate::fixture::{STONE, gameplay_app, put};

fn setup_player(app: &mut App, mode: GameMode) -> Entity {
    if !app.is_plugin_added::<TimePlugin>() {
        app.add_plugins(TimePlugin)
            .insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
        app.update();
    }
    if !app.is_plugin_added::<PlayerSwingPlugin>() {
        app.add_plugins(PlayerSwingPlugin);
    }
    let world = app.world_mut();
    world.insert_resource(BirthClock(10));
    let player = world
        .spawn((
            Player,
            Owner(PlayerSession(1)),
            PlayerGameMode(mode),
            SwingTracker::default(),
            Selected(0),
        ))
        .id();
    world.flush();
    player
}

#[test]
fn hand_drop_triggers_default_main_whack_6_cooldown_and_ignores_empty_and_spectator() {
    let mut app = gameplay_app();
    let player = setup_player(&mut app, GameMode::Survival);

    app.world_mut()
        .commands()
        .entity(player)
        .hand_action(HandAction::DropOne);
    app.update();
    assert_eq!(
        app.world().get::<SwingTracker>(player),
        Some(&SwingTracker::default()),
        "SWG-SRC-003: dropping with an empty hand must not start a swing"
    );

    app.world_mut().resource_mut::<BirthClock>().0 = 20;
    let saved = parse_compound(
        r#"{id:"minecraft:stone",count:3,components:{"minecraft:attack_animation":{type:"stab",duration:20},"minecraft:interact_animation":{type:"none",duration:20}}}"#,
    )
    .unwrap();
    let names = RegistryNames::new(test_registries(), &TABLE);
    let stack = ItemStack::normalize(read_saved(&saved, &names).unwrap(), &*TABLE);
    app.world_mut()
        .commands()
        .spawn_stack(stack)
        .put_at(player, 0);
    app.world_mut().flush();

    app.world_mut()
        .commands()
        .entity(player)
        .hand_action(HandAction::DropOne);
    app.update();

    let tracker = *app.world().get::<SwingTracker>(player).unwrap();
    assert!(
        !tracker.can_start(23),
        "SWG-CMP-002: drop swing (whack, duration 6) must block at T + 3"
    );
    assert!(
        tracker.can_start(24),
        "SWG-CMP-002: drop swing (whack, duration 6) must unlock at T + 4 even with duration-20 components"
    );

    app.world_mut().resource_mut::<BirthClock>().0 = 30;
    app.world_mut()
        .commands()
        .entity(player)
        .hand_action(HandAction::DropStack);
    app.update();

    let tracker = *app.world().get::<SwingTracker>(player).unwrap();
    assert!(
        !tracker.can_start(33),
        "SWG-SRC-003: DropStack (DropAllItems) starts default main whack-6 cooldown"
    );
    assert!(
        tracker.can_start(34),
        "SWG-SRC-003: DropStack whack-6 unlocks at T + 4"
    );

    let spectator = setup_player(&mut app, GameMode::Spectator);
    put(app.world_mut(), spectator, 0, STONE, 1);
    app.world_mut().resource_mut::<BirthClock>().0 = 40;
    app.world_mut()
        .commands()
        .entity(spectator)
        .hand_action(HandAction::DropOne);
    app.update();
    assert_eq!(
        app.world().get::<SwingTracker>(spectator),
        Some(&SwingTracker::default()),
        "SWG-SRC-003: spectator drop must not trigger a swing"
    );
}
