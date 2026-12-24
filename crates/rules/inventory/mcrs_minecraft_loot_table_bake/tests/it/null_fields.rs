use std::fmt::Debug;

use mcrs_minecraft_datapack::read_json;
use mcrs_minecraft_loot_condition_bake::ConditionFile;
use mcrs_minecraft_loot_table_bake::{LootTableFile, ModifierFile};
use mcrs_minecraft_predicate::{DamageSourcePredicate, EntityPredicate};
use mcrs_minecraft_registries::Named;
use serde::de::DeserializeOwned;

fn loads<T: DeserializeOwned + Debug>(with_null: &str, absent: &str) {
    let read = |json: &str| format!("{:?}", read_json::<T>(json.as_bytes()).expect(json));
    assert_eq!(read(with_null), read(absent), "{with_null}");
}

fn faults<T: DeserializeOwned + Debug>(json: &str) {
    let read = read_json::<T>(json.as_bytes());
    assert!(read.is_err(), "{json}: {read:?}");
}

#[test]
fn the_examples_of_reg_fld_011_load_as_the_table_says() {
    type Damage = DamageSourcePredicate<Named>;
    loads::<Damage>(r#"{"is_direct":null}"#, "{}");
    loads::<Damage>(r#"{"direct_entity":null}"#, "{}");
    loads::<Damage>(r#"{"tags":null}"#, "{}");
    loads::<ConditionFile>(
        r#"{"type":"damage_source_properties","predicate":{"tags":null}}"#,
        r#"{"type":"damage_source_properties","predicate":{}}"#,
    );

    loads::<LootTableFile>(r#"{"pools":null}"#, "{}");
    loads::<LootTableFile>(r#"{"random_sequence":null}"#, "{}");
    for field in ["weight", "quality"] {
        loads::<LootTableFile>(
            &format!(
                r#"{{"pools":[{{"rolls":1,"entries":[{{"type":"item","name":"stick","{field}":null}}]}}]}}"#
            ),
            r#"{"pools":[{"rolls":1,"entries":[{"type":"item","name":"stick"}]}]}"#,
        );
    }

    loads::<LootTableFile>(
        r#"{"pools":[{"rolls":1,"entries":[{"type":"loot_table","value":{"pools":null}}]}]}"#,
        r#"{"pools":[{"rolls":1,"entries":[{"type":"loot_table","value":{}}]}]}"#,
    );
    loads::<ModifierFile>(
        r#"{"type":"set_fireworks","explosions":{"values":[],"mode":"insert","offset":null}}"#,
        r#"{"type":"set_fireworks","explosions":{"values":[],"mode":"insert"}}"#,
    );

    loads::<ModifierFile>(
        r#"{"type":"set_count","count":1,"add":null}"#,
        r#"{"type":"set_count","count":1}"#,
    );
    faults::<ModifierFile>(r#"{"type":"set_count","count":null}"#);

    loads::<ConditionFile>(
        r#"{"type":"location_check","offsetX":null}"#,
        r#"{"type":"location_check"}"#,
    );
    faults::<ConditionFile>(r#"{"type":"random_chance","chance":null}"#);
    for unknown in ["null", "[null]"] {
        loads::<ConditionFile>(
            &format!(r#"{{"type":"random_chance","chance":0.5,"zzz":{unknown}}}"#),
            r#"{"type":"random_chance","chance":0.5}"#,
        );
    }

    type Entity = EntityPredicate<Named>;
    loads::<Entity>(r#"{"distance":{"x":null}}"#, r#"{"distance":{}}"#);
    loads::<Entity>(r#"{"flags":{"is_baby":null}}"#, r#"{"flags":{}}"#);
    loads::<ConditionFile>(
        r#"{"type":"entity_properties","entity":"this","predicate":{"distance":{"x":null}}}"#,
        r#"{"type":"entity_properties","entity":"this","predicate":{"distance":{}}}"#,
    );
    for field in ["flags", "location", "team", "nbt", "type"] {
        faults::<Entity>(&format!(r#"{{"{field}":null}}"#));
    }

    for components in [r#"{"damage":null}"#, r#"{"custom_data":{"a":null}}"#] {
        faults::<ModifierFile>(&format!(
            r#"{{"type":"set_components","components":{components}}}"#
        ));
    }

    faults::<Damage>(r#"{"is_direct":true,"is_direct":false}"#);
    faults::<Entity>(r#"{"distance":{"x":{},"x":{}}}"#);
    faults::<LootTableFile>(
        r#"{"pools":[{"rolls":1,"entries":[{"type":"item","name":"stick","weight":1,"weight":2}]}]}"#,
    );
    faults::<ModifierFile>(r#"{"type":"set_count","count":1,"count":2}"#);
}
