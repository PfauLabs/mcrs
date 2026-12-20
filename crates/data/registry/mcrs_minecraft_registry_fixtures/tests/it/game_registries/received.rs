use mcrs_minecraft_resource::ResourceLocationBuf;
use std::collections::BTreeMap;

use mcrs_minecraft_datapack::PackSource;
use mcrs_minecraft_game_registries::registries::Reports;
use mcrs_minecraft_registries::{NetworkSnapshot, Registries};
use mcrs_minecraft_registry_fixtures::{
    ClientPacks, load_received, sent_by, test_packs, test_registries,
};

const REPORTS: Reports<'static> = Reports {
    datapack: include_bytes!(concat!(
        env!("MCRS_WORKSPACE_ROOT"),
        "/assets/mcrs/reports/datapack.json"
    )),
    registries: include_bytes!(concat!(
        env!("MCRS_WORKSPACE_ROOT"),
        "/assets/mcrs/reports/registries.json"
    )),
};

type Contents = BTreeMap<String, (Vec<String>, Vec<(String, Vec<u16>)>)>;

fn contents(set: &Registries, registries: &[String]) -> Contents {
    registries
        .iter()
        .map(|registry| {
            let key = ResourceLocationBuf::read(registry).unwrap();
            let names = set
                .names_of(&key)
                .map(|names| names.iter().map(ToString::to_string).collect())
                .unwrap_or_default();
            let tags = set
                .tags_of(key.as_location())
                .map(|tags| {
                    tags.map(|(name, members)| (name.to_string(), members.to_vec()))
                        .collect()
                })
                .unwrap_or_default();
            (registry.clone(), (names, tags))
        })
        .collect()
}

#[test]
fn a_client_holds_the_synced_registries_and_tags_the_server_holds() {
    let packs = test_packs();
    for (known, local) in [
        (ClientPacks::Known, Some(&packs as &dyn PackSource)),
        (ClientPacks::Unknown, None),
    ] {
        let received = sent_by(test_registries(), known);
        let sent: Vec<String> = received
            .registries
            .iter()
            .map(|(key, _)| key.to_string())
            .chain(received.tags.iter().map(|(key, _)| key.to_string()))
            .collect();
        let (client, _) = load_received(REPORTS, &received, local)
            .unwrap_or_else(|error| panic!("{known:?}: {error}"));
        assert_eq!(
            contents(&client, &sent),
            contents(test_registries(), &sent),
            "known packs negotiated: {known:?}"
        );
    }
}

fn files_stand_for_the_data_sent(left_out: impl Fn(&ResourceLocationBuf) -> bool) {
    let with_data = sent_by(test_registries(), ClientPacks::Unknown);
    let mut without = sent_by(test_registries(), ClientPacks::Known);
    for ((registry, entries), (_, full)) in without.registries.iter_mut().zip(&with_data.registries)
    {
        if !left_out(registry) {
            entries.clone_from(full);
        }
    }
    let resent = |client: &Registries| -> Vec<Vec<u8>> {
        let snapshot = NetworkSnapshot::new(client).unwrap();
        snapshot.registry_data(false).map(<[u8]>::to_vec).collect()
    };
    let packs = test_packs();
    let (from_files, _) = load_received(REPORTS, &without, Some(&packs)).unwrap();
    let (from_data, _) = load_received(REPORTS, &with_data, None).unwrap();
    let pairs = resent(&from_files).into_iter().zip(resent(&from_data));
    for ((registry, _), (from_files, from_data)) in with_data.registries.iter().zip(pairs) {
        assert!(from_files == from_data, "{registry}");
    }
}

#[test]
fn vanilla_entries_of_a_reduced_network_form_read_from_files_equal_the_data_sent() {
    files_stand_for_the_data_sent(|registry| {
        let reduced = [
            "minecraft:worldgen/biome",
            "minecraft:dimension_type",
            "minecraft:timeline",
            "minecraft:wolf_variant",
        ];
        reduced.contains(&registry.as_str())
    });
}

mod exhaustive {
    #[test]
    fn every_vanilla_entry_read_from_files_equals_the_data_sent() {
        super::files_stand_for_the_data_sent(|_| true);
    }
}

#[test]
fn received_overworld_timelines_wrap_across_days() {
    use mcrs_minecraft_dimension_environment::environment::{
        DimensionAttributes, EnvironmentContext,
    };
    use mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD;
    use mcrs_minecraft_dimension_key::registry_keys::DimensionType;
    use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute as A;
    use mcrs_minecraft_registries::Resolver;
    use mcrs_minecraft_resource::ResourceKeyBuf;

    let packs = test_packs();
    for (known, local) in [
        (ClientPacks::Known, Some(&packs as &dyn PackSource)),
        (ClientPacks::Unknown, None),
    ] {
        let received = sent_by(test_registries(), known);
        let (client, _) = load_received(REPORTS, &received, local).unwrap();
        let dim_type_id = Resolver::id::<DimensionType>(
            &client,
            &ResourceKeyBuf::from_location(
                ResourceLocationBuf::read("minecraft:overworld").unwrap(),
            ),
        )
        .unwrap();
        let attrs =
            DimensionAttributes::of_dimension(&client, &OVERWORLD.to_buf(), dim_type_id).unwrap();
        assert_eq!(attrs.clocks().len(), 1);
        for attr in [
            A::VisualSkyColor,
            A::VisualSkyLightFactor,
            A::VisualSunAngle,
            A::VisualFogColor,
        ] {
            let v1 = attrs.value(attr, &EnvironmentContext { ticks: &[1000] });
            let v2 = attrs.value(attr, &EnvironmentContext { ticks: &[25000] });
            let v3 = attrs.value(attr, &EnvironmentContext { ticks: &[49000] });
            assert_eq!(v1, v2, "{known:?} {attr:?} 1000 vs 25000");
            assert_eq!(v1, v3, "{known:?} {attr:?} 1000 vs 49000");
            let n1 = attrs.value(attr, &EnvironmentContext { ticks: &[13000] });
            let n2 = attrs.value(attr, &EnvironmentContext { ticks: &[37000] });
            assert_eq!(n1, n2, "{known:?} {attr:?} 13000 vs 37000");
            assert_ne!(v1, n1, "{known:?} {attr:?} day vs night");
        }
    }
}
