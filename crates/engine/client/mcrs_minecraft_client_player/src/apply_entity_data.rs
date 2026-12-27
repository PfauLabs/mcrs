use mcrs_minecraft_entity::is_ageable;
use mcrs_minecraft_entity_kind::{is_living, is_mob, is_tame};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::{
    BodyData, NameText, PaintingPicture, SyncedData, UPSIDE_DOWN_NAMES, VariantId,
};
use mcrs_minecraft_item::Text;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_component_key::registry_keys::PaintingVariantValue;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol_field::entity::{
    ArmadilloState, MetaDataValue, MetadataEntry, SnifferState,
};
use mcrs_minecraft_protocol_field::entity_data_index::{
    AGE_LOCKED, ARMOR_STAND_FLAG_MARKER, ARMOR_STAND_FLAG_SMALL, ARMOR_STAND_FLAGS, BABY,
    CUSTOM_NAME, DISPLAY_TELEPORT_DURATION, HEALTH, INTERACTION_HEIGHT, INTERACTION_WIDTH,
    LIVING_FLAGS, MOB_FLAGS, NAME_VISIBLE, POSE, SHARED_FLAGS, SLEEPING_POSITION, TAME_FLAGS,
    TICKS_FROZEN,
};
use mcrs_minecraft_registries::{Named, Ref, Wire};
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_text::{RawText, TextContent};

const PIGLIN_BABY: u8 = 17;
const MAP_ID: ComponentType = ComponentType(DataComponentType::MapId.id().number());

