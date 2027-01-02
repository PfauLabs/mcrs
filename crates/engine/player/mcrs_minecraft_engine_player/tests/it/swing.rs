use bevy_app::App;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use glam::DVec3;
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_engine_dimension::DimensionPlugins;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_player::{
    PlayerSwingBroadcastPlugin, PlayerTrackerPlugin, Replicated, Visibility,
};
use mcrs_minecraft_engine_player_flow::{OrderedPlayer, PlayerFlowPlugin, PlayerOrder, SwingOrder};
use mcrs_minecraft_engine_player_state::PlayerFileState;
use mcrs_minecraft_engine_player_swing::{SwingPlayer, SwingSource};
use mcrs_minecraft_engine_session::{DimPlayerIndex, PlayerSession};
use mcrs_minecraft_engine_shared::{
    InboundPlayerDespawn, InboundPlayerSpawn, RowSight, TileEvents,
};
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_key::{EntityId, TileKey};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_field::SwingAnimationKind;
use mcrs_minecraft_replication::{PlayerData, Recipients, ReplicationData};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct EmittedSwing {
    hand: Hand,
    animation: SwingAnimationKind,
    duration: i32,
    recipients: Recipients,
}

fn test_app() -> (App, Entity) {
    let mut app = App::new();
    app.add_plugins((TimePlugin, PlayerSwingBroadcastPlugin, PlayerTrackerPlugin))
        .add_message::<InboundPlayerDespawn>()
        .insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
    app.world_mut()
        .remove_resource::<DimensionPlugins>()
        .unwrap()
        .build(&"minecraft:overworld".parse().unwrap(), app.main_mut());
    app.update();
    let world = app.world_mut();
    world.insert_resource(BirthClock(10));
    let player = world
        .spawn((
            Player,
            PlayerGameMode(GameMode::Survival),
            PlayerFileState::default(),
            Replicated {
                id: EntityId(99),
                tile: TileKey::new(0, 0, 0),
                visibility: Visibility::Shown,
                sight: RowSight::default(),
                position: DVec3::ZERO,
            },
        ))
        .id();
    (app, player)
}

fn run_and_take_swings(app: &mut App) -> Vec<EmittedSwing> {
    app.update();
    let deltas = app.world_mut().resource_mut::<TileEvents>().take();
    deltas
        .tiles
        .iter()
        .flat_map(|delta| delta.events.iter())
        .filter_map(|event| match &event.event {
            EntityEvent::Data(ReplicationData::Player(PlayerData::Swing {
                hand,
                animation,
                duration,
                recipients,
            })) => Some(EmittedSwing {
                hand: *hand,
                animation: *animation,
                duration: *duration,
                recipients: *recipients,
            }),
            _ => None,
        })
        .collect()
}

#[test]
fn player_order_swing_wires_into_player_swing_pipeline_and_shares_cooldown() {
    let (mut app, player) = test_app();
    app.add_plugins(PlayerFlowPlugin)
        .add_message::<InboundPlayerSpawn>();
    let player_session = PlayerSession(1);
    app.world_mut()
        .resource_mut::<DimPlayerIndex>()
        .0
        .insert(player_session, player);

    app.world_mut()
        .get_mut::<PlayerGameMode>(player)
        .expect("player mode")
        .set_if_neq(PlayerGameMode(GameMode::Spectator));
    app.world_mut().write_message(OrderedPlayer {
        session: player_session,
        order: PlayerOrder::Swing(SwingOrder::new(Hand::Off, SwingAnimationKind::Stab, 8)),
    });
    assert_eq!(
        run_and_take_swings(&mut app),
        vec![EmittedSwing {
            hand: Hand::Off,
            animation: SwingAnimationKind::Stab,
            duration: 8,
            recipients: Recipients::SelfAndObservers,
        }],
        "CMD-SWG-006: PlayerOrder::Swing publishes self-included swing for spectators"
    );

    app.world_mut().insert_resource(BirthClock(14));
    app.world_mut().trigger(SwingPlayer::new(
        player,
        SwingSource::Command,
        Hand::Main,
        SwingAnimationKind::Whack,
        6,
    ));
    assert!(
        run_and_take_swings(&mut app).is_empty(),
        "CMD-SWG-006: D=8 blocks T+4 across swing sources"
    );
}
