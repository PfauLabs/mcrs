use bevy_app::{App, FixedUpdate};
use bevy_ecs::message::Messages;
use glam::DVec3;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_damage::{DamageSource, HitOutcome, HitReport};
use mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD;
use mcrs_minecraft_engine_block_update::{BlockBroken, BlockPlaced};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, PacketTarget};
use mcrs_minecraft_engine_damage::{Damaged, Died};
use mcrs_minecraft_engine_dimension::DimensionPlugins;
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_protocol::table::Decoded;
use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSound;
use mcrs_minecraft_protocol_clientbound::sound::{SoundHolder, SoundSource};
use mcrs_minecraft_protocol_clientbound::table::game_clientbound::{self, ClientboundGamePacket};
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::{test_corpus, test_registries};
use mcrs_minecraft_sound_key::registry_keys::SOUND_EVENT;
use mcrs_minecraft_vanilla_sound::VanillaSoundPlugin;
use mcrs_minecraft_vanilla_weather::LightningSpawned;
use mcrs_voxel::{BlockPos, BlockStateId, SectionPos};

fn build_sound_dim() -> App {
    let mut host = App::new();
    host.add_plugins(VanillaSoundPlugin);
    host.finish();
    host.cleanup();

    let dim_plugins = host
        .world_mut()
        .remove_resource::<DimensionPlugins>()
        .expect("dimension plugins registered");
    let mut dim = App::new();
    dim.add_message::<OutboundPlayerPacket>();
    dim.insert_resource(CurrentRegistries::new(test_registries().clone()));
    dim.insert_resource(test_corpus().0.clone());
    dim_plugins.build(&OVERWORLD.to_buf(), dim.main_mut());
    dim.finish();
    dim.cleanup();
    dim
}

fn spawn_player(dim: &mut App, session: u64, pos: DVec3) -> bevy_ecs::entity::Entity {
    dim.world_mut()
        .spawn((
            Player,
            Owner(PlayerSession(session)),
            Transform {
                translation: pos,
                ..Transform::default()
            },
        ))
        .id()
}

fn decode_sounds(dim: &mut App) -> Vec<(u64, ClientboundSound)> {
    let mut out = Vec::new();
    let packets: Vec<OutboundPlayerPacket> = dim
        .world_mut()
        .resource_mut::<Messages<OutboundPlayerPacket>>()
        .drain()
        .collect();
    for packet in packets {
        let PacketTarget::SinglePlayer(PlayerSession(session)) = packet.target else {
            continue;
        };
        let PacketPayload::Replication(frames) = packet.data else {
            continue;
        };
        for frame in frames {
            let mut r = frame.as_ref();
            let id = VarInt::decode(&mut r).expect("packet id").0;
            if let Decoded::Packet(ClientboundGamePacket::ClientboundSound(sound)) =
                game_clientbound::decode(id, &mut r).expect("decode clientbound packet")
            {
                assert!(r.is_empty());
                out.push((session, sound));
            }
        }
    }
    out
}

fn sound_event_name(dim: &App, holder: &SoundHolder) -> String {
    match holder {
        SoundHolder::Direct { location, .. } => location.as_str().to_owned(),
        SoundHolder::Registry(id) => dim
            .world()
            .resource::<CurrentRegistries>()
            .names_of(SOUND_EVENT.location())
            .expect("sound_event registry")
            .get(usize::from(*id))
            .expect("valid sound id")
            .as_str()
            .to_owned(),
    }
}

#[test]
fn vanilla_sound_emits_thunder_sound_packet_on_lightning_spawned() {
    let mut dim = build_sound_dim();
    let strike_pos = DVec3::new(10.0, 64.0, -20.0);
    spawn_player(&mut dim, 1, DVec3::new(12.0, 64.0, -20.0));
    spawn_player(&mut dim, 2, DVec3::new(500.0, 64.0, 0.0));

    dim.world_mut().write_message(LightningSpawned {
        entity_id: 77,
        position: strike_pos,
    });
    dim.world_mut().run_schedule(FixedUpdate);

    let sounds = decode_sounds(&mut dim);
    let near_names: Vec<String> = sounds
        .iter()
        .filter(|(session, _)| *session == 1)
        .map(|(_, sound)| sound_event_name(&dim, &sound.sound))
        .collect();
    let far_names: Vec<String> = sounds
        .iter()
        .filter(|(session, _)| *session == 2)
        .map(|(_, sound)| sound_event_name(&dim, &sound.sound))
        .collect();

    assert!(
        near_names.contains(&"minecraft:entity.lightning_bolt.thunder".to_owned()),
        "near player missing thunder: {near_names:?}"
    );
    assert!(
        near_names.contains(&"minecraft:entity.lightning_bolt.impact".to_owned()),
        "near player missing impact: {near_names:?}"
    );
    assert!(
        far_names.contains(&"minecraft:entity.lightning_bolt.thunder".to_owned()),
        "far player missing thunder: {far_names:?}"
    );
    assert!(
        !far_names.contains(&"minecraft:entity.lightning_bolt.impact".to_owned()),
        "far player should not hear short-range impact: {far_names:?}"
    );

    for (_, sound) in &sounds {
        assert_eq!(sound.source, SoundSource::Weather);
        assert_eq!(sound.position(), strike_pos);
    }
}

