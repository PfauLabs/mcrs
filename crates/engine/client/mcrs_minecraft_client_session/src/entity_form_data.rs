use bevy::prelude::*;
use mcrs_minecraft_engine_entity_data::{EntityDataAppExt, ReceivedEntity, ReceivedTarget};
use mcrs_minecraft_entity::is_ageable;
use mcrs_minecraft_entity_kind::LivingKind;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_value::{Baby, ShownHealth, VariantId};
use mcrs_minecraft_entity_visual::KindData;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, SnifferState};
use mcrs_minecraft_protocol_field::entity_data_index as index;

use EntityType as T;

pub fn insert_entity_form(mut entity: EntityCommands, kind: EntityType) {
    if LivingKind::of(kind).is_some() {
        entity.insert((Pose::default(), ShownHealth::default()));
    }
    if kind == T::ArmorStand || baby_index(kind).is_some() {
        entity.insert(Baby::default());
    }
    if let Some(kind_data) = KindData::initial(kind) {
        entity.insert(kind_data);
    }
}

pub(crate) fn add_entity_form_rows(app: &mut App) {
    app.received_data(T::ALL)
        .entry(index::POSE, |value, entity| {
            if let MetaDataValue::Pose(pose) = value {
                entity.set(*pose);
            }
        });
    app.received_data(&kinds_that(|kind| LivingKind::of(kind).is_some()))
        .entry(index::HEALTH, |value, entity| {
            if let MetaDataValue::Float(health) = value
                && entity.target() == ReceivedTarget::Other
            {
                entity.set(ShownHealth(*health));
            }
        });
    for baby in [index::BABY, index::PIGLIN_BABY] {
        app.received_data(&kinds_that(|kind| baby_index(kind) == Some(baby)))
            .entry(baby, |value, entity| {
                if let MetaDataValue::Boolean(baby) = value {
                    entity.set(Baby(*baby));
                }
            });
    }
    app.received_data(&[T::Pig])
        .entry(index::PIG_VARIANT, |value, entity| {
            if let MetaDataValue::PigVariant(id) = value {
                entity.insert(VariantId::Pig(*id));
            }
        });
    app.received_data(&[T::Frog])
        .entry(index::FROG_VARIANT, |value, entity| {
            if let MetaDataValue::FrogVariant(id) = value {
                entity.insert(VariantId::Frog(*id));
            }
        });
    add_size_rows(app);
    add_state_rows(app);
    add_shulker_rows(app);
    add_interaction_rows(app);
}

fn add_size_rows(app: &mut App) {
    app.received_data(&[T::Phantom])
        .entry(index::PHANTOM_SIZE, size);
    app.received_data(&[T::Slime, T::MagmaCube, T::SulfurCube])
        .entry(index::CUBE_SIZE, size);
    app.received_data(&[T::Salmon])
        .entry(index::SALMON_SIZE, |value, entity| {
            if let MetaDataValue::VarInt(size) = value {
                entity.insert(KindData::SizeType(size.0));
            }
        });
    app.received_data(&[T::ArmorStand])
        .entry(index::ARMOR_STAND_FLAGS, |value, entity| {
            if let MetaDataValue::Byte(flags) = value {
                let holds = |bit| flags.cast_unsigned() & bit != 0;
                entity.set(Baby(holds(index::ARMOR_STAND_FLAG_SMALL)));
                entity.insert(KindData::Marker(holds(index::ARMOR_STAND_FLAG_MARKER)));
            }
        });
}

fn add_state_rows(app: &mut App) {
    app.received_data(&[
        T::Horse,
        T::Donkey,
        T::Mule,
        T::SkeletonHorse,
        T::ZombieHorse,
    ])
    .entry(index::HORSE_FLAGS, |value, entity| {
        if let MetaDataValue::Byte(flags) = value {
            entity.insert(KindData::HorseFlags(flags.cast_unsigned()));
        }
    });
    app.received_data(&[T::Camel, T::CamelHusk]).entry(
        index::CAMEL_LAST_POSE_TICK,
        |value, entity| {
            if let MetaDataValue::VarLong(tick) = value {
                entity.insert(KindData::LastPoseTick(tick.0));
            }
        },
    );
    app.received_data(&[T::PolarBear])
        .entry(index::POLAR_BEAR_STANDING, |value, entity| {
            if let MetaDataValue::Boolean(standing) = value {
                entity.insert(KindData::Standing(*standing));
            }
        });
    app.received_data(&[T::Pufferfish])
        .entry(index::PUFFERFISH_STATE, |value, entity| {
            if let MetaDataValue::VarInt(state) = value {
                entity.insert(KindData::PuffState(state.0));
            }
        });
    app.received_data(&[T::Sniffer])
        .entry(index::SNIFFER_STATE, |value, entity| {
            if let MetaDataValue::SnifferState(state) = value {
                entity.insert(KindData::Digging(*state == SnifferState::Digging));
            }
        });
    app.received_data(&[T::TextDisplay, T::BlockDisplay, T::ItemDisplay])
        .entry(index::DISPLAY_TELEPORT_DURATION, |value, entity| {
            if let MetaDataValue::VarInt(ticks) = value {
                entity.insert(KindData::TeleportDuration(ticks.0));
            }
        });
}

