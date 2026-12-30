use mcrs_minecraft_move_validate::{Disconnect, MoveGuard, Verdict};
use mcrs_minecraft_protocol::table::game_serverbound::NAMES;
use mcrs_minecraft_protocol::table::row_of;

#[test]
fn a_second_move_in_one_client_tick_is_dropped_and_a_second_position_disconnects() {
    let position = ("move_player_pos", 25);
    let rotation = ("move_player_rot", 9);
    let tick_end = ("client_tick_end", 0);
    let mut guard = MoveGuard::default();
    for (step, ((name, size), expected)) in [
        (rotation, Verdict::Forward),
        (("pong", 4), Verdict::Forward),
        (rotation, Verdict::Drop),
        (position, Verdict::Drop),
        (tick_end, Verdict::Forward),
        (position, Verdict::Forward),
        (
            position,
            Verdict::Disconnect(Disconnect::InvalidPlayerMovement),
        ),
        (tick_end, Verdict::Forward),
        (rotation, Verdict::Forward),
        (position, Verdict::Drop),
        (
            position,
            Verdict::Disconnect(Disconnect::InvalidPlayerMovement),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let id = row_of(NAMES, name).unwrap();
        assert_eq!(guard.check(id, &vec![0; size]), expected, "{step}: {name}");
    }
}
