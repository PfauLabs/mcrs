use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::attribute_base_table::attribute_bases;

#[must_use]
pub fn is_aimable(entity_type: EntityType) -> bool {
    match entity_type {
        EntityType::EnderDragon => false,
        EntityType::AcaciaBoat
        | EntityType::AcaciaChestBoat
        | EntityType::BambooChestRaft
        | EntityType::BambooRaft
        | EntityType::BirchBoat
        | EntityType::BirchChestBoat
        | EntityType::CherryBoat
        | EntityType::CherryChestBoat
        | EntityType::DarkOakBoat
        | EntityType::DarkOakChestBoat
        | EntityType::JungleBoat
        | EntityType::JungleChestBoat
        | EntityType::MangroveBoat
        | EntityType::MangroveChestBoat
        | EntityType::OakBoat
        | EntityType::OakChestBoat
        | EntityType::PaleOakBoat
        | EntityType::PaleOakChestBoat
        | EntityType::PoplarBoat
        | EntityType::PoplarChestBoat
        | EntityType::SpruceBoat
        | EntityType::SpruceChestBoat
        | EntityType::ChestMinecart
        | EntityType::CommandBlockMinecart
        | EntityType::FurnaceMinecart
        | EntityType::HopperMinecart
        | EntityType::Minecart
        | EntityType::SpawnerMinecart
        | EntityType::TntMinecart
        | EntityType::Cushion
        | EntityType::EndCrystal
        | EntityType::ShulkerBullet
        | EntityType::Interaction
        | EntityType::FallingBlock
        | EntityType::Tnt => true,
        _ => is_block_attached(entity_type) || attribute_bases(entity_type).is_some(),
    }
}

#[must_use]
pub const fn is_block_attached(entity_type: EntityType) -> bool {
    matches!(
        entity_type,
        EntityType::ItemFrame
            | EntityType::GlowItemFrame
            | EntityType::Painting
            | EntityType::LeashKnot
    )
}