fn add_shulker_rows(app: &mut App) {
    app.received_data(&[T::Shulker])
        .entry(index::SHULKER_ATTACH_FACE, |value, entity| {
            if let MetaDataValue::Direction(sent) = *value {
                entity.update(move |held: &mut KindData| {
                    if let KindData::Shulker { attach_face, .. } = held {
                        *attach_face = sent;
                    }
                });
            }
        })
        .entry(index::SHULKER_PEEK, |value, entity| {
            if let MetaDataValue::Byte(sent) = *value {
                entity.update(move |held: &mut KindData| {
                    if let KindData::Shulker { peek, .. } = held {
                        *peek = sent.cast_unsigned();
                    }
                });
            }
        });
}

fn add_interaction_rows(app: &mut App) {
    app.received_data(&[T::Interaction])
        .entry(index::POSE, |_, entity| {
            entity.update(|held: &mut KindData| {
                if let KindData::Interaction { size_received, .. } = held {
                    *size_received = true;
                }
            });
        })
        .entry(index::INTERACTION_WIDTH, |value, entity| {
            if let MetaDataValue::Float(sent) = *value {
                entity.update(move |held: &mut KindData| {
                    if let KindData::Interaction {
                        width,
                        size_received,
                        ..
                    } = held
                    {
                        *width = sent;
                        *size_received = true;
                    }
                });
            }
        })
        .entry(index::INTERACTION_HEIGHT, |value, entity| {
            if let MetaDataValue::Float(sent) = *value {
                entity.update(move |held: &mut KindData| {
                    if let KindData::Interaction {
                        height,
                        size_received,
                        ..
                    } = held
                    {
                        *height = sent;
                        *size_received = true;
                    }
                });
            }
        });
}

fn size(value: &MetaDataValue<'_>, entity: &mut ReceivedEntity<'_>) {
    if let MetaDataValue::VarInt(size) = value {
        entity.insert(KindData::Size(size.0));
    }
}

pub(crate) fn kinds_that(holds: impl Fn(EntityType) -> bool) -> Vec<EntityType> {
    let kinds = T::ALL.iter().copied();
    kinds.filter(|&kind| holds(kind)).collect()
}

