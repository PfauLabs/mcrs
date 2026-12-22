use mcrs_minecraft_entity_kind::{EntitySize, FireImmune, TrackingRange, UpdateInterval, has_kind};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_fixtures::fixture;
use serde::Deserialize;

#[derive(Deserialize)]
struct Types {
    types: Vec<Type>,
}

#[derive(Deserialize)]
struct Type {
    id: String,
    width: f32,
    height: f32,
    eye_height: f32,
    update_interval: u32,
    tracking_range_chunks: u32,
    fire_immune: bool,
}

#[test]
fn each_kind_matches_the_type_artefact() {
    let text = fixture("entity_types").text();
    let artefact: Types = serde_json::from_str(&text).expect("the type artefact is JSON");
    for &kind in EntityType::ALL.iter().filter(|kind| has_kind(**kind)) {
        let id = kind.as_static_str();
        let Some(expected) = artefact.types.iter().find(|entry| entry.id == id) else {
            panic!("the type artefact has no {id}");
        };
        assert_eq!(
            UpdateInterval::of(kind),
            UpdateInterval::ticks(expected.update_interval),
            "{id} update interval"
        );
        assert_eq!(
            TrackingRange::of(kind),
            TrackingRange(expected.tracking_range_chunks),
            "{id} tracking range"
        );
        assert_eq!(
            FireImmune::of(kind),
            FireImmune(expected.fire_immune),
            "{id} fire immune"
        );
    }
}

#[test]
fn each_type_has_the_size_of_the_type_artefact() {
    let text = fixture("entity_types").text();
    let artefact: Types = serde_json::from_str(&text).expect("the type artefact is JSON");
    for kind in EntityType::ALL {
        let id = kind.as_static_str();
        let Some(expected) = artefact.types.iter().find(|entry| entry.id == id) else {
            panic!("the type artefact has no {id}");
        };
        assert_eq!(
            EntitySize::of(*kind),
            EntitySize::new(expected.width, expected.height, expected.eye_height),
            "{id}"
        );
    }
}
