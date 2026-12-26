use std::collections::{BTreeMap, BTreeSet};

use mcrs_minecraft_protocol::bytes::{Bytes, BytesMut};
use mcrs_minecraft_protocol::configuration::{
    ClientboundRegistryData, ClientboundUpdateTags, Entry, RegistryTags, TagGroup,
};
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::{Decode, EncodedBody, EndpointProfile};
use mcrs_minecraft_protocol_translation::{
    PreparedConfiguration, PreparedConfigurationBuilder, Transform, UpdateTags,
};
use mcrs_minecraft_registries::ClientPacks;
use mcrs_minecraft_registry_fixtures::test_network;
use mcrs_minecraft_resource::{ResourceLocationBuf, rl};

use crate::capture::{records_of, split};
use crate::prepared::{install, joining, older_profiles, sent_in};

const THRESHOLD: mcrs_minecraft_protocol::CompressionThreshold =
    mcrs_minecraft_protocol::CompressionThreshold(256);

type Names = BTreeMap<String, BTreeSet<String>>;

fn short(keep: &[&str]) -> UpdateTags {
    UpdateTags::Short {
        keep: keep
            .iter()
            .map(|id| ResourceLocationBuf::read(id).unwrap())
            .collect(),
    }
}

fn vanilla(update_tags: UpdateTags, packs: ClientPacks) -> PreparedConfiguration {
    let mut prepared = PreparedConfigurationBuilder::new(THRESHOLD).with_update_tags(update_tags);
    let full = test_network().registry_data(ClientPacks::Unknown);
    for ((_, full), (_, sent)) in full.zip(test_network().registry_data(packs)) {
        let packet = EncodedBody::<ClientboundRegistryData>::new;
        prepared
            .push_by_reference(&packet(sent), &packet(full))
            .unwrap();
    }
    prepared
        .push_update_tags(&EncodedBody::<ClientboundUpdateTags>::new(
            test_network().tags(),
        ))
        .unwrap();
    prepared.build()
}

fn profiles() -> impl Iterator<Item = &'static EndpointProfile> {
    older_profiles().chain([EndpointProfile::NATIVE])
}

fn tags_of(prepared: &mut PreparedConfiguration, profile: &'static EndpointProfile) -> Names {
    let mut transform = if profile.protocol() == EndpointProfile::NATIVE.protocol() {
        Transform::Native
    } else {
        joining(profile)
    };
    let parts = install(prepared, &mut transform, THRESHOLD);
    let records: BytesMut = sent_in(&parts).records;
    let last: Bytes = records.freeze();
    let packet = records_of(&last).pop().unwrap();
    let (_, body) = split(packet);
    ClientboundUpdateTags::decode(&mut &body[..])
        .unwrap()
        .registries
        .into_iter()
        .map(|registry| {
            let tags = registry.tags.iter().map(|tag| tag.name.to_string());
            (registry.registry.to_string(), tags.collect())
        })
        .collect()
}

fn vanilla_tags(mut names: Names) -> Names {
    for tags in names.values_mut() {
        tags.retain(|tag| tag.starts_with("minecraft:"));
    }
    names
}

fn each_tag(names: &Names) -> BTreeSet<(&String, &String)> {
    names
        .iter()
        .flat_map(|(registry, tags)| tags.iter().map(move |tag| (registry, tag)))
        .collect()
}

#[test]
fn the_short_packet_of_the_vanilla_pack_has_the_tags_of_the_fixture() {
    let fixture: BTreeMap<i32, Names> = serde_json::from_slice(
        &std::fs::read("../../../../docs/spec/fixtures/registry/short-update-tags.json").unwrap(),
    )
    .unwrap();
    let native = EndpointProfile::NATIVE.protocol();
    for packs in [ClientPacks::Known, ClientPacks::Unknown] {
        let mut shortened = vanilla(short(&[]), packs);
        let mut full = vanilla(UpdateTags::Full, packs);
        for profile in profiles() {
            let protocol = profile.protocol();
            let context = format!("protocol {protocol} with {packs:?} packs");
            let sent = tags_of(&mut shortened, profile);
            let whole = tags_of(&mut full, profile);
            match fixture.get(&protocol) {
                None => assert_eq!(sent, whole, "{context}"),
                Some(names) if protocol == native => {
                    assert_eq!(&vanilla_tags(sent), names, "{context}");
                }
                Some(names) => {
                    let sent = vanilla_tags(sent);
                    let (sent, whole) = (each_tag(&sent), each_tag(&whole));
                    let (listed, newest) = (each_tag(names), each_tag(&fixture[&native]));
                    let lost: Vec<_> = (&listed & &whole).difference(&sent).copied().collect();
                    let unknown: Vec<_> = (&sent - &listed).difference(&newest).copied().collect();
                    assert_eq!((lost, unknown), (Vec::new(), Vec::new()), "{context}");
                }
            }
        }
    }
}

#[test]
fn a_pack_and_the_user_keep_more_tags() {
    let tags = ClientboundUpdateTags {
        registries: vec![RegistryTags {
            registry: rl!("minecraft:item"),
            tags: [
                rl!("minecraft:by_entry"),
                rl!("minecraft:by_user"),
                rl!("minecraft:x"),
                rl!("t:x"),
            ]
            .map(|name| TagGroup {
                name,
                entries: Vec::new(),
            })
            .into(),
        }],
    };
    let enchantment = ClientboundRegistryData {
        registry: rl!("minecraft:enchantment"),
        entries: vec![Entry {
            id: rl!("t:pack"),
            data: Some(std::borrow::Cow::Owned(NbtTag::Compound(NbtCompound {
                child_tags: vec![(
                    "supported_items".to_owned(),
                    NbtTag::String("#minecraft:by_entry".to_owned()),
                )],
            }))),
        }],
    };
    let mut prepared = PreparedConfigurationBuilder::new(THRESHOLD)
        .with_update_tags(short(&["minecraft:by_user"]));
    prepared.push(&enchantment).unwrap();
    prepared.push_update_tags(&tags).unwrap();
    let mut prepared = prepared.build();
    let kept: BTreeSet<String> = ["minecraft:by_entry", "minecraft:by_user", "t:x"]
        .map(str::to_owned)
        .into();
    for profile in profiles().filter(|profile| profile.protocol() >= 775) {
        assert_eq!(
            tags_of(&mut prepared, profile),
            Names::from([("minecraft:item".to_owned(), kept.clone())]),
            "protocol {}",
            profile.protocol()
        );
    }
}
