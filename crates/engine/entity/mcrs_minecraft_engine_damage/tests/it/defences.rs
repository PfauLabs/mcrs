use bevy_app::App;
use bevy_ecs::entity::Entity;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_engine_mob_attributes::spawn_attributes;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_attribute::InstanceEdit;
use mcrs_minecraft_entity_data_key::damage_type_keys;
use mcrs_minecraft_entity_data_key::registry_keys::DAMAGE_TYPE;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_entity_key::WriterKey;
use mcrs_minecraft_entity_kind::FireImmune;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_effect::ActiveEffects;
use mcrs_minecraft_mob_effect::Effect;
use mcrs_minecraft_mob_effect::EffectDuration;
use mcrs_minecraft_mob_effect::EffectFlags;
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::test_registries;
use mcrs_minecraft_resource::ResourceKey;

use crate::scene;
use crate::scene::Executor;

struct Case {
    name: &'static str,
    entity_type: EntityType,
    armor: Option<f64>,
    fire_immune: Option<FireImmune>,
    effect: Option<MobEffect>,
    damage_type: ResourceKey<'static, DamageType>,
    health: f32,
}

const CASES: [Case; 12] = [
    Case {
        name: "a chicken is immune to a fall by the tag",
        entity_type: EntityType::Chicken,
        armor: None,
        fire_immune: None,
        effect: None,
        damage_type: damage_type_keys::FALL,
        health: 20.0,
    },
    Case {
        name: "a zombified piglin is immune to fire by its type",
        entity_type: EntityType::ZombifiedPiglin,
        armor: None,
        fire_immune: None,
        effect: None,
        damage_type: damage_type_keys::IN_FIRE,
        health: 20.0,
    },
    Case {
        name: "a pig takes the fall",
        entity_type: EntityType::Pig,
        armor: None,
        fire_immune: None,
        effect: None,
        damage_type: damage_type_keys::FALL,
        health: 10.0,
    },
    Case {
        name: "the armor of the attributes lowers the hit",
        entity_type: EntityType::Zombie,
        armor: Some(20.0),
        fire_immune: None,
        effect: None,
        damage_type: damage_type_keys::CACTUS,
        health: 16.0,
    },
    Case {
        name: "the armor of a player lowers the hit",
        entity_type: EntityType::Player,
        armor: Some(20.0),
        fire_immune: None,
        effect: None,
        damage_type: damage_type_keys::CACTUS,
        health: 16.0,
    },
    Case {
        name: "the value of the type keeps a zombified piglin safe",
        entity_type: EntityType::ZombifiedPiglin,
        armor: None,
        fire_immune: Some(FireImmune(true)),
        effect: None,
        damage_type: damage_type_keys::IN_FIRE,
        health: 20.0,
    },
    Case {
        name: "the own value of a cow makes it immune",
        entity_type: EntityType::Cow,
        armor: None,
        fire_immune: Some(FireImmune(true)),
        effect: None,
        damage_type: damage_type_keys::IN_FIRE,
        health: 20.0,
    },
    Case {
        name: "the other cow burns",
        entity_type: EntityType::Cow,
        armor: None,
        fire_immune: Some(FireImmune(false)),
        effect: None,
        damage_type: damage_type_keys::IN_FIRE,
        health: 10.0,
    },
    Case {
        name: "the own value of a zombified piglin makes it burn",
        entity_type: EntityType::ZombifiedPiglin,
        armor: None,
        fire_immune: Some(FireImmune(false)),
        effect: None,
        damage_type: damage_type_keys::IN_FIRE,
        health: 10.0,
    },
    Case {
        name: "fire resistance protects a mob",
        entity_type: EntityType::Pig,
        armor: None,
        fire_immune: Some(FireImmune(false)),
        effect: Some(MobEffect::FireResistance),
        damage_type: damage_type_keys::IN_FIRE,
        health: 20.0,
    },
    Case {
        name: "fire resistance protects a player",
        entity_type: EntityType::Player,
        armor: None,
        fire_immune: None,
        effect: Some(MobEffect::FireResistance),
        damage_type: damage_type_keys::IN_FIRE,
        health: 20.0,
    },
    Case {
        name: "fire resistance does not stop a cactus",
        entity_type: EntityType::Pig,
        armor: None,
        fire_immune: None,
        effect: Some(MobEffect::FireResistance),
        damage_type: damage_type_keys::CACTUS,
        health: 10.0,
    },
];

fn target(app: &mut App, uuid: u128, case: &Case) -> Entity {
    let entity = scene::living(app, uuid, 20.0);
    let world = app.world_mut();
    world.entity_mut(entity).insert(case.entity_type);
    if let Some(armor) = case.armor {
        let bases =
            mcrs_minecraft_entity::attribute_bases(case.entity_type).expect("a living type");
        let mut instances = AttributeInstances::new(bases);
        let _ = instances
            .apply(Attribute::Armor, &InstanceEdit::SetBase(armor))
            .expect("the type has armor");
        spawn_attributes(world.commands().entity(entity), instances);
        world.flush();
    }
    if let Some(fire_immune) = case.fire_immune {
        world.entity_mut(entity).insert(fire_immune);
    }
    if let Some(kind) = case.effect {
        let mut effects = ActiveEffects::default();
        let _ = effects.add(
            Effect::new(kind, 0, EffectDuration::Ticks(200), EffectFlags::default()),
            |_| true,
            &mut Vec::new(),
        );
        world.entity_mut(entity).insert(effects);
    }
    entity
}

#[test]
fn a_hit_reads_the_immunities_and_the_armor_of_a_target_spawned_before_the_registries() {
    let mut app = scene::app(Executor::Single);
    let targets: Vec<Entity> = (1..)
        .zip(&CASES)
        .map(|(uuid, case)| target(&mut app, uuid, case))
        .collect();
    let registries = test_registries();
    app.insert_resource(CurrentRegistries::new(registries.clone()));
    scene::tick(&mut app);
    for (&entity, case) in targets.iter().zip(&CASES) {
        let damage_type = registries
            .id_of(DAMAGE_TYPE.location(), case.damage_type.location())
            .expect("a vanilla damage type");
        scene::push(
            &mut app,
            scene::request(
                entity,
                10.0,
                u32::from(damage_type),
                WriterKey::Command { sequence: 0 },
            ),
        );
    }
    scene::tick(&mut app);
    for (&entity, case) in targets.iter().zip(&CASES) {
        assert_eq!(
            scene::health(&app, entity),
            Some(case.health),
            "{}",
            case.name
        );
    }
}
