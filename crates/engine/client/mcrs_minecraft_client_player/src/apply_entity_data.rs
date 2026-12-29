use mcrs_minecraft_entity::is_ageable;
use mcrs_minecraft_entity_kind::LivingKind;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::{KindData, SyncedData, VariantId};
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, MetadataEntry, SnifferState};
use mcrs_minecraft_protocol_field::entity_data_index::{
    ARMOR_STAND_FLAG_MARKER, ARMOR_STAND_FLAG_SMALL, ARMOR_STAND_FLAGS, BABY,
    DISPLAY_TELEPORT_DURATION, HEALTH, INTERACTION_HEIGHT, INTERACTION_WIDTH, POSE,
};

const PIGLIN_BABY: u8 = 17;

pub fn apply_entity_data<'a>(
    synced: &mut SyncedData,
    kind: EntityType,
    entries: impl IntoIterator<Item = &'a MetadataEntry<'a>>,
) {
    for entry in entries {
        mark_interaction_size(synced, kind, entry.index);
        if !apply_kind_entry(synced, kind, entry) {
            apply_entry(synced, kind, entry);
        }
    }
}

fn mark_interaction_size(synced: &mut SyncedData, kind: EntityType, index: u8) {
    if kind != EntityType::Interaction
        || !matches!(index, POSE | INTERACTION_WIDTH | INTERACTION_HEIGHT)
    {
        return;
    }
    if let KindData::Interaction { size_received, .. } = &mut synced.kind_data {
        *size_received = true;
    }
}

fn apply_entry(synced: &mut SyncedData, kind: EntityType, entry: &MetadataEntry<'_>) {
    let living = LivingKind::of(kind).is_some();
    match (entry.index, &entry.value) {
        (POSE, MetaDataValue::Pose(pose)) => synced.pose = *pose,
        (HEALTH, MetaDataValue::Float(health)) if living => synced.health = *health,
        (index, MetaDataValue::Boolean(baby)) if baby_index(kind) == Some(index) => {
            synced.baby = *baby;
        }
        (_, MetaDataValue::PigVariant(id)) => synced.variant = Some(VariantId::Pig(*id)),
        (_, MetaDataValue::FrogVariant(id)) => synced.variant = Some(VariantId::Frog(*id)),
        _ => {}
    }
}

fn baby_index(kind: EntityType) -> Option<u8> {
    use EntityType as T;
    match kind {
        T::Frog | T::Parrot | T::Slime | T::MagmaCube | T::CamelHusk | T::ZombieNautilus => None,
        T::Zombie
        | T::Husk
        | T::Drowned
        | T::Frostbite
        | T::ZombieVillager
        | T::ZombifiedPiglin
        | T::Zoglin => Some(BABY),
        T::Piglin => Some(PIGLIN_BABY),
        kind if is_ageable(kind) => Some(BABY),
        _ => None,
    }
}

