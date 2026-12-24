use bevy_ecs::system::EntityCommands;
use mcrs_minecraft_entity_kind::kind;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

pub fn insert_kind(mut entity: EntityCommands, entity_type: EntityType) {
    match entity_type {
        EntityType::Pig => entity.insert(kind::Pig),
        EntityType::Cow => entity.insert(kind::Cow),
        EntityType::Sheep => entity.insert(kind::Sheep),
        EntityType::Chicken => entity.insert(kind::Chicken),
        EntityType::Cat => entity.insert(kind::Cat),
        EntityType::Wolf => entity.insert(kind::Wolf),
        EntityType::ZombifiedPiglin => entity.insert(kind::ZombifiedPiglin),
        EntityType::Warden => entity.insert(kind::Warden),
        EntityType::Frog => entity.insert(kind::Frog),
        EntityType::Zombie => entity.insert(kind::Zombie),
        EntityType::Husk => entity.insert(kind::Husk),
        EntityType::Drowned => entity.insert(kind::Drowned),
        EntityType::Skeleton => entity.insert(kind::Skeleton),
        EntityType::Stray => entity.insert(kind::Stray),
        EntityType::Spider => entity.insert(kind::Spider),
        EntityType::CaveSpider => entity.insert(kind::CaveSpider),
        EntityType::Creeper => entity.insert(kind::Creeper),
        EntityType::Mooshroom => entity.insert(kind::Mooshroom),
        EntityType::PolarBear => entity.insert(kind::PolarBear),
        EntityType::Villager => entity.insert(kind::Villager),
        EntityType::IronGolem => entity.insert(kind::IronGolem),
        EntityType::Player => entity.insert(kind::Player),
        EntityType::Item => entity.insert(kind::Item),
        EntityType::FallingBlock => entity.insert(kind::FallingBlock),
        EntityType::Tnt => entity.insert(kind::Tnt),
        EntityType::ExperienceOrb => entity.insert(kind::ExperienceOrb),
        EntityType::TextDisplay => entity.insert(kind::TextDisplay),
        EntityType::BlockDisplay => entity.insert(kind::BlockDisplay),
        EntityType::ItemDisplay => entity.insert(kind::ItemDisplay),
        EntityType::Interaction => entity.insert(kind::Interaction),
        EntityType::ItemFrame => entity.insert(kind::ItemFrame),
        EntityType::GlowItemFrame => entity.insert(kind::GlowItemFrame),
        EntityType::ArmorStand => entity.insert(kind::ArmorStand),
        _ => return,
    };
}

#[cfg(test)]
mod tests {
    use bevy_ecs::world::World;
    use mcrs_minecraft_entity_kind::{
        BabyScale, ClientMotion, EntitySize, FireImmune, HeadLimits, LivingKind, Tame,
        TrackingRange, TracksVelocity, UpdateInterval, WalkTargetFactor, has_kind,
    };

    use super::*;

    #[test]
    fn each_type_with_a_kind_gets_the_values_of_its_type() {
        let mut world = World::new();
        for &entity_type in EntityType::ALL {
            let entity = world.spawn_empty().id();
            insert_kind(world.commands().entity(entity), entity_type);
            world.flush();
            let living = LivingKind::of(entity_type).is_some();
            let entity = world.entity(entity);
            assert_eq!(
                entity
                    .get_components::<(
                        &EntityType,
                        &EntitySize,
                        &TrackingRange,
                        &UpdateInterval,
                        &TracksVelocity,
                        &ClientMotion,
                        &FireImmune,
                    )>()
                    .ok(),
                has_kind(entity_type).then_some((
                    &entity_type,
                    &EntitySize::of(entity_type),
                    &TrackingRange::of(entity_type),
                    &UpdateInterval::of(entity_type),
                    &TracksVelocity::of(entity_type),
                    &ClientMotion::of(entity_type),
                    &FireImmune::of(entity_type),
                )),
                "{entity_type:?}"
            );
            assert_eq!(
                (
                    entity.get().copied(),
                    entity.get().copied(),
                    entity.get().copied(),
                    entity.get().copied(),
                    entity.get().copied(),
                ),
                (
                    living.then_some(BabyScale::of(entity_type)),
                    living.then_some(WalkTargetFactor::of(entity_type)),
                    LivingKind::of(entity_type),
                    Tame::of(entity_type),
                    HeadLimits::of(entity_type),
                ),
                "{entity_type:?}"
            );
        }
    }
}
