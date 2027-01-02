use std::collections::{BTreeMap, BTreeSet};
use std::iter;

use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_protocol::bytes::{Bytes, BytesMut};
use mcrs_minecraft_protocol::configuration::{
    ClientboundRegistryData, ClientboundSelectKnownPacks, ClientboundUpdateTags, KnownPack,
    ServerboundSelectKnownPacks,
};
use mcrs_minecraft_protocol::frame::{
    FrameTransform, PacketFrame, PreparedPart, Subjects, TransformSelector, Translated,
};
use mcrs_minecraft_protocol::{
    CompressionThreshold, EncodedBody, EndpointProfile, Packet, PacketDecoder, write_record,
};
use mcrs_minecraft_protocol_translation::{
    HopStates, Installed, PreparedConfiguration, PreparedConfigurationBuilder, Selector, Transform,
    TranslationBuffers,
};
use mcrs_minecraft_protocol_translation_core::{ReaderFacts, SessionState, put_raw, put_record};
use mcrs_minecraft_registries::ClientPacks;
use mcrs_minecraft_registry_fixtures::test_network;
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_wire::{Decode, Encode};

use crate::capture::{CAPTURE, records_of, split};
use crate::copies::{CONFIGURATION, LOGIN};

const THRESHOLD: CompressionThreshold = CompressionThreshold(256);

#[derive(Debug, PartialEq)]
struct Configured {
    records: Vec<Vec<u8>>,
    facts: Vec<Bytes>,
    shared: SessionState,
    states: HopStates,
    inbound_fact: Option<ReaderFacts>,
}

#[derive(Default)]
pub(crate) struct Sent {
    pub(crate) records: BytesMut,
    facts: Vec<Bytes>,
}

fn configured(mut transform: Transform, Sent { records, facts }: Sent) -> Configured {
    let inbound_fact = transform.take_inbound_fact();
    let Transform::Translated(_, session, _) = &transform else {
        panic!("an older version is translated");
    };
    Configured {
        records: records_of(&records)
            .into_iter()
            .map(<[u8]>::to_vec)
            .collect(),
        facts,
        shared: session.shared.clone(),
        states: session.states.clone(),
        inbound_fact,
    }
}

fn send(transform: &mut Transform, packets: &[u8]) -> Sent {
    let mut buffers = TranslationBuffers::default();
    let mut sent = Sent::default();
    for packet in records_of(packets) {
        let written = transform.outbound(packet, Subjects::Any, &mut sent.records, &mut buffers);
        if written.unwrap() == Translated::Unchanged {
            put_raw(&mut sent.records, packet).unwrap();
        }
        sent.facts.extend(transform.take_outbound_fact());
    }
    sent
}

fn by_reference() -> PreparedConfiguration {
    let mut prepared = PreparedConfigurationBuilder::new(THRESHOLD);
    let full = test_network().registry_data(ClientPacks::Unknown);
    let sent = test_network().registry_data(ClientPacks::Known);
    for ((_, full), (_, sent)) in full.zip(sent) {
        let packet = EncodedBody::<ClientboundRegistryData>::new;
        prepared
            .push_by_reference(&packet(sent), &packet(full))
            .unwrap();
    }
    let tags = EncodedBody::<ClientboundUpdateTags>::new(test_network().tags());
    prepared.push(&tags).unwrap();
    prepared.build()
}

