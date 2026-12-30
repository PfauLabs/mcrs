use mcrs_minecraft_tab_list::{
    Audience, DuplicatePlace, EntryName, PlaceId, PlayersError, TabContent, TabScratch,
};

use crate::session::Session;
use crate::spec::{Spec, Spot, SpotRows, Watcher, look, player, row, rows};

#[test]
fn the_next_place_of_a_player_becomes_the_real_one() {
    let mut spots = vec![rows([1, 2]).at(1), Spot::text(50), rows([1, 2, 3]).at(2)];
    let mut session = Session::new(&Spec::Run(spots.clone()), vec![Watcher::new(1)]);
    let real = |session: &Session| {
        let entries = session.table.held().entries().iter();
        let real = entries.filter(|entry| entry.profile_name == EntryName::Player);
        real.map(|entry| entry.uuid).collect::<Vec<_>>()
    };
    let players = [1, 2, 3].map(player);
    assert_eq!(session.table.held().entries().len(), 6);
    assert_eq!(real(&session), players);
    spots.drain(..1);
    let changes = session.step(&Spec::Run(spots));
    assert_eq!((changes.removed.len(), changes.changed.len()), (2, 2));
    assert_eq!(session.table.held().entries().len(), 4);
    assert_eq!(real(&session), players);
}

#[test]
fn a_player_has_one_row_in_one_place() {
    let mut session = Session::default();
    session.compute(&Spec::Run(vec![rows([1, 2, 1])]));
    assert_eq!(session.table.wanted().entries().len(), 2);
}

#[test]
fn a_new_skin_adds_the_entry_again() {
    let mut rows = vec![row(1, 0), row(2, 0)];
    let spec = |rows| Spec::Run(vec![Spot::new(1, SpotRows::Players(rows))]);
    let mut session = Session::new(&spec(rows.clone()), vec![Watcher::new(1)]);
    rows[0].look.skin = Some(mcrs_minecraft_tab_list::SkinId(8));
    let changes = session.step(&spec(rows));
    assert_eq!(changes.removed, [player(1)]);
    assert_eq!(changes.added.len(), 1);
}

#[test]
fn a_wrong_place_is_refused_and_adds_nothing() {
    let mut content = TabContent::default();
    let mut writer = content.run();
    let everyone = Audience::Everyone;
    let duplicate = DuplicatePlace(PlaceId(1));
    writer.text(PlaceId(1), everyone, look(1)).unwrap();
    assert_eq!(writer.text(PlaceId(1), everyone, look(2)), Err(duplicate));
    assert_eq!(
        writer.players(PlaceId(1), everyone, [row(3, 0)]),
        Err(PlayersError::DuplicatePlace(duplicate))
    );
    assert_eq!(
        writer.players(PlaceId(2), everyone, [row(3, 0), row(4, 1)]),
        Err(PlayersError::Unsorted(PlaceId(2)))
    );
    let mut session = Session::default();
    session.table.compute(&content, &mut TabScratch::default());
    assert_eq!(session.table.wanted().entries().len(), 1);
}
