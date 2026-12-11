use std::collections::BTreeSet;

use mcrs_minecraft_datapack::ReadError;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_registries::{
    Declaration, Diagnostic, Diagnostics, Registries, RegistriesBuilder, Stage,
};
use mcrs_minecraft_registry_receive::{Received, receive};

use crate::support::{Damage, damage, names, report_errors, rl, synced_damage, tag, value};

fn compound(message_id: &str) -> NbtTag {
    mcrs_minecraft_nbt_serde::to_nbt_tag(&Damage {
        message_id: message_id.to_owned(),
        exhaustion: 0.5,
    })
    .unwrap()
}

type Known = fn(&str) -> Result<Vec<u8>, ReadError>;

fn received_from(
    declarations: Vec<Declaration>,
    received: &Received,
    known: Option<impl Fn(&str) -> Result<Vec<u8>, ReadError>>,
) -> Result<(Registries, Diagnostics), Diagnostics> {
    receive(RegistriesBuilder::new(declarations)?, received, known)
}

fn received_registries(received: &Received) -> Result<Registries, Vec<String>> {
    received_from(synced_damage(), received, None::<Known>)
        .map(|(registries, _)| registries)
        .map_err(|report| report.iter().map(ToString::to_string).collect())
}

#[test]
fn a_client_numbers_received_entries_in_the_order_sent() {
    let received = Received {
        registries: vec![(
            rl("damage_type"),
            vec![
                (rl("t:z"), Some(compound("t:z"))),
                (rl("t:a"), Some(compound("t:a"))),
            ],
        )],
        tags: vec![(rl("damage_type"), vec![(rl("t:hot"), vec![1, 0, 9])])],
    };
    let registries = received_registries(&received).unwrap();
    assert_eq!(names(&registries), ["t:z", "t:a"]);
    assert_eq!(value(&registries, "t:a").message_id, "t:a");
    assert_eq!(
        tag(&registries, "t:hot"),
        Some(vec!["t:a".into(), "t:z".into()])
    );
}

#[test]
fn an_entry_sent_twice_fails_the_load() {
    let received = Received {
        registries: vec![(
            rl("damage_type"),
            vec![
                (rl("t:a"), Some(compound("t:a"))),
                (rl("t:a"), Some(compound("t:a"))),
            ],
        )],
        tags: Vec::new(),
    };
    let errors = received_registries(&received).unwrap_err();
    assert!(
        errors.iter().any(|error| error.contains("sent twice")),
        "{errors:?}"
    );
}

#[test]
fn an_entry_sent_without_data_takes_the_data_of_the_known_entry() {
    let declarations = || synced_damage();
    let known_b = damage("t:known_b");
    let known = |path: &str| match path {
        "data/t/damage_type/b.json" => Ok(known_b.clone().into_bytes()),
        _ => Err(ReadError::new(path, "absent")),
    };
    let received = Received {
        registries: vec![(
            rl("damage_type"),
            vec![(rl("t:b"), None), (rl("t:a"), Some(compound("t:sent_a")))],
        )],
        tags: Vec::new(),
    };

    let (client, _) = received_from(declarations(), &received, Some(&known)).unwrap();
    assert_eq!(names(&client), ["t:b", "t:a"]);
    assert_eq!(value(&client, "t:b").message_id, "t:known_b");
    assert_eq!(value(&client, "t:a").message_id, "t:sent_a");

    let errors = report_errors(&received_from(declarations(), &received, None::<Known>));
    assert!(
        matches!(&errors[..], [Diagnostic::Entry { entry, .. }] if *entry == rl("t:b")),
        "{errors:?}"
    );
}

#[test]
fn a_registry_read_by_its_names_holds_the_names_and_tags_sent() {
    let mut declarations = synced_damage();
    declarations.push(Declaration::names_only(rl("t:names"), Stage::World));
    let received = Received {
        registries: vec![(rl("t:names"), vec![(rl("t:x"), None), (rl("t:y"), None)])],
        tags: vec![(rl("t:names"), vec![(rl("t:all"), vec![1, 0])])],
    };

    let (registries, _) = received_from(declarations, &received, None::<Known>).unwrap();
    let names: Vec<_> = registries
        .names_of(&rl("t:names"))
        .unwrap()
        .iter()
        .collect();
    assert_eq!(names, [&rl("t:x"), &rl("t:y")]);
    let tags: Vec<_> = registries
        .tags_of(rl("t:names").as_location())
        .unwrap()
        .map(|(name, members)| (name.clone(), members.iter().copied().collect()))
        .collect();
    assert_eq!(tags, [(rl("t:all"), BTreeSet::from([0, 1]))]);
}