fn core_entries(protocol: i32) -> BTreeMap<String, BTreeSet<String>> {
    let path = std::path::Path::new("../../../..").join(format!(
        "assets/mcrs/protocol_translation/{protocol}/core_entries.json"
    ));
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn without_known_bodies(
    packet: &[u8],
    referenced: &BTreeSet<(String, String)>,
    core: &BTreeMap<String, BTreeSet<String>>,
) -> Vec<u8> {
    let (id, body) = split(packet);
    if id != ClientboundRegistryData::ID {
        return packet.to_vec();
    }
    let mut data = ClientboundRegistryData::decode(&mut &body[..]).unwrap();
    let registry = data.registry.to_string();
    let held = core.get(&registry);
    for entry in &mut data.entries {
        let name = entry.id.to_string();
        if held.is_some_and(|held| held.contains(&name))
            && referenced.contains(&(registry.clone(), name))
        {
            entry.data = None;
        }
    }
    let mut record = BytesMut::new();
    write_record(&mut record, &data).unwrap();
    records_of(&record)[0].to_vec()
}

fn native() -> (Bytes, PreparedConfiguration) {
    let mut records = BytesMut::new();
    let mut prepared = PreparedConfigurationBuilder::new(THRESHOLD);
    for (_, body) in test_network().registry_data(ClientPacks::Unknown) {
        let packet = EncodedBody::<ClientboundRegistryData>::new(body);
        write_record(&mut records, &packet).unwrap();
        prepared.push(&packet).unwrap();
    }
    let tags = EncodedBody::<ClientboundUpdateTags>::new(test_network().tags());
    write_record(&mut records, &tags).unwrap();
    prepared.push(&tags).unwrap();
    (records.freeze(), prepared.build())
}

pub(crate) fn install(
    prepared: &mut PreparedConfiguration,
    transform: &mut Transform,
    threshold: CompressionThreshold,
) -> Vec<PreparedPart> {
    loop {
        match prepared.install(transform, threshold).unwrap() {
            Installed::Parts(parts) => return parts,
            Installed::Start(job) => {
                assert!(matches!(
                    prepared.install(transform, threshold).unwrap(),
                    Installed::Running
                ));
                prepared.finish(job.run());
            }
            Installed::Running => panic!("a finished version still runs"),
        }
    }
}

pub(crate) fn sent_in(parts: &[PreparedPart]) -> Sent {
    let mut sent = Sent::default();
    for part in parts {
        match part {
            PreparedPart::Records(bytes) => sent.records.extend_from_slice(bytes),
            PreparedPart::Fact(fact) => sent.facts.push(fact.clone()),
            PreparedPart::Frame { frame, id } => {
                let mut decoder = PacketDecoder::new();
                decoder.queue_bytes(BytesMut::from(&frame[..]));
                let packet = decoder.try_next_packet(THRESHOLD).unwrap().unwrap();
                assert_eq!(packet.id, *id);
                put_record(&mut sent.records, packet.id, &packet.body).unwrap();
            }
        }
    }
    sent
}

fn custom_registry() -> BytesMut {
    let mut records = BytesMut::new();
    let packet = ClientboundRegistryData {
        registry: rl!("plugin:kit"),
        entries: Vec::new(),
    };
    write_record(&mut records, &packet).unwrap();
    records
}

pub(crate) fn older_profiles() -> impl Iterator<Item = &'static EndpointProfile> {
    EndpointProfile::rows()
        .iter()
        .filter(|profile| profile.protocol() != EndpointProfile::NATIVE.protocol())
}

pub(crate) fn joining(profile: &'static EndpointProfile) -> Transform {
    joining_with(&Selector::default(), profile)
}

fn joining_with(selector: &Selector, profile: &'static EndpointProfile) -> Transform {
    let mut joining = selector.select(profile).unwrap();
    let login = CAPTURE
        .iter()
        .find(|record| record.clientbound && record.state == LOGIN)
        .unwrap();
    let before_the_registries = CAPTURE
        .iter()
        .filter(|record| record.clientbound && record.state == CONFIGURATION)
        .take_while(|record| split(&record.packet).0 != ClientboundRegistryData::ID);
    for record in iter::once(login).chain(before_the_registries) {
        joining
            .outbound(
                &record.packet,
                Subjects::Any,
                &mut BytesMut::new(),
                &mut TranslationBuffers::default(),
            )
            .unwrap();
    }
    joining
}

#[test]
fn a_prepared_configuration_is_what_each_packet_translates_to() {
    let (native, mut prepared) = native();

    for profile in older_profiles() {
        let joining = joining(profile);
        let mut after_a_registry = joining.clone();
        send(&mut after_a_registry, &custom_registry());
        let mut configured_before = joining.clone();
        send(&mut configured_before, &native);
        let other = CompressionThreshold(-1);
        for (join, start, threshold) in [
            ("first", &joining, THRESHOLD),
            ("second", &joining, THRESHOLD),
            ("with another threshold", &joining, other),
            ("after a registry of a plugin", &after_a_registry, THRESHOLD),
            ("repeated", &configured_before, THRESHOLD),
        ] {
            let mut by_packet = start.clone();
            let sent = send(&mut by_packet, &native);
            let expected = configured(by_packet, sent);
            let mut installed = start.clone();
            let parts = install(&mut prepared, &mut installed, threshold);
            let framed = parts
                .iter()
                .any(|part| matches!(part, PreparedPart::Frame { .. }));
            assert_eq!(framed, matches!(join, "first" | "second"), "{join} join");
            let sent = sent_in(&parts);
            assert!(
                configured(installed, sent) == expected,
                "{} join of protocol {}",
                join,
                profile.protocol()
            );
        }
    }
}

