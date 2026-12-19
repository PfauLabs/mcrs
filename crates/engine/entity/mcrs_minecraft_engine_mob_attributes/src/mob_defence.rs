use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::message::MessageReader;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_damage::DamageTags;
use mcrs_minecraft_damage::Defence;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_entity::EntityTypeData;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_type_key::entity_type_tag_keys;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::Registered;

use crate::attribute_changed::AttributeChanged;
use crate::attributes::Attributes;

type Defended<'w, 's> = Query<
    'w,
    's,
    (
        &'static EntityType,
        Option<&'static Attributes>,
        &'static mut Defence,
    ),
    With<Mob>,
>;

pub(crate) fn fill_defence(
    add: On<Add<Mob>>,
    registries: Option<Res<CurrentRegistries>>,
    mut mobs: Defended,
) {
    let entity = add.event().entity;
    refresh_defence(entity, mobs.reborrow());
    if let Ok((&entity_type, _, mut defence)) = mobs.get_mut(entity)
        && let Some(kind) = EntityTypeData::of(entity_type)
    {
        let immune = immunity(kind, registries.as_deref());
        if defence.immune != immune {
            defence.immune = immune;
        }
    }
}

pub(crate) fn project_defence(mut changed: MessageReader<AttributeChanged>, mut mobs: Defended) {
    for change in changed.read() {
        if matches!(
            change.attribute,
            Attribute::Armor | Attribute::ArmorToughness
        ) {
            refresh_defence(change.target, mobs.reborrow());
        }
    }
}

fn refresh_defence(entity: Entity, mut mobs: Defended<'_, '_>) {
    let Ok((_, attributes, mut defence)) = mobs.get_mut(entity) else {
        return;
    };
    let value = |attribute| {
        attributes
            .and_then(|attributes| attributes.instances().value(attribute))
            .unwrap_or(0.0) as f32
    };
    let next = Defence::new(
        value(Attribute::Armor),
        value(Attribute::ArmorToughness),
        defence.resistance,
        defence.immune,
    );
    defence.set_if_neq(next);
}

fn immunity(kind: &EntityTypeData, registries: Option<&CurrentRegistries>) -> DamageTags {
    let mut immune = DamageTags::empty();
    if kind.fire_immune {
        immune = immune.union(DamageTags::IS_FIRE);
    }
    if registries.is_some_and(|registries| fall_immune(registries, kind.entity_type)) {
        immune = immune.union(DamageTags::IS_FALL);
    }
    immune
}

fn fall_immune(registries: &CurrentRegistries, entity_type: EntityType) -> bool {
    let Some(tags) = registries.tags::<EntityType>() else {
        return false;
    };
    let Some(tag) = tags.id(entity_type_tag_keys::FALL_DAMAGE_IMMUNE) else {
        return false;
    };
    let Some(id) = registries.id_of(EntityType::REGISTRY.location(), entity_type.location()) else {
        return false;
    };
    tags.members(tag).any(|member| member.number() == id)
}
