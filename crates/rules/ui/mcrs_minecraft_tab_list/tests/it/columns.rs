use mcrs_minecraft_tab_list::{Look, TabContent, TooManyColumns};

use crate::session::Session;
use crate::spec::{Spec, Spot, Watcher, rows};

#[test]
fn each_column_shows_as_the_author_wrote_it() {
    let lengths: &[&[u64]] = &[
        &[0],
        &[1],
        &[20],
        &[35],
        &[0, 0],
        &[0, 3],
        &[3, 0],
        &[11, 12],
        &[20, 1],
        &[1, 20],
        &[30, 5],
        &[1, 1, 1],
        &[0, 20, 0],
        &[15, 0, 40],
        &[20, 20, 1],
        &[0, 0, 0, 0],
        &[1, 0, 0, 17],
        &[5, 16, 2, 9],
        &[25, 20, 21, 60],
    ];
    for lengths in lengths {
        let columns = lengths.iter().zip(1..).map(|(length, column)| {
            let first = column * 1000;
            let Some(players) = length.checked_sub(1) else {
                return Vec::new();
            };
            let players = rows(first + 1..=first + players).at(column);
            vec![Spot::text(first), players]
        });
        let spec = Spec::Columns(columns.collect());
        let session = Session::new(&spec, vec![Watcher::new(1)]);
        assert!(session.table.held().entries().len() <= 80);
        assert_eq!(
            session.watchers[0].client.picture().len(),
            if lengths == &[0] { 0 } else { lengths.len() }
        );
    }
}

#[test]
fn a_fifth_column_is_refused() {
    let mut content = TabContent::default();
    let mut writer = content.columns();
    for _ in 0..4 {
        assert!(writer.column(Look::default()).is_ok());
    }
    assert_eq!(writer.column(Look::default()).err(), Some(TooManyColumns));
}