fn apply_kind_entry(synced: &mut SyncedData, kind: EntityType, entry: &MetadataEntry<'_>) -> bool {
    use EntityType as T;
    let kind_data = synced.kind_data;
    let next = match (kind, entry.index, &entry.value) {
        (T::Phantom, 16, MetaDataValue::VarInt(size))
        | (T::Slime | T::MagmaCube | T::SulfurCube, 18, MetaDataValue::VarInt(size)) => {
            KindData::Size(size.0)
        }
        (
            T::Horse | T::Donkey | T::Mule | T::SkeletonHorse | T::ZombieHorse,
            18,
            MetaDataValue::Byte(flags),
        ) => KindData::HorseFlags(*flags as u8),
        (T::Camel | T::CamelHusk, 20, MetaDataValue::VarLong(tick)) => {
            KindData::LastPoseTick(tick.0)
        }
        (T::Shulker, 16, MetaDataValue::Direction(face)) => match kind_data {
            KindData::Shulker { peek, .. } => KindData::Shulker {
                attach_face: *face,
                peek,
            },
            _ => return false,
        },
        (T::Shulker, 17, MetaDataValue::Byte(peek)) => match kind_data {
            KindData::Shulker { attach_face, .. } => KindData::Shulker {
                attach_face,
                peek: *peek as u8,
            },
            _ => return false,
        },
        (T::PolarBear, 18, MetaDataValue::Boolean(standing)) => KindData::Standing(*standing),
        (T::Pufferfish, 17, MetaDataValue::VarInt(state)) => KindData::PuffState(state.0),
        (T::Salmon, 17, MetaDataValue::VarInt(size)) => KindData::SizeType(size.0),
        (T::Sniffer, 18, MetaDataValue::SnifferState(state)) => {
            KindData::Digging(*state == SnifferState::Digging)
        }
        (
            T::TextDisplay | T::BlockDisplay | T::ItemDisplay,
            DISPLAY_TELEPORT_DURATION,
            MetaDataValue::VarInt(ticks),
        ) => KindData::TeleportDuration(ticks.0),
        (T::ArmorStand, ARMOR_STAND_FLAGS, MetaDataValue::Byte(flags)) => {
            synced.baby = *flags as u8 & ARMOR_STAND_FLAG_SMALL != 0;
            KindData::Marker(*flags as u8 & ARMOR_STAND_FLAG_MARKER != 0)
        }
        (T::Interaction, INTERACTION_WIDTH, MetaDataValue::Float(width)) => match kind_data {
            KindData::Interaction {
                height,
                size_received,
                ..
            } => KindData::Interaction {
                width: *width,
                height,
                size_received,
            },
            _ => return false,
        },
        (T::Interaction, INTERACTION_HEIGHT, MetaDataValue::Float(height)) => match kind_data {
            KindData::Interaction {
                width,
                size_received,
                ..
            } => KindData::Interaction {
                width,
                height: *height,
                size_received,
            },
            _ => return false,
        },
        _ => return false,
    };
    synced.kind_data = next;
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_core::Direction;
    use mcrs_minecraft_resource_id::Id;

    fn entry(index: u8, value: MetaDataValue<'static>) -> MetadataEntry<'static> {
        MetadataEntry { index, value }
    }

    #[test]
    fn a_pig_reads_the_living_and_ageable_indices_and_its_variant() {
        let mut data = SyncedData::default();
        let variant = Id::checked(2, 4).unwrap();
        apply_entity_data(
            &mut data,
            EntityType::Pig,
            &[
                entry(9, MetaDataValue::Float(0.0)),
                entry(16, MetaDataValue::Boolean(true)),
                entry(19, MetaDataValue::PigVariant(variant)),
            ],
        );
        assert!(data.is_dying());
        assert!(data.baby);
        assert_eq!(data.variant, Some(VariantId::Pig(variant)));
    }

    #[test]
    fn an_index_of_another_type_is_ignored() {
        let mut data = SyncedData::default();
        apply_entity_data(
            &mut data,
            EntityType::Player,
            &[entry(16, MetaDataValue::Boolean(true))],
        );
        assert!(!data.baby, "a player has no baby flag at index 16");
    }

    #[test]
    fn the_baby_flag_and_the_box_entries_follow_the_type() {
        let added = |kind| SyncedData {
            kind_data: KindData::initial(kind),
            ..SyncedData::default()
        };
        let baby = |kind| SyncedData {
            baby: true,
            ..added(kind)
        };
        let cases = [
            (
                EntityType::Piglin,
                entry(17, MetaDataValue::Boolean(true)),
                baby(EntityType::Piglin),
            ),
            (
                EntityType::Piglin,
                entry(16, MetaDataValue::Boolean(true)),
                added(EntityType::Piglin),
            ),
            (
                EntityType::Zombie,
                entry(16, MetaDataValue::Boolean(true)),
                baby(EntityType::Zombie),
            ),
            (
                EntityType::Frog,
                entry(16, MetaDataValue::Boolean(true)),
                added(EntityType::Frog),
            ),
            (
                EntityType::ArmorStand,
                entry(15, MetaDataValue::Byte(0x11)),
                SyncedData {
                    kind_data: KindData::Marker(true),
                    ..baby(EntityType::ArmorStand)
                },
            ),
            (
                EntityType::Interaction,
                entry(9, MetaDataValue::Float(3.0)),
                SyncedData {
                    kind_data: KindData::Interaction {
                        width: 1.0,
                        height: 3.0,
                        size_received: true,
                    },
                    ..added(EntityType::Interaction)
                },
            ),
            (
                EntityType::Shulker,
                entry(17, MetaDataValue::Byte(30)),
                SyncedData {
                    kind_data: KindData::Shulker {
                        attach_face: Direction::Down,
                        peek: 30,
                    },
                    ..added(EntityType::Shulker)
                },
            ),
        ];
        for (kind, sent, expected) in cases {
            let mut data = added(kind);
            apply_entity_data(&mut data, kind, &[sent]);
            assert_eq!(data, expected, "{kind:?}");
        }
    }
}
