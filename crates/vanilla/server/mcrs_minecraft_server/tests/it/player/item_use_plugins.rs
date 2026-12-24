use bevy_app::App;
use bevy_ecs::prelude::*;
use mcrs_minecraft_engine_item_use::{
    ItemUseCommandsExt, ItemUseReleased, UseItemCheck, UseItemClaim, UseItemRefusal,
    UseItemRequest, UseItemState, UseStep,
};
use mcrs_minecraft_protocol_field::player::PlayerAction;

use super::item_use::Sent::{Action, TickEnd, UseItem, UseItemOn};
use super::item_use::{MAIN, STICK, Scene, Seen, Sent};

const CLICK_ON_A_BLOCK: [Sent; 3] = [UseItemOn(MAIN), UseItem(MAIN), TickEnd];
const DENIED: UseItemState = UseItemState::Refused(UseItemRefusal::Denied);

#[derive(Resource, Debug, Default, PartialEq, Eq)]
struct Effects {
    casts: usize,
    shots: Vec<u64>,
}

fn region(app: &mut App) {
    app.add_observer(|mut check: On<UseItemCheck>| {
        if matches!(check.request().step, UseStep::Block(_)) {
            check.event_mut().deny();
        }
    });
}

fn wand(app: &mut App) {
    app.init_resource::<Effects>().add_observer(
        |mut claim: On<UseItemClaim>, mut effects: ResMut<Effects>| {
            if claim.event_mut().claim() {
                effects.casts += 1;
            }
        },
    );
}

fn bow(app: &mut App) {
    app.init_resource::<Effects>()
        .add_observer(|mut claim: On<UseItemClaim>, mut commands: Commands| {
            let click = *claim.request();
            if click.step == UseStep::Item && claim.event_mut().claim() {
                commands.entity(click.entity).start_item_use(click.hand);
            }
        })
        .add_observer(shoot);
}

fn vanilla_bow(app: &mut App) {
    app.init_resource::<Effects>()
        .add_observer(|request: On<UseItemRequest>, mut commands: Commands| {
            if request.state() == UseItemState::Open {
                commands.entity(request.entity).start_item_use(request.hand);
            }
        })
        .add_observer(shoot);
}

fn shoot(release: On<ItemUseReleased>, mut effects: ResMut<Effects>) {
    effects.shots.push(release.ticks);
}

fn click(plugins: fn(&mut App), packets: &[Sent]) -> (Vec<UseItemState>, Effects) {
    let mut scene = Scene::start_with(plugins);
    scene.hold(Some(STICK), None);
    scene.send(packets);
    let _ = scene.server.ticks_all(4);
    scene.send(&[Action(PlayerAction::ReleaseUseItem)]);
    let _ = scene.server.ticks_all(1);
    let states = scene.take_seen().into_iter().filter_map(|seen| match seen {
        Seen::Block(_, state) | Seen::Item(_, state) => Some(state),
        _ => None,
    });
    let states = states.collect();
    let effects = std::mem::take(&mut *scene.server.world().resource_mut::<Effects>());
    (states, effects)
}

#[test]
fn itu_evt_002_a_denial_wins_over_a_claim_in_each_order_of_the_plugins() {
    let orders: [fn(&mut App); 2] = [
        |app| {
            region(app);
            wand(app);
        },
        |app| {
            wand(app);
            region(app);
        },
    ];
    for plugins in orders {
        let (states, effects) = click(plugins, &CLICK_ON_A_BLOCK);
        assert_eq!(states, [DENIED, UseItemState::Claimed]);
        assert_eq!(effects.casts, 1, "the wand casts at the step of the item");
    }
}

#[test]
fn itu_evt_002_two_plugins_that_claim_one_click_give_one_effect() {
    let plugins = |app: &mut App| {
        wand(app);
        bow(app);
    };
    let (states, effects) = click(plugins, &[UseItem(MAIN), TickEnd]);
    assert_eq!(states, [UseItemState::Claimed]);
    assert_eq!(effects.casts + effects.shots.len(), 1, "{effects:?}");
}

#[test]
fn itu_lst_001_a_bow_draws_with_a_block_under_the_crosshair() {
    let bows: [(fn(&mut App), [UseItemState; 2]); 3] = [
        (bow, [UseItemState::Open, UseItemState::Claimed]),
        (
            |app| {
                bow(app);
                region(app);
            },
            [DENIED, UseItemState::Claimed],
        ),
        (vanilla_bow, [UseItemState::Open, UseItemState::Open]),
    ];
    for (plugins, expected) in bows {
        let (states, effects) = click(plugins, &CLICK_ON_A_BLOCK);
        assert_eq!(states, expected);
        assert_eq!(effects.shots, [4]);
    }
}

#[test]
fn itu_evt_003_a_claim_keeps_the_vanilla_behaviour_from_the_use() {
    let plugins = |app: &mut App| {
        vanilla_bow(app);
        wand(app);
    };
    let (states, effects) = click(plugins, &CLICK_ON_A_BLOCK);
    assert_eq!(states, [UseItemState::Claimed; 2]);
    assert_eq!((effects.casts, effects.shots), (1, vec![]));
}