pub fn apply_entity_data<'a>(
    synced: &mut SyncedData,
    kind: EntityType,
    entries: impl IntoIterator<Item = &'a MetadataEntry<'a>>,
) {
    for entry in entries {
        mark_interaction_size(synced, kind, entry.index);
        if !apply_body_entry(synced, kind, entry) {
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
    if let BodyData::Interaction { size_received, .. } = &mut synced.body {
        *size_received = true;
    }
}

fn apply_entry(synced: &mut SyncedData, kind: EntityType, entry: &MetadataEntry<'_>) {
    let living = is_living(kind);
    let ageable = is_ageable(kind);
    let tame = is_tame(kind);
    let mob = is_mob(kind);
    match (entry.index, &entry.value) {
        (SHARED_FLAGS, MetaDataValue::Byte(flags)) => synced.shared_flags = *flags as u8,
        (CUSTOM_NAME, MetaDataValue::OptionalText(raw)) => {
            synced.custom_name = raw.as_ref().and_then(read_name);
            synced.upside_down = synced.custom_name.as_ref().is_some_and(is_upside_down_name);
        }
        (NAME_VISIBLE, MetaDataValue::Boolean(visible)) => synced.name_visible = *visible,
        (POSE, MetaDataValue::Pose(pose)) => synced.pose = *pose,
        (TICKS_FROZEN, MetaDataValue::VarInt(ticks)) => synced.ticks_frozen = ticks.0,
        (LIVING_FLAGS, MetaDataValue::Byte(flags)) if living => {
            synced.living_flags = *flags as u8;
        }
        (HEALTH, MetaDataValue::Float(health)) if living => synced.health = *health,
        (SLEEPING_POSITION, MetaDataValue::OptionalBlockPos(at)) if living => {
            synced.sleeping_position = *at;
        }
        (MOB_FLAGS, MetaDataValue::Byte(flags)) if mob => synced.mob_flags = *flags as u8,
        (index, MetaDataValue::Boolean(baby)) if baby_index(kind) == Some(index) => {
            synced.baby = *baby;
        }
        (AGE_LOCKED, MetaDataValue::Boolean(locked)) if ageable => synced.age_locked = *locked,
        (TAME_FLAGS, MetaDataValue::Byte(flags)) if tame => synced.tame_flags = *flags as u8,
        (_, MetaDataValue::PigVariant(id)) => synced.variant = Some(VariantId::Pig(*id)),
        (_, MetaDataValue::FrogVariant(id)) => synced.variant = Some(VariantId::Frog(*id)),
        _ => {}
    }
}

fn read_name(raw: &RawText<'_>) -> Option<NameText> {
    NameText::decode(&mut raw.as_bytes()).ok()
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

fn apply_body_entry(synced: &mut SyncedData, kind: EntityType, entry: &MetadataEntry<'_>) -> bool {
    use EntityType as T;
    let body = synced.body;
    let next = match (kind, entry.index, &entry.value) {
        (T::Phantom, 16, MetaDataValue::VarInt(size))
        | (T::Slime | T::MagmaCube | T::SulfurCube, 18, MetaDataValue::VarInt(size)) => {
            BodyData::Size(size.0)
        }
        (
            T::Horse | T::Donkey | T::Mule | T::SkeletonHorse | T::ZombieHorse,
            18,
            MetaDataValue::Byte(flags),
        ) => BodyData::HorseFlags(*flags as u8),
        (T::Camel | T::CamelHusk, 20, MetaDataValue::VarLong(tick)) => {
            BodyData::LastPoseTick(tick.0)
        }
        (T::Shulker, 16, MetaDataValue::Direction(face)) => match body {
            BodyData::Shulker { peek, .. } => BodyData::Shulker {
                attach_face: *face,
                peek,
            },
            _ => return false,
        },
        (T::Shulker, 17, MetaDataValue::Byte(peek)) => match body {
            BodyData::Shulker { attach_face, .. } => BodyData::Shulker {
                attach_face,
                peek: *peek as u8,
            },
            _ => return false,
        },
        (T::PolarBear, 18, MetaDataValue::Boolean(standing)) => BodyData::Standing(*standing),
        (T::Pufferfish, 17, MetaDataValue::VarInt(state)) => BodyData::PuffState(state.0),
        (T::Salmon, 17, MetaDataValue::VarInt(size)) => BodyData::SizeType(size.0),
        (T::Sniffer, 18, MetaDataValue::SnifferState(state)) => {
            BodyData::Digging(*state == SnifferState::Digging)
        }
        (T::Armadillo, 18, MetaDataValue::ArmadilloState(state)) => {
            BodyData::RolledUp(*state != ArmadilloState::Idle)
        }
        (T::ItemFrame | T::GlowItemFrame | T::Painting, 8, MetaDataValue::Direction(front)) => {
            body.facing(*front)
        }
        (T::ItemFrame | T::GlowItemFrame, 9, MetaDataValue::Slot(stack)) => match body {
            BodyData::ItemFrame { front, .. } => BodyData::ItemFrame {
                front,
                holds_map: stack
                    .added_types()
                    .is_ok_and(|types| types.contains(&MAP_ID)),
            },
            _ => return false,
        },
        (T::Painting, 9, MetaDataValue::PaintingVariant(variant)) => match body {
            BodyData::Painting { front, .. } => BodyData::Painting {
                front,
                variant: painting_picture(variant),
            },
            _ => return false,
        },
        (T::Arrow | T::SpectralArrow | T::Trident, 10, MetaDataValue::Boolean(in_ground)) => {
            BodyData::InGround(*in_ground)
        }
        (
            T::TextDisplay | T::BlockDisplay | T::ItemDisplay,
            DISPLAY_TELEPORT_DURATION,
            MetaDataValue::VarInt(ticks),
        ) => BodyData::TeleportDuration(ticks.0),
        (T::ArmorStand, ARMOR_STAND_FLAGS, MetaDataValue::Byte(flags)) => {
            synced.baby = *flags as u8 & ARMOR_STAND_FLAG_SMALL != 0;
            BodyData::Marker(*flags as u8 & ARMOR_STAND_FLAG_MARKER != 0)
        }
        (T::Interaction, INTERACTION_WIDTH, MetaDataValue::Float(width)) => match body {
            BodyData::Interaction {
                height,
                size_received,
                ..
            } => BodyData::Interaction {
                width: *width,
                height,
                size_received,
            },
            _ => return false,
        },
        (T::Interaction, INTERACTION_HEIGHT, MetaDataValue::Float(height)) => match body {
            BodyData::Interaction {
                width,
                size_received,
                ..
            } => BodyData::Interaction {
                width,
                height: *height,
                size_received,
            },
            _ => return false,
        },
        _ => return false,
    };
    synced.body = next;
    true
}

fn painting_picture(
    variant: &Ref<Wire, PaintingVariantValue, mcrs_minecraft_item::PaintingVariantValue<Wire>>,
) -> Option<PaintingPicture> {
    match variant {
        Ref::Id(id) => {
            Id::checked(id.number(), usize::from(u16::MAX) + 1).map(PaintingPicture::Entry)
        }
        Ref::Inline(value) => Some(PaintingPicture::Inline {
            width: value.width.0,
            height: value.height.0,
        }),
    }
}

fn is_upside_down_name(name: &Text<Named>) -> bool {
    let mut plain = String::new();
    push_plain(name, &mut plain);
    UPSIDE_DOWN_NAMES.contains(&plain.as_str())
}

fn push_plain(text: &Text<Named>, plain: &mut String) {
    if let TextContent::Text { text } = &text.content {
        plain.push_str(text);
    }
    for child in &text.extra {
        push_plain(child, plain);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_core::Direction;
    use mcrs_minecraft_entity_kind::FireImmune;
    use mcrs_minecraft_item_shape::NoNames;
    use mcrs_minecraft_item_shape_codec::write_text;
    use mcrs_minecraft_protocol::VarInt;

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
                entry(0, MetaDataValue::Byte(0x21)),
                entry(9, MetaDataValue::Float(0.0)),
                entry(16, MetaDataValue::Boolean(true)),
                entry(19, MetaDataValue::PigVariant(variant)),
                entry(7, MetaDataValue::VarInt(VarInt(140))),
            ],
        );
        assert!(data.is_on_fire(FireImmune::of(EntityType::Pig)));
        assert!(data.is_invisible());
        assert!(data.is_dying());
        assert!(data.baby);
        assert!(data.is_fully_frozen());
        assert_eq!(data.variant, Some(VariantId::Pig(variant)));
    }

    #[test]
    fn the_plain_text_of_the_custom_name_turns_an_entity_upside_down() {
        let type_data = EntityType::Pig;
        let mut data = SyncedData::default();
        let name = |text: Text<Named>| {
            let mut scratch = Vec::new();
            let raw = write_text(&text, &NoNames, &mut scratch)
                .expect("the name encodes")
                .into_owned();
            entry(2, MetaDataValue::OptionalText(Some(raw)))
        };
        apply_entity_data(&mut data, type_data, &[name(Text::text("Dinner") + "bone")]);
        assert!(data.upside_down, "the siblings count in the plain text");
        apply_entity_data(&mut data, type_data, &[name(Text::text("dinnerbone"))]);
        assert!(!data.upside_down, "the comparison is case sensitive");
        apply_entity_data(&mut data, type_data, &[name(Text::text("Grumm"))]);
        apply_entity_data(
            &mut data,
            type_data,
            &[entry(2, MetaDataValue::OptionalText(None))],
        );
        assert!(!data.upside_down, "a removed name is not upside down");
        assert_eq!(data.custom_name, None, "a removed name clears the tag text");
        apply_entity_data(&mut data, type_data, &[name(Text::text("Pig"))]);
        assert_eq!(data.custom_name, Some(Text::text("Pig")));
    }

    #[test]
    fn only_a_tame_mob_reads_the_tame_flags() {
        let sitting = MetaDataValue::Byte(0x01);
        for (kind, expected) in [(EntityType::Cat, true), (EntityType::Pig, false)] {
            let mut data = SyncedData::default();
            apply_entity_data(&mut data, kind, &[entry(18, sitting.clone())]);
            assert_eq!(data.is_sitting(), expected, "{kind:?}");
        }
        let mut pig = SyncedData::default();
        apply_entity_data(
            &mut pig,
            EntityType::Pig,
            &[entry(18, MetaDataValue::VarInt(VarInt(1)))],
        );
        assert_eq!(pig.tame_flags, 0);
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
            body: BodyData::initial(kind),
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
                    body: BodyData::Marker(true),
                    ..baby(EntityType::ArmorStand)
                },
            ),
            (
                EntityType::Interaction,
                entry(9, MetaDataValue::Float(3.0)),
                SyncedData {
                    body: BodyData::Interaction {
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
                    body: BodyData::Shulker {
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
