use mcrs_minecraft_protocol_serverbound::packet_ids::v769::play_serverbound::{
    CONTAINER_CLICK, CONTAINER_CLOSE,
};
use mcrs_minecraft_protocol_translation_core::{Malformed, Phase, TranslateError};

use crate::run::{NEWER, OLDER, Run, encoded, item, stack, var};

fn click(slots: &[Vec<u8>], cursor: &[u8]) -> Vec<u8> {
    let mut body = [
        vec![2, 7, 0, 5, 1, 0],
        var(i32::try_from(slots.len()).unwrap()),
    ]
    .concat();
    for slot in slots {
        body.extend([0, 5]);
        body.extend(slot);
    }
    body.extend(cursor);
    body
}

fn claim(key: &str, count: i32) -> Vec<u8> {
    [vec![1], item(NEWER, key), var(count), vec![0, 0]].concat()
}

#[test]
fn a_click_claims_only_what_the_client_knows() {
    let empty = var(0);
    let plain = stack(OLDER, "stick", &vec![], &[]);
    let patched = stack(
        OLDER,
        "stick",
        &vec![("dyed_color", encoded((7i32, true)))],
        &[],
    );
    let removed = stack(OLDER, "stick", &vec![], &["lore"]);
    let mut run = Run::new();
    let mut check = |sent: Vec<u8>, expected: Vec<u8>, resynced: u64| {
        assert_eq!(run.send(true, CONTAINER_CLICK, &sent), expected);
        assert_eq!(run.session.counters.resynced, resynced);
    };
    check(
        click(&[plain.clone(), empty.clone()], &plain),
        click(&[claim("stick", 1), vec![0]], &claim("stick", 1)),
        0,
    );
    check(
        click(&[patched.clone(), removed], &empty),
        click(&[claim("stick", 0), claim("stick", 0)], &[0]),
        2,
    );
    check(click(&[], &patched), click(&[], &claim("stick", 0)), 3);
    check(
        click(std::slice::from_ref(&plain), &empty),
        click(&[claim("stick", 1)], &claim("stone", 0)),
        4,
    );
    check(click(&[], &plain), click(&[], &claim("stick", 0)), 5);

    assert_eq!(run.send(true, CONTAINER_CLOSE, &[2]), [2]);
    assert_eq!(
        run.send(true, CONTAINER_CLICK, &click(&[], &plain)),
        click(&[], &claim("stick", 1))
    );
    run.send(true, CONTAINER_CLICK, &click(&[], &patched));
    run.state.leave_game();
    assert_eq!(
        run.send(true, CONTAINER_CLICK, &click(&[], &empty)),
        click(&[], &[0])
    );
    assert_eq!(run.session.counters.resynced, 6);
}

#[test]
fn a_click_that_does_not_decode_is_malformed() {
    let whole = click(&[], &stack(OLDER, "stick", &vec![], &[]));
    let short = &whole[..whole.len() - 1];
    let long = [whole.as_slice(), &[0]].concat();
    for (body, malformed) in [(short, Malformed::Stack), (&long, Malformed::Body)] {
        assert_eq!(
            Run::new().translated(Phase::Game, true, CONTAINER_CLICK, body),
            Err(TranslateError::Malformed(malformed))
        );
    }
}
