use std::collections::BTreeSet;

use mcrs_minecraft_tab_list::{PlayerRow, TextId};

use crate::session::Session;
use crate::spec::{Spec, Spot, SpotRows, Watcher, look, player, row};

fn crowd() -> Vec<Spot> {
    let rows = (0..1000).map(|id| row(id, 9 - id as i32 / 100)).collect();
    vec![
        Spot::text(5000),
        Spot::new(1, SpotRows::Players(rows)),
        Spot::text(5001),
        Spot::text(5002),
    ]
}

fn edit(spots: &mut [Spot], edit: impl FnOnce(&mut Vec<PlayerRow>)) {
    let SpotRows::Players(rows) = &mut spots[1].rows else {
        panic!("the second place holds the players");
    };
    edit(rows);
    rows.sort_by_key(|row| -row.order);
}

#[test]
fn one_event_changes_only_its_own_entries() {
    let cases: &[(&str, fn(&mut Vec<Spot>), &[u64])] = &[
        ("nothing", |_| {}, &[]),
        ("join", |s| edit(s, |r| r.push(row(2000, 4))), &[2000]),
        (
            "join with a new order",
            |s| edit(s, |r| r.push(row(2000, 77))),
            &[2000],
        ),
        (
            "leave",
            |s| edit(s, |r| r.retain(|r| r.player != player(512))),
            &[512],
        ),
        ("rename", |s| edit(s, |r| r[7].look = look(3000)), &[3000]),
        ("author order", |s| edit(s, |r| r[7].order = 2), &[7]),
        ("new author order", |s| edit(s, |r| r[7].order = -4), &[7]),
        (
            "new place",
            |s| drop(s.splice(3..3, [Spot::text(6000)])),
            &[6000],
        ),
        ("removed place", |s| drop(s.drain(2..3)), &[5001]),
        ("moved place", |s| s.swap(0, 1), &[5000]),
        ("moved to the end", |s| s.rotate_left(1), &[5000]),
    ];
    for (name, change, touched) in cases {
        let mut spots = crowd();
        let mut session = Session::new(&Spec::Run(spots.clone()), vec![Watcher::new(1)]);
        change(&mut spots);
        let touched: BTreeSet<_> = touched.iter().map(|name| Some(TextId(*name))).collect();
        assert_eq!(session.touched(&Spec::Run(spots)), touched, "{name}");
    }
}

#[test]
fn a_list_of_equal_players_has_the_vanilla_order() {
    let spec = Spec::Run(vec![crate::spec::rows(0..50)]);
    let session = Session::new(&spec, vec![Watcher::new(1)]);
    let mut entries = session.table.held().entries().iter();
    assert!(entries.all(|entry| entry.order == 0));
}

#[test]
fn repeated_inserts_in_one_gap_renumber_rarely() {
    for at in [0, 1, 25, 49, 50] {
        for step in [0, 1] {
            let mut spots: Vec<_> = (0..50).map(Spot::text).collect();
            let mut session = Session::new(&Spec::Run(spots.clone()), vec![Watcher::new(1)]);
            let mut renumbered = 0;
            for insert in 0..150 {
                let at = at + insert * step;
                spots.splice(at..at, [Spot::text(1000 + insert as u64)]);
                let changes = session.step(&Spec::Run(spots.clone()));
                assert_eq!(changes.added.len(), 1);
                renumbered += changes.changed.len();
            }
            assert!(renumbered <= 150, "{renumbered} at {at} by {step}");
        }
    }
}