#[test]
fn two_joins_of_one_version_share_the_prepared_records() {
    let (_, mut prepared) = native();
    for profile in older_profiles() {
        let joining = joining(profile);
        let [first, second] = [(); 2].map(|()| {
            install(&mut prepared, &mut joining.clone(), THRESHOLD)
                .iter()
                .map(|part| match part {
                    PreparedPart::Frame { frame: bytes, .. }
                    | PreparedPart::Records(bytes)
                    | PreparedPart::Fact(bytes) => bytes.as_ptr(),
                })
                .collect::<Vec<_>>()
        });
        assert_eq!(first, second, "protocol {}", profile.protocol());
    }
}

#[test]
fn a_client_with_its_core_pack_gets_a_body_only_for_an_entry_that_its_pack_lacks() {
    let (_, mut full) = native();
    let mut by_reference = by_reference();
    let referenced: BTreeSet<(String, String)> = test_network()
        .registry_data(ClientPacks::Known)
        .flat_map(|(registry, body)| {
            ClientboundRegistryData::decode(&mut &body[..])
                .unwrap()
                .entries
                .into_iter()
                .filter(|entry| entry.data.is_none())
                .map(|entry| (registry.to_string(), entry.id.to_string()))
        })
        .collect();

    for profile in older_profiles() {
        let core = core_entries(profile.protocol());
        for threshold in [THRESHOLD, CompressionThreshold(-1)] {
            let mut expected = joining(profile);
            let parts = install(&mut full, &mut expected, threshold);
            let mut expected = configured(expected, sent_in(&parts));
            for record in &mut expected.records {
                *record = without_known_bodies(record, &referenced, &core);
            }
            let mut installed = joining(profile);
            let parts = install(&mut by_reference, &mut installed, threshold);
            assert!(
                configured(installed, sent_in(&parts)) == expected,
                "protocol {}",
                profile.protocol()
            );
        }
    }
}

#[test]
fn each_release_of_a_client_answers_the_offer_of_the_server() {
    let packs = |known_packs| {
        let mut record = BytesMut::new();
        write_record(&mut record, &ClientboundSelectKnownPacks { known_packs }).unwrap();
        record
    };
    for profile in older_profiles() {
        let selector = Selector::default().with_client_core_pack();
        let mut transform = joining_with(&selector, profile);
        let sent = send(&mut transform, &packs(vec![KnownPack::core(VERSION.id)])).records;
        let packet = records_of(&sent)[0];
        let (_, body) = split(packet);
        let offered = ClientboundSelectKnownPacks::decode(&mut &body[..])
            .unwrap()
            .known_packs;
        assert!(!offered.is_empty(), "protocol {}", profile.protocol());
        for (named, answered) in offered
            .iter()
            .map(|pack| (pack.version, vec![KnownPack::core(VERSION.id)]))
            .chain([(VERSION.id, Vec::new())])
        {
            let mut answer = Vec::new();
            ServerboundSelectKnownPacks {
                known_packs: vec![KnownPack::core(named)],
            }
            .encode(&mut answer)
            .unwrap();
            let frame = PacketFrame {
                id: ServerboundSelectKnownPacks::ID,
                body: answer.into(),
            };
            let mut out = Vec::new();
            transform
                .inbound(&frame, &mut out, &mut TranslationBuffers::default())
                .unwrap();
            assert_eq!(
                ServerboundSelectKnownPacks::decode(&mut &out[0].body[..])
                    .unwrap()
                    .known_packs,
                answered,
                "{named} of protocol {}",
                profile.protocol()
            );
        }
    }
}
