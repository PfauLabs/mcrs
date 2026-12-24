use mcrs_minecraft_tab_list::{KeptPlayer, TabEntry};

use crate::session::{Sent, Session, Watching};
use crate::spec::{Spec, Spot, SpotRows, Watcher, look, player, row, rows};

fn with_hidden(hidden: u64, players: std::ops::Range<u64>) -> Spot {
    let row = |id| {
        let mut row = row(id, 0);
        row.hidden = id == hidden;
        row
    };
    Spot::new(1, SpotRows::Players(players.map(row).collect()))
}

fn seeing(id: u64, sees: u64) -> Watcher {
    Watcher {
        sees: vec![player(sees)],
        ..Watcher::new(id)
    }
}

#[test]
fn an_exception_reaches_only_its_viewer() {
    let shapes: [fn(Vec<Spot>) -> Spec; 2] = [Spec::Run, |spots| {
        Spec::Columns(vec![spots, vec![Spot::text(70)], vec![rows(200..230)]])
    }];
    for shape in shapes {
        for players in [5, 19, 20, 21, 40] {
            let watchers = vec![Watcher::new(1), seeing(2, 3), Watcher::new(4)];
            let mut session = Session::new(&shape(vec![rows(0..players).at(1)]), watchers);
            let mut private = Spot::text(60).only(4);
            for hidden in [3, 3, 900] {
                let spots = vec![with_hidden(hidden, 0..players), private.clone()];
                session.step(&shape(spots));
                let [stranger, friend, _] = &session.watchers[..] else {
                    panic!("three viewers");
                };
                assert_eq!(stranger.patch.own().packets().count(), 0);
                let has =
                    |watching: &Watching| watching.client.entries.contains_key(&player(hidden));
                assert!(!has(stranger));
                assert_eq!(has(friend), hidden == 3);
                private.rows = SpotRows::Text(look(61));
            }
        }
    }
}

#[test]
fn a_kept_player_stays_without_a_row() {
    let kept = |id| KeptPlayer {
        player: player(id),
        look: look(id),
    };
    let watcher = Watcher {
        kept: vec![kept(1), kept(25), kept(77)],
        ..Watcher::new(9)
    };
    let mut session = Session::new(&Spec::Columns(vec![vec![rows(0..30)]]), vec![watcher]);
    let unlisted = |session: &Session| {
        let entries = session.watchers[0].client.entries.values();
        let unlisted = entries.filter(|entry: &&TabEntry| !entry.listed);
        let mut ids: Vec<_> = unlisted.map(|entry| entry.uuid.as_u128()).collect();
        ids.sort_unstable();
        ids
    };
    assert_eq!(unlisted(&session), [25, 77]);
    session.step(&Spec::Columns(vec![vec![rows(10..30)]]));
    assert_eq!(unlisted(&session), [1, 77]);
    assert_eq!(Sent::of(session.watchers[0].patch.own()).removed.len(), 9);
}

#[test]
fn a_viewer_moves_to_another_list() {
    let lobby = Spec::Run(vec![Spot::text(50), rows(0..100), Spot::text(51).only(1)]);
    let mut arena_rows = vec![Spot::text(60), rows(0..4), Spot::text(61).only(1)];
    let mut from = Session::new(&lobby, vec![Watcher::new(1)]);
    let mut to = Session::new(&Spec::Run(arena_rows.clone()), vec![Watcher::new(2)]);
    arena_rows.push(Spot::text(62));
    let arena = Spec::Run(arena_rows);
    to.compute(&arena);
    let mover = from.leave(&to.table);
    to.finish(&arena);
    to.watchers.extend(mover);
    to.step(&arena);
}
