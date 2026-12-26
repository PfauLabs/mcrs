use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_vanilla_mob_ai::FarmAnimal;
use mcrs_minecraft_vanilla_mob_ai::FarmAnimalGoals;

pub fn pig_mind(entity_type: EntityType) -> Option<FarmAnimalGoals> {
    (entity_type == EntityType::Pig).then(|| FarmAnimalGoals::new(FarmAnimal::Pig))
}