#[test]
fn vanilla_sound_emits_hurt_death_and_block_sounds_without_duplicating_break_level_event() {
    let mut dim = build_sound_dim();
    let p1 = spawn_player(&mut dim, 1, DVec3::new(0.0, 64.0, 0.0));
    spawn_player(&mut dim, 2, DVec3::new(4.0, 64.0, 0.0));
    let mob = dim
        .world_mut()
        .spawn(Transform {
            translation: DVec3::new(2.0, 64.0, 0.0),
            ..Transform::default()
        })
        .id();
    let chunk = dim.world_mut().spawn_empty().id();

    let stone = dim
        .world()
        .resource::<Blocks>()
        .default_state("minecraft:stone")
        .expect("stone state");
    let source = DamageSource::of(0);

    dim.world_mut().write_message(Damaged {
        target: p1,
        source,
        report: HitReport {
            outcome: HitOutcome::Full,
            armor: 0.0,
            absorption: 0.0,
            health: 16.0,
            died: false,
        },
    });
    dim.world_mut().write_message(Damaged {
        target: mob,
        source,
        report: HitReport {
            outcome: HitOutcome::Rejected,
            armor: 0.0,
            absorption: 0.0,
            health: 20.0,
            died: false,
        },
    });
    dim.world_mut().write_message(Died {
        target: mob,
        position: DVec3::new(2.0, 64.0, 0.0),
        source,
    });
    let place_pos = BlockPos::new(1, 64, 1);
    let break_pos = BlockPos::new(2, 64, 1);
    dim.world_mut().write_message(BlockPlaced {
        chunk,
        chunk_pos: SectionPos::from(place_pos),
        block_pos: place_pos,
        old_state: BlockStateId::AIR,
        new_state: stone,
        flags: BlockUpdateFlags::ALL,
    });
    dim.world_mut().write_message(BlockBroken {
        at: break_pos,
        state: stone,
        left: BlockStateId::AIR,
        other: None,
        harvests: true,
        breaker: p1,
    });
    dim.world_mut().write_message(BlockPlaced {
        chunk,
        chunk_pos: SectionPos::from(break_pos),
        block_pos: break_pos,
        old_state: stone,
        new_state: BlockStateId::AIR,
        flags: BlockUpdateFlags::ALL,
    });

    dim.world_mut().run_schedule(FixedUpdate);

    let sounds = decode_sounds(&mut dim);
    let names_for = |session: u64| -> Vec<String> {
        sounds
            .iter()
            .filter(|(s, _)| *s == session)
            .map(|(_, sound)| sound_event_name(&dim, &sound.sound))
            .collect()
    };

    let p1_names = names_for(1);
    let p2_names = names_for(2);

    assert!(p1_names.contains(&"minecraft:entity.player.hurt".to_owned()));
    assert!(p1_names.contains(&"minecraft:entity.generic.death".to_owned()));
    assert!(!p1_names.contains(&"minecraft:entity.generic.hurt".to_owned()));
    assert!(p1_names.contains(&"minecraft:block.stone.place".to_owned()));
    assert!(p2_names.contains(&"minecraft:block.stone.place".to_owned()));
    assert!(p1_names.contains(&"minecraft:block.stone.break".to_owned()));
    assert!(
        !p2_names.contains(&"minecraft:block.stone.break".to_owned()),
        "other observers already receive LevelEvent 2001: {p2_names:?}"
    );
}

