use glam::DVec3;
use mcrs_minecraft_core::Look;
use mcrs_minecraft_move_report::{Move, Serverbound};
use mcrs_minecraft_move_validate::{Action, MoveGuard};

fn position_move() -> Serverbound {
    Serverbound::Move(Move {
        position: Some(DVec3::ZERO),
        look: Some(Look::default()),
        ..Move::default()
    })
}

#[test]
fn a_second_move_in_one_client_tick_is_dropped_and_a_second_position_disconnects() {
    let mut guard = MoveGuard::default();
    let rotation = Serverbound::Move(Move {
        look: Some(Look::default()),
        ..Move::default()
    });
    assert_eq!(guard.serverbound(&rotation), Action::Forward);
    assert_eq!(guard.serverbound(&Serverbound::Other), Action::Forward);
    assert_eq!(guard.serverbound(&rotation), Action::Drop);
    assert_eq!(guard.serverbound(&position_move()), Action::Drop);
    assert_eq!(
        guard.serverbound(&Serverbound::ClientTickEnd),
        Action::Forward
    );
    assert_eq!(guard.serverbound(&position_move()), Action::Forward);
    assert!(matches!(
        guard.serverbound(&position_move()),
        Action::Disconnect(_)
    ));
}
