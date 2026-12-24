use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol_clientbound::packet_ids::v778 as clientbound_v778;
use mcrs_minecraft_protocol_translation::Hop;
use mcrs_minecraft_protocol_translation_core::Settings;

use crate::pipeline::{Pipeline, packet, registry_id, spawn, var_int};

const MOB: i32 = 11;
const TYPE_OFFSET: usize = 17;
const BYTE: u8 = 0;
const VAR_INT: u8 = 1;
const STRING: u8 = 4;
const BOOLEAN: u8 = 8;

#[derive(Clone, Copy)]
struct Entry {
    index: u8,
    serializer: u8,
    value: &'static [u8],
}

const fn entry(index: u8, serializer: u8, value: &'static [u8]) -> Entry {
    Entry {
        index,
        serializer,
        value,
    }
}

struct Form {
    newest: i32,
    entries: &'static [Entry],
}

const fn up_to(newest: i32, entries: &'static [Entry]) -> Form {
    Form { newest, entries }
}

struct Row {
    kinds: &'static [EntityType],
    sent: &'static [Entry],
    older: &'static [Form],
}

const VILLAGER_DATA: &[u8] = &[2, 5, 3];

const ROWS: &[Row] = &[
    Row {
        kinds: &[EntityType::Zombie, EntityType::Husk, EntityType::Drowned],
        sent: &[
            entry(16, BOOLEAN, &[1]),
            entry(17, VAR_INT, &[3]),
            entry(18, BOOLEAN, &[1]),
            entry(19, BOOLEAN, &[1]),
        ],
        older: &[up_to(
            777,
            &[
                entry(16, BOOLEAN, &[1]),
                entry(17, VAR_INT, &[3]),
                entry(18, BOOLEAN, &[1]),
            ],
        )],
    },
    Row {
        kinds: &[EntityType::Skeleton],
        sent: &[entry(16, BOOLEAN, &[1])],
        older: &[up_to(777, &[entry(16, BOOLEAN, &[1])])],
    },
    Row {
        kinds: &[
            EntityType::Spider,
            EntityType::CaveSpider,
            EntityType::IronGolem,
        ],
        sent: &[entry(16, BYTE, &[1])],
        older: &[up_to(777, &[entry(16, BYTE, &[1])])],
    },
    Row {
        kinds: &[EntityType::Creeper],
        sent: &[
            entry(16, VAR_INT, &[1]),
            entry(17, BOOLEAN, &[1]),
            entry(18, BOOLEAN, &[1]),
        ],
        older: &[up_to(
            777,
            &[
                entry(16, VAR_INT, &[1]),
                entry(17, BOOLEAN, &[1]),
                entry(18, BOOLEAN, &[1]),
            ],
        )],
    },
    Row {
        kinds: &[EntityType::Mooshroom],
        sent: &[
            entry(16, BOOLEAN, &[1]),
            entry(17, BOOLEAN, &[1]),
            entry(18, VAR_INT, &[1]),
        ],
        older: &[
            up_to(
                777,
                &[
                    entry(16, BOOLEAN, &[1]),
                    entry(17, BOOLEAN, &[1]),
                    entry(18, VAR_INT, &[1]),
                ],
            ),
            up_to(774, &[entry(16, BOOLEAN, &[1]), entry(17, VAR_INT, &[1])]),
            up_to(
                769,
                &[entry(16, BOOLEAN, &[1]), entry(17, STRING, b"\x05brown")],
            ),
        ],
    },
    Row {
        kinds: &[EntityType::PolarBear],
        sent: &[
            entry(16, BOOLEAN, &[1]),
            entry(17, BOOLEAN, &[1]),
            entry(18, BOOLEAN, &[1]),
        ],
        older: &[
            up_to(
                777,
                &[
                    entry(16, BOOLEAN, &[1]),
                    entry(17, BOOLEAN, &[1]),
                    entry(18, BOOLEAN, &[1]),
                ],
            ),
            up_to(774, &[entry(16, BOOLEAN, &[1]), entry(17, BOOLEAN, &[1])]),
        ],
    },
    Row {
        kinds: &[EntityType::Villager],
        sent: &[
            entry(16, BOOLEAN, &[1]),
            entry(17, BOOLEAN, &[1]),
            entry(18, VAR_INT, &[40]),
            entry(19, 18, VILLAGER_DATA),
            entry(20, BOOLEAN, &[1]),
        ],
        older: &[
            up_to(
                777,
                &[
                    entry(16, BOOLEAN, &[1]),
                    entry(17, BOOLEAN, &[1]),
                    entry(18, VAR_INT, &[40]),
                    entry(19, 18, VILLAGER_DATA),
                    entry(20, BOOLEAN, &[1]),
                ],
            ),
            up_to(
                774,
                &[
                    entry(16, BOOLEAN, &[1]),
                    entry(17, VAR_INT, &[40]),
                    entry(18, 18, VILLAGER_DATA),
                ],
            ),
            up_to(
                772,
                &[
                    entry(16, BOOLEAN, &[1]),
                    entry(17, VAR_INT, &[40]),
                    entry(18, 19, VILLAGER_DATA),
                ],
            ),
        ],
    },
];

fn entity_data(entries: &[Entry]) -> Vec<u8> {
    let mut body = var_int(MOB);
    for entry in entries {
        body.extend([entry.index, entry.serializer]);
        body.extend(entry.value);
    }
    body.push(0xFF);
    body
}

#[test]
fn trk_data_008_the_type_entries_of_each_land_mob_take_the_form_of_each_older_protocol() {
    for hop in [
        Hop::V777,
        Hop::V776,
        Hop::V775,
        Hop::V774,
        Hop::V773,
        Hop::V772,
        Hop::V771,
        Hop::V770,
        Hop::V769,
    ] {
        let protocol = hop.profile().unwrap().protocol();
        let session = hop.session(Settings::default()).unwrap();
        for (row, &kind) in ROWS
            .iter()
            .flat_map(|row| row.kinds.iter().map(move |kind| (row, kind)))
        {
            let mut pipeline = Pipeline::play(hop.route(), session.clone());
            pipeline.pump(&packet(
                clientbound_v778::play_clientbound::ADD_ENTITY,
                &spawn(MOB, kind),
            ));
            let [(_, add)] = pipeline.sent().try_into().unwrap();
            let older = var_int(registry_id(
                protocol,
                "minecraft:entity_type",
                kind.as_static_str(),
            ));
            assert!(
                add[TYPE_OFFSET..].starts_with(&older),
                "{protocol} {kind:?}: {add:?}"
            );
            pipeline.pump(&packet(
                clientbound_v778::play_clientbound::SET_ENTITY_DATA,
                &entity_data(row.sent),
            ));
            let [(_, data)] = pipeline.sent().try_into().unwrap();
            let form = row.older.iter().rfind(|form| protocol <= form.newest);
            assert_eq!(
                data,
                entity_data(form.unwrap().entries),
                "{protocol} {kind:?}"
            );
        }
    }
}