fn baby_index(kind: EntityType) -> Option<u8> {
    match kind {
        T::Frog | T::Parrot | T::Slime | T::MagmaCube | T::CamelHusk | T::ZombieNautilus => None,
        T::Zombie
        | T::Husk
        | T::Drowned
        | T::Frostbite
        | T::ZombieVillager
        | T::ZombifiedPiglin
        | T::Zoglin => Some(index::BABY),
        T::Piglin => Some(index::PIGLIN_BABY),
        kind if is_ageable(kind) => Some(index::BABY),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;
    use mcrs_minecraft_core::Direction;
    use mcrs_minecraft_engine_entity_data::ReceivedData;
    use mcrs_minecraft_entity_visual::{EntityForm, EntityFormQuery};
    use mcrs_minecraft_protocol::VarInt;
    use mcrs_minecraft_protocol_field::entity::MetadataEntry;
    use mcrs_minecraft_resource_id::Id;

    use super::*;

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    struct Received {
        form: EntityForm,
        health: Option<ShownHealth>,
        variant: Option<VariantId>,
    }

    fn receive(
        kind: EntityType,
        target: ReceivedTarget,
        entries: &[(u8, MetaDataValue<'static>)],
    ) -> Received {
        let mut app = App::new();
        add_entity_form_rows(&mut app);
        let entity = app.world_mut().spawn_empty().id();
        insert_entity_form(app.world_mut().commands().entity(entity), kind);
        app.world_mut().flush();
        let entries: Vec<_> = entries
            .iter()
            .cloned()
            .map(|(index, value)| MetadataEntry { index, value })
            .collect();
        let world = app.world_mut();
        world
            .run_system_once(move |received: Res<ReceivedData>, mut commands: Commands| {
                let mut entity = ReceivedEntity::new(target, commands.entity(entity));
                received.receive(kind, &entries, &mut entity);
            })
            .unwrap();
        world
            .run_system_once(
                move |entities: Query<(
                    EntityFormQuery,
                    Option<&ShownHealth>,
                    Option<&VariantId>,
                )>| {
                    let (form, health, variant) = entities.get(entity).unwrap();
                    Received {
                        form: form.into(),
                        health: health.copied(),
                        variant: variant.copied(),
                    }
                },
            )
            .unwrap()
    }

    #[test]
    fn each_kind_reads_the_entries_of_its_own_indices() {
        let added = |kind| receive(kind, ReceivedTarget::Other, &[]);
        let with = |kind, edit: fn(&mut EntityForm)| {
            let mut expected = added(kind);
            edit(&mut expected.form);
            expected
        };
        let pig = Id::checked(2, 4).unwrap();
        let frog = Id::checked(1, 3).unwrap();
        let cases = [
            (
                T::Pig,
                vec![
                    (6, MetaDataValue::Pose(Pose::Sleeping)),
                    (9, MetaDataValue::Float(0.0)),
                    (16, MetaDataValue::Boolean(true)),
                    (19, MetaDataValue::PigVariant(pig)),
                ],
                Received {
                    form: EntityForm {
                        pose: Pose::Sleeping,
                        baby: Baby(true),
                        ..EntityForm::default()
                    },
                    health: Some(ShownHealth(0.0)),
                    variant: Some(VariantId::Pig(pig)),
                },
            ),
            (
                T::Frog,
                vec![
                    (16, MetaDataValue::Boolean(true)),
                    (18, MetaDataValue::FrogVariant(frog)),
                ],
                Received {
                    variant: Some(VariantId::Frog(frog)),
                    ..added(T::Frog)
                },
            ),
            (
                T::Player,
                vec![(16, MetaDataValue::Boolean(true))],
                added(T::Player),
            ),
            (
                T::Piglin,
                vec![(17, MetaDataValue::Boolean(true))],
                with(T::Piglin, |form| form.baby = Baby(true)),
            ),
            (
                T::Piglin,
                vec![(16, MetaDataValue::Boolean(true))],
                added(T::Piglin),
            ),
            (
                T::Zombie,
                vec![(16, MetaDataValue::Boolean(true))],
                with(T::Zombie, |form| form.baby = Baby(true)),
            ),
            (
                T::Slime,
                vec![(18, MetaDataValue::VarInt(VarInt(3)))],
                with(T::Slime, |form| form.kind_data = Some(KindData::Size(3))),
            ),
            (
                T::ArmorStand,
                vec![(15, MetaDataValue::Byte(0x11))],
                with(T::ArmorStand, |form| {
                    form.baby = Baby(true);
                    form.kind_data = Some(KindData::Marker(true));
                }),
            ),
            (
                T::Interaction,
                vec![(9, MetaDataValue::Float(3.0))],
                with(T::Interaction, |form| {
                    form.kind_data = Some(KindData::Interaction {
                        width: 1.0,
                        height: 3.0,
                        size_received: true,
                    });
                }),
            ),
            (
                T::Shulker,
                vec![
                    (16, MetaDataValue::Direction(Direction::North)),
                    (17, MetaDataValue::Byte(30)),
                ],
                with(T::Shulker, |form| {
                    form.kind_data = Some(KindData::Shulker {
                        attach_face: Direction::North,
                        peek: 30,
                    });
                }),
            ),
        ];
        for (kind, entries, expected) in cases {
            let received = receive(kind, ReceivedTarget::Other, &entries);
            assert_eq!(received, expected, "{kind:?} {entries:?}");
        }
    }

    #[test]
    fn the_health_entry_of_the_own_player_leaves_the_shown_health() {
        let entries = [(9, MetaDataValue::Float(3.0))];
        for (target, health) in [(ReceivedTarget::Own, 1.0), (ReceivedTarget::Other, 3.0)] {
            assert_eq!(
                receive(T::Player, target, &entries).health,
                Some(ShownHealth(health)),
                "{target:?}"
            );
        }
    }
}