#[test]
fn dimension_sound_and_weather_plugins_have_zero_fixed_update_ambiguities() {
    use bevy_ecs::schedule::{IntoScheduleConfigs, LogLevel, ScheduleBuildSettings};
    use mcrs_minecraft_engine_tick::TickSet;
    use mcrs_minecraft_vanilla_sound::DimensionSoundPlugin;
    use mcrs_minecraft_vanilla_weather::DimensionWeatherPlugin;

    let mut dim = App::new();
    dim.edit_schedule(FixedUpdate, |schedule| {
        schedule.set_build_settings(ScheduleBuildSettings {
            ambiguity_detection: LogLevel::Error,
            ..ScheduleBuildSettings::default()
        });
    });
    dim.configure_sets(
        FixedUpdate,
        (
            TickSet::DomainInput,
            TickSet::ClientInput,
            TickSet::Simulate,
            TickSet::WorldWrite,
            TickSet::Project,
            TickSet::Output,
        )
            .chain(),
    );
    dim.add_message::<OutboundPlayerPacket>();
    dim.add_plugins((DimensionWeatherPlugin, DimensionSoundPlugin));
    dim.finish();
    dim.cleanup();
    dim.world_mut().run_schedule(FixedUpdate);
}

#[test]
fn mob_with_motion_state_emits_pig_hurt_death_and_attack_sounds_at_mob_position() {
    use mcrs_minecraft_engine_entity_motion_state::MotionState;
    use mcrs_minecraft_engine_mob::Mob;
    use mcrs_minecraft_entity::EntityTypeData;
    use mcrs_minecraft_entity_data_key::{
        damage_type_keys::PLAYER_ATTACK, registry_keys::DAMAGE_TYPE,
    };
    use mcrs_minecraft_entity_key::EntityUuid;
    use mcrs_minecraft_entity_tick::EntityState;
    use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
    use mcrs_minecraft_motion_state::Body;
    use mcrs_minecraft_protocol_field::entity::MobLooks;

    let mut dim = build_sound_dim();
    let pig_pos = DVec3::new(12.45, 90.0, 0.5);
    spawn_player(&mut dim, 1, DVec3::new(11.0, 90.0, 0.5));

    let body = Body {
        position: pig_pos,
        ..Body::default()
    };
    let state = EntityState::new(EntityUuid::from_u128(1), body, None);
    let pig = dim
        .world_mut()
        .spawn((
            Mob {
                kind: EntityTypeData::of(EntityType::Pig).unwrap(),
                uuid: 1,
                looks: MobLooks::default(),
                custom_name: None,
                tags: Vec::new(),
            },
            MotionState(state),
        ))
        .id();

    let attack_type = dim
        .world()
        .resource::<CurrentRegistries>()
        .id_of(DAMAGE_TYPE.location(), PLAYER_ATTACK.location())
        .map(u32::from)
        .unwrap();

    dim.world_mut().write_message(Damaged {
        target: pig,
        source: DamageSource::of(attack_type),
        report: HitReport {
            outcome: HitOutcome::Full,
            armor: 0.0,
            absorption: 0.0,
            health: 7.0,
            died: false,
        },
    });
    dim.world_mut().write_message(Damaged {
        target: pig,
        source: DamageSource::of(attack_type),
        report: HitReport {
            outcome: HitOutcome::Full,
            armor: 0.0,
            absorption: 0.0,
            health: 7.0,
            died: true,
        },
    });
    dim.world_mut().write_message(Died {
        target: pig,
        source: DamageSource::of(attack_type),
        position: pig_pos,
    });
    dim.world_mut().run_schedule(FixedUpdate);

    let sounds = decode_sounds(&mut dim);
    let names: Vec<String> = sounds
        .iter()
        .map(|(_, sound)| sound_event_name(&dim, &sound.sound))
        .collect();
    assert!(
        names.contains(&"minecraft:entity.pig.hurt".to_owned()),
        "pig hurt sound must reach player at y=90 via MotionState: {names:?}"
    );
    assert!(
        names.contains(&"minecraft:entity.pig.death".to_owned()),
        "pig death sound must reach player at y=90: {names:?}"
    );
    assert_eq!(
        names
            .iter()
            .filter(|name| name.as_str() == "minecraft:entity.player.attack.strong")
            .count(),
        2,
        "both non-lethal and lethal melee hits must emit player.attack.strong: {names:?}"
    );
    for (_, sound) in &sounds {
        assert!(
            sound.position().distance(pig_pos) < 0.25,
            "mob sound must be positioned at pig_pos, not origin: {:?}",
            sound.position()
        );
    }
}
