use bevy_app::FixedUpdate;
use mcrs_minecraft_engine_item::ItemCommandsExt;
use mcrs_minecraft_engine_slot_gate::GateQuery;
use mcrs_minecraft_engine_slot_gate::SlotPolicy;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_inventory_transaction::Filter;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_snbt::parse_compound;

use crate::server::click::joined;
use crate::server::fixture::STONE;
use crate::server::fixture::app;
use crate::server::fixture::wearing;

const HEAD: u16 = 39;

fn location(text: &str) -> ResourceLocation<'_> {
    ResourceLocation::read(text).expect("a valid identifier")
}

struct EntityTypeTags {
    with_player: String,
    without_player: String,
}

fn entity_type_tags(registries: &CurrentRegistries) -> EntityTypeTags {
    let player = registries
        .id_of(
            location("minecraft:entity_type"),
            location("minecraft:player"),
        )
        .expect("the player has an entity type id");
    let tags: Vec<_> = registries
        .tags_of(location("minecraft:entity_type"))
        .expect("the entity type registry has tags")
        .collect();
    let tag_name = |contains: bool| {
        let (name, _) = tags
            .iter()
            .find(|(_, members)| members.contains(&player) == contains)
            .expect("the data pack has such a tag");
        format!("\"#{name}\"")
    };
    EntityTypeTags {
        with_player: tag_name(true),
        without_player: tag_name(false),
    }
}

#[test]
fn inv_slt_003_the_head_slot_takes_a_stack_whose_equippable_admits_the_player() {
    let mut app = app();
    let world = app.world_mut();
    let player = joined(world);
    let late = world
        .remove_resource::<CurrentRegistries>()
        .expect("the fixture has registries");
    world.insert_resource(late);
    world.run_schedule(FixedUpdate);
    let registries = world.resource::<CurrentRegistries>();
    let names = RegistryNames::new(registries, world.resource::<ItemTable>());
    let tags = entity_type_tags(registries);
    let cases = [
        ("no allowed entities", Some("head"), None, Filter::Permits),
        (
            "a list with the player",
            Some("head"),
            Some(r#"["minecraft:zombie","minecraft:player"]"#.to_owned()),
            Filter::Permits,
        ),
        (
            "a list without the player",
            Some("head"),
            Some(r#"["minecraft:zombie"]"#.to_owned()),
            Filter::Refuses,
        ),
        (
            "an empty list",
            Some("head"),
            Some("[]".to_owned()),
            Filter::Refuses,
        ),
        (
            "a tag with the player",
            Some("head"),
            Some(tags.with_player),
            Filter::Permits,
        ),
        (
            "a tag without the player",
            Some("head"),
            Some(tags.without_player),
            Filter::Refuses,
        ),
        ("the chest slot", Some("chest"), None, Filter::Refuses),
        ("no equippable", None, None, Filter::Refuses),
    ];
    let cases: Vec<_> = cases
        .into_iter()
        .map(|(name, slot, allowed_entities, expected)| {
            let mut stack = ItemStack::new(STONE, Count::new(1).expect("a count above 0"));
            if let Some(slot) = slot {
                let allowed = allowed_entities
                    .map(|allowed| format!(",allowed_entities:{allowed}"))
                    .unwrap_or_default();
                let saved = parse_compound(&format!(r#"{{slot:"{slot}"{allowed}}}"#))
                    .expect("the saved form parses");
                stack = wearing(stack, &saved, &names);
            }
            (name, stack, expected)
        })
        .collect();
    let place = world
        .get::<SlotPolicy>(player)
        .expect("a player has a slot policy")
        .access(HEAD)
        .place;
    for (name, stack, expected) in cases {
        let stack = world.commands().spawn_stack(stack).id();
        world.flush();
        let query = GateQuery {
            slot: SlotRef {
                holder: player,
                index: HEAD,
            },
            actor: player,
            stack,
        };
        assert_eq!(place.answer(world, &query), expected, "{name}");
        world.commands().entity(stack).despawn();
        world.flush();
    }
}
