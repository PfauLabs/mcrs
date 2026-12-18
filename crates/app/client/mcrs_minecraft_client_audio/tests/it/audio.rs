use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use bevy::prelude::*;
use glam::{DVec3, Vec3};
use mcrs_minecraft_client_audio::{
    AmbientSlot, AudioEngine, AudioSink, ClientAudioPlugin, EVENT_LIGHTNING_THUNDER,
    EVENT_PLAYER_SPLASH, EVENT_PLAYER_SWIM, EVENT_UNDERWATER_ENTER, EVENT_UNDERWATER_EXIT,
    EVENT_UNDERWATER_LOOP, NoopAudioSink, PlaySoundRequest, PlayerAudioSnapshot,
    ReactiveAudioState, SoundCatalog, attenuation_distance, category_volume, distance_attenuation,
    effective_gain, sound_category_of, step_player_reactive_audio, stereo_panning,
};
use mcrs_minecraft_client_jar::LocalAssetIndex;
use mcrs_minecraft_client_local_player::SwingTrigger;
use mcrs_minecraft_client_options::{ClientOptions, SoundCategory, SoundVolumes};
use mcrs_minecraft_client_session::{JoinedGame, Player};
use mcrs_minecraft_dimension_environment::environment::WeatherLevel;
use mcrs_minecraft_engine_entity::Transform as PhysicsTransform;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_fog::CameraMedium;
use mcrs_minecraft_protocol::table::Row;
use mcrs_minecraft_protocol::{Encode, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundAddEntity, ClientboundLevelEvent, ClientboundSound, ClientboundSoundEntity,
};
use mcrs_minecraft_protocol_clientbound::sound::{SoundHolder, SoundSource};
use mcrs_minecraft_protocol_field::{ByteAngle, Hand, LpVec3};
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::{test_corpus, test_registries};
use mcrs_minecraft_render_frame::{ActiveCameraMedium, CameraWorldPosition};
use mcrs_minecraft_render_weather::Roofs;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_sound_key::registry_keys::SOUND_EVENT;
use mcrs_minecraft_volume::BoxVolume;
use mcrs_voxel::{BlockPos, BoundingBox};
use uuid::Uuid;

#[derive(Clone, Default)]
struct RecordedCalls {
    plays: Arc<Mutex<Vec<PlaySoundRequest>>>,
    ambients: Arc<Mutex<Vec<(AmbientSlot, Option<String>, f32)>>>,
}

struct SpySink {
    calls: RecordedCalls,
}

impl AudioSink for SpySink {
    fn play_sound(&mut self, request: PlaySoundRequest) {
        self.calls.plays.lock().expect("lock").push(request);
    }

    fn update_listener(&mut self, _position: DVec3, _forward: Vec3, _up: Vec3) {}

    fn set_ambient_loop(&mut self, slot: AmbientSlot, event: Option<&str>, gain: f32) {
        self.calls
            .ambients
            .lock()
            .expect("lock")
            .push((slot, event.map(str::to_owned), gain));
    }

    fn is_available(&self) -> bool {
        true
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mcrs_client_audio-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn write_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent dirs");
    }
    fs::write(path, bytes).expect("write file");
}

#[test]
fn sounds_json_resolves_weighted_variants_nested_events_and_cycle_guards() {
    let json = br#"{
        "block.stone.step": {
            "sounds": [
                "step/stone1",
                { "name": "step/stone2", "volume": 0.5, "pitch": 1.2, "weight": 3 }
            ]
        },
        "custom.nested": {
            "sounds": [
                { "name": "block.stone.step", "type": "event", "volume": 0.8, "pitch": 0.9 }
            ]
        },
        "custom.namespaced": {
            "sounds": [
                { "name": "modid:fx/boom", "attenuation_distance": 32, "stream": true }
            ]
        },
        "cycle.self": {
            "sounds": [
                { "name": "cycle.self", "type": "event" }
            ]
        },
        "cycle.a": {
            "sounds": [
                { "name": "cycle.b", "type": "event" }
            ]
        },
        "cycle.b": {
            "sounds": [
                { "name": "cycle.a", "type": "event" }
            ]
        },
        "zero.weight": {
            "sounds": [
                { "name": "step/stone1", "weight": 0 }
            ]
        }
    }"#;

    let catalog = SoundCatalog::parse(json);
    assert!(!catalog.is_empty());

    let mut stone1_hits = 0u32;
    let mut stone2_hits = 0u32;
    for seed in 0..200_i64 {
        let resolved = catalog
            .resolve("minecraft:block.stone.step", seed)
            .expect("resolves stone step");
        if resolved.asset_path == "minecraft/sounds/step/stone1.ogg" {
            stone1_hits += 1;
            assert!((resolved.volume - 1.0).abs() < 1e-6);
            assert!((resolved.pitch - 1.0).abs() < 1e-6);
        } else if resolved.asset_path == "minecraft/sounds/step/stone2.ogg" {
            stone2_hits += 1;
            assert!((resolved.volume - 0.5).abs() < 1e-6);
            assert!((resolved.pitch - 1.2).abs() < 1e-6);
        } else {
            panic!("unexpected asset path: {}", resolved.asset_path);
        }
    }
    assert!(stone1_hits > 10, "expected stone1 picks, got {stone1_hits}");
    assert!(
        stone2_hits > stone1_hits,
        "weight 3 variant should occur more often than weight 1 ({stone2_hits} vs {stone1_hits})"
    );

    let nested = catalog
        .resolve("custom.nested", 1)
        .expect("nested event resolves");
    assert!(
        nested.asset_path == "minecraft/sounds/step/stone1.ogg"
            || nested.asset_path == "minecraft/sounds/step/stone2.ogg"
    );
    if nested.asset_path.ends_with("stone1.ogg") {
        assert!((nested.volume - 0.8).abs() < 1e-6);
        assert!((nested.pitch - 0.9).abs() < 1e-6);
    } else {
        assert!((nested.volume - 0.4).abs() < 1e-6);
        assert!((nested.pitch - 1.08).abs() < 1e-5);
    }

    let namespaced = catalog
        .resolve("custom.namespaced", 0)
        .expect("namespaced sound resolves");
    assert_eq!(namespaced.asset_path, "modid/sounds/fx/boom.ogg");
    assert_eq!(namespaced.attenuation_distance, Some(32.0));
    assert!(namespaced.stream);

    assert!(catalog.resolve("cycle.self", 0).is_none());
    assert!(catalog.resolve("cycle.a", 0).is_none());
    assert!(catalog.resolve("zero.weight", 0).is_none());
    assert!(catalog.resolve("missing.event", 0).is_none());
}

#[test]
fn spatial_attenuation_and_category_volume_math_matches_vanilla_falloff() {
    assert!((attenuation_distance(0.25) - 16.0).abs() < 1e-9);
    assert!((attenuation_distance(1.0) - 16.0).abs() < 1e-9);
    assert!((attenuation_distance(2.0) - 32.0).abs() < 1e-9);
    assert!((attenuation_distance(10_000.0) - 160_000.0).abs() < 1e-6);

    assert!((distance_attenuation(0.0, 16.0) - 1.0).abs() < 1e-6);
    assert!((distance_attenuation(8.0, 16.0) - 0.5).abs() < 1e-6);
    assert!((distance_attenuation(16.0, 16.0) - 0.0).abs() < 1e-6);
    assert!((distance_attenuation(24.0, 16.0) - 0.0).abs() < 1e-6);

    let volumes = SoundVolumes {
        master: 0.8,
        blocks: 0.5,
        ..SoundVolumes::default()
    };
    assert!((category_volume(&volumes, SoundCategory::Master) - 0.8).abs() < 1e-6);
    assert!((category_volume(&volumes, SoundCategory::Blocks) - 0.4).abs() < 1e-6);
    assert_eq!(
        sound_category_of(SoundSource::Weather),
        SoundCategory::Weather
    );
    assert_eq!(
        sound_category_of(SoundSource::Blocks),
        SoundCategory::Blocks
    );
    assert_eq!(sound_category_of(SoundSource::Voice), SoundCategory::Master);

    let cat_gain = category_volume(&volumes, SoundCategory::Blocks);
    let gain = effective_gain(0.5, cat_gain, 8.0, None, true);
    assert!((gain - 0.1).abs() < 1e-6);

    let thunder_gain = effective_gain(10_000.0, 1.0, 80_000.0, None, true);
    assert!((thunder_gain - 0.5).abs() < 1e-5);

    let ranged_gain = effective_gain(1.0, 1.0, 16.0, Some(32.0), true);
    assert!((ranged_gain - 0.5).abs() < 1e-6);

    let pan_right = stereo_panning(DVec3::ZERO, Vec3::NEG_Z, Vec3::Y, DVec3::new(5.0, 0.0, 0.0));
    let pan_left = stereo_panning(
        DVec3::ZERO,
        Vec3::NEG_Z,
        Vec3::Y,
        DVec3::new(-5.0, 0.0, 0.0),
    );
    let pan_center = stereo_panning(
        DVec3::ZERO,
        Vec3::NEG_Z,
        Vec3::Y,
        DVec3::new(0.0, 0.0, -5.0),
    );
    assert!((pan_right - 1.0).abs() < 1e-6);
    assert!((pan_left + 1.0).abs() < 1e-6);
    assert!(pan_center.abs() < 1e-6);
}

#[test]
fn audio_engine_runs_silently_without_output_device_and_at_zero_master_volume() {
    let mut noop = NoopAudioSink;
    assert!(!noop.is_available());
    noop.update_listener(DVec3::ZERO, Vec3::NEG_Z, Vec3::Y);
    noop.set_ambient_loop(AmbientSlot::Rain, Some("minecraft:weather.rain"), 0.5);
    noop.play_sound(PlaySoundRequest {
        event: "minecraft:block.stone.break".to_owned(),
        category: SoundCategory::Blocks,
        position: Some(DVec3::ZERO),
        volume: 1.0,
        pitch: 1.0,
        fixed_range: None,
        seed: 1,
    });

    #[cfg(not(target_family = "wasm"))]
    {
        let mut headless = mcrs_minecraft_client_audio::KiraAudioSink::headless(None);
        assert!(!headless.is_available());
        headless.update_listener(DVec3::ZERO, Vec3::NEG_Z, Vec3::Y);
        headless.set_ambient_loop(
            AmbientSlot::Underwater,
            Some("minecraft:ambient.underwater.loop"),
            0.6,
        );
        headless.play_sound(PlaySoundRequest {
            event: "minecraft:block.stone.step".to_owned(),
            category: SoundCategory::Players,
            position: Some(DVec3::ZERO),
            volume: 0.5,
            pitch: 1.0,
            fixed_range: None,
            seed: 42,
        });
        headless.poll();
    }

    let calls = RecordedCalls::default();
    let mut app = App::new();
    let mut options = ClientOptions::default();
    options.sound_volumes.master = 0.0;
    app.insert_resource(options)
        .insert_resource(AudioEngine::with_sink(SpySink {
            calls: calls.clone(),
        }))
        .insert_resource(WeatherLevel {
            rain: 1.0,
            thunder: 0.0,
        })
        .insert_resource(Roofs::default())
        .insert_resource(CameraWorldPosition(DVec3::new(0.0, 64.0, 0.0)))
        .insert_resource(ActiveCameraMedium(CameraMedium::Air))
        .add_message::<SwingTrigger>()
        .add_plugins(ClientAudioPlugin);

    app.world_mut()
        .write_message(SwingTrigger { hand: Hand::Main });
    app.update();
    assert!(
        calls.plays.lock().expect("lock").is_empty(),
        "zero master volume must skip playback"
    );

    app.world_mut()
        .resource_mut::<ClientOptions>()
        .sound_volumes
        .master = 1.0;
    app.world_mut()
        .write_message(SwingTrigger { hand: Hand::Main });
    app.update();
    assert_eq!(calls.plays.lock().expect("lock").len(), 1);
    assert!(
        calls
            .ambients
            .lock()
            .expect("lock")
            .iter()
            .any(|(slot, event, gain)| *slot == AmbientSlot::Rain
                && event.as_deref() == Some("minecraft:weather.rain")
                && *gain > 0.0)
    );
}

#[test]
fn client_audio_handles_missing_asset_index_and_corrupt_ogg_without_panicking() {
    assert!(SoundCatalog::from_asset_index(None).is_empty());
    assert!(SoundCatalog::parse(b"{ corrupt json").is_empty());

    let root = scratch("corrupt_ogg");
    let sounds_hash = "1111111111111111111111111111111111111111";
    let corrupt_ogg_hash = "2222222222222222222222222222222222222222";
    let missing_ogg_hash = "3333333333333333333333333333333333333333";
    let index_json = format!(
        concat!(
            "{{\"objects\":{{",
            "\"minecraft/sounds.json\":{{\"hash\":\"{sounds_hash}\",\"size\":64}},",
            "\"minecraft/sounds/bad/clip.ogg\":{{\"hash\":\"{corrupt_ogg_hash}\",\"size\":12}},",
            "\"minecraft/sounds/missing/clip.ogg\":{{\"hash\":\"{missing_ogg_hash}\",\"size\":12}}",
            "}}}}"
        ),
        sounds_hash = sounds_hash,
        corrupt_ogg_hash = corrupt_ogg_hash,
        missing_ogg_hash = missing_ogg_hash,
    );
    write_file(&root.join("indexes/36.json"), index_json.as_bytes());
    write_file(
        &root.join(format!("objects/{}/{sounds_hash}", &sounds_hash[..2])),
        br#"{"test.corrupt":{"sounds":["bad/clip"]},"test.missing":{"sounds":["missing/clip"]}}"#,
    );
    write_file(
        &root.join(format!(
            "objects/{}/{corrupt_ogg_hash}",
            &corrupt_ogg_hash[..2]
        )),
        b"not valid ogg vorbis bytes",
    );

    let index = LocalAssetIndex::from_root(&root, "36.json").expect("valid synthetic index");
    let catalog = SoundCatalog::from_asset_index(Some(&index));
    assert_eq!(
        catalog
            .resolve("minecraft:test.corrupt", 0)
            .expect("resolves")
            .asset_path,
        "minecraft/sounds/bad/clip.ogg"
    );

    #[cfg(not(target_family = "wasm"))]
    {
        let raw = index
            .read_object("minecraft/sounds/bad/clip.ogg")
            .expect("corrupt bytes present");
        assert!(mcrs_minecraft_client_audio::decode_ogg_bytes(&raw).is_none());

        let mut sink = mcrs_minecraft_client_audio::KiraAudioSink::headless(Some(index));
        sink.play_sound(PlaySoundRequest {
            event: "minecraft:test.corrupt".to_owned(),
            category: SoundCategory::Blocks,
            position: Some(DVec3::ZERO),
            volume: 1.0,
            pitch: 1.0,
            fixed_range: None,
            seed: 0,
        });
        sink.play_sound(PlaySoundRequest {
            event: "minecraft:test.missing".to_owned(),
            category: SoundCategory::Blocks,
            position: Some(DVec3::ZERO),
            volume: 1.0,
            pitch: 1.0,
            fixed_range: None,
            seed: 0,
        });
        sink.poll();
    }

    let _ = fs::remove_dir_all(&root);
}

fn received<P: Encode + Row>(entity: Entity, packet: &P) -> Received<P> {
    let mut bytes = Vec::new();
    packet.encode(&mut bytes).expect("encode packet");
    Received::new(entity, bytes.into())
}

fn trigger_sample_packets(
    app: &mut App,
    connection: Entity,
    thunder_id: u16,
    stone_state: mcrs_voxel::BlockStateId,
) {
    let sound_pkt = ClientboundSound {
        sound: SoundHolder::Registry(thunder_id),
        source: SoundSource::Weather,
        x: 80,
        y: 512,
        z: -80,
        volume: 10_000.0,
        pitch: 0.9,
        seed: 7,
    };
    app.world_mut().trigger(received(connection, &sound_pkt));

    let entity_pkt = ClientboundSoundEntity {
        sound: SoundHolder::Direct {
            location: ResourceLocationBuf::read("minecraft:entity.player.hurt").expect("rl"),
            fixed_range: None,
        },
        source: SoundSource::Players,
        entity_id: VarInt(55),
        volume: 1.0,
        pitch: 1.0,
        seed: 8,
    };
    app.world_mut().trigger(received(connection, &entity_pkt));

    let break_pkt = ClientboundLevelEvent {
        effect: 2001,
        pos: BlockPos::new(1, 64, 2),
        effect_data: i32::from(stone_state.number()),
        global: false,
    };
    app.world_mut().trigger(received(connection, &break_pkt));

    let bolt_pkt = ClientboundAddEntity {
        id: VarInt(999),
        uuid: Uuid::nil(),
        kind: EntityType::LightningBolt,
        pos: DVec3::new(10.0, 64.0, 10.0),
        movement: LpVec3(DVec3::ZERO),
        pitch: ByteAngle(0),
        yaw: ByteAngle(0),
        head_yaw: ByteAngle(0),
        data: VarInt(0),
    };
    app.world_mut().trigger(received(connection, &bolt_pkt));
}

#[test]
fn client_audio_routes_sound_packets_level_events_and_reactive_player_audio() {
    let calls = RecordedCalls::default();
    let mut app = App::new();
    let registries = CurrentRegistries::new(test_registries().clone());
    let blocks = test_corpus().0.clone();
    let stone_state = blocks
        .default_state("minecraft:stone")
        .expect("stone default state");
    let thunder_id = registries
        .id_of(
            SOUND_EVENT.location(),
            mcrs_minecraft_resource::rl!("minecraft:entity.lightning_bolt.thunder"),
        )
        .expect("thunder sound id");

    app.insert_resource(ClientOptions::default())
        .insert_resource(registries)
        .insert_resource(blocks)
        .insert_resource(AudioEngine::with_sink(SpySink {
            calls: calls.clone(),
        }))
        .insert_resource(WeatherLevel {
            rain: 0.0,
            thunder: 0.0,
        })
        .insert_resource(Roofs::default())
        .insert_resource(CameraWorldPosition(DVec3::ZERO))
        .insert_resource(ActiveCameraMedium(CameraMedium::Air))
        .add_plugins(ClientAudioPlugin);

    let connection = app
        .world_mut()
        .spawn(JoinedGame {
            player_id: 55,
            dimensions: Vec::new(),
        })
        .id();
    app.world_mut().spawn((
        Player,
        PhysicsTransform {
            translation: DVec3::new(3.0, 64.0, 4.0),
            ..PhysicsTransform::default()
        },
    ));

    trigger_sample_packets(&mut app, connection, thunder_id, stone_state);
    app.update();
    app.update();

    app.world_mut()
        .insert_resource(ActiveCameraMedium(CameraMedium::Water));
    app.update();
    app.world_mut()
        .insert_resource(ActiveCameraMedium(CameraMedium::Air));
    app.update();

    let played: Vec<String> = calls
        .plays
        .lock()
        .expect("lock")
        .iter()
        .map(|req| req.event.clone())
        .collect();
    assert!(played.contains(&EVENT_LIGHTNING_THUNDER.to_owned()));
    assert!(played.contains(&"minecraft:entity.player.hurt".to_owned()));
    assert!(played.contains(&"minecraft:block.stone.break".to_owned()));
    assert!(played.contains(&EVENT_UNDERWATER_ENTER.to_owned()));
    assert!(played.contains(&EVENT_UNDERWATER_EXIT.to_owned()));
    assert!(
        calls
            .ambients
            .lock()
            .expect("lock")
            .iter()
            .any(|(slot, event, gain)| *slot == AmbientSlot::Underwater
                && event.as_deref() == Some(EVENT_UNDERWATER_LOOP)
                && *gain > 0.0)
    );

    assert_footsteps_splash_and_swim(stone_state);
}

fn assert_footsteps_splash_and_swim(stone_state: mcrs_voxel::BlockStateId) {
    let step_calls = RecordedCalls::default();
    let mut engine = AudioEngine::with_sink(SpySink {
        calls: step_calls.clone(),
    });
    let mut reactive = ReactiveAudioState::default();
    let blocks = test_corpus().0.clone();
    let regs = CurrentRegistries::new(test_registries().clone());
    let flat = BoxVolume::filled(
        BoundingBox::from_corners(BlockPos::new(-4, 60, -4), BlockPos::new(4, 66, 4)),
        stone_state,
    )
    .expect("box volume");

    let start = PlayerAudioSnapshot {
        position: DVec3::new(0.0, 64.0, 0.0),
        velocity: DVec3::ZERO,
        on_ground: true,
        in_water: false,
        crouching: false,
        support: Some(BlockPos::new(0, 63, 0)),
    };
    step_player_reactive_audio(
        &mut reactive,
        &start,
        Some(&blocks),
        Some(&regs),
        Some(&flat),
        &mut engine,
    );
    let walked = PlayerAudioSnapshot {
        position: DVec3::new(2.0, 64.0, 0.0),
        ..start
    };
    step_player_reactive_audio(
        &mut reactive,
        &walked,
        Some(&blocks),
        Some(&regs),
        Some(&flat),
        &mut engine,
    );
    let splashed = PlayerAudioSnapshot {
        position: DVec3::new(2.0, 63.0, 0.0),
        velocity: DVec3::new(0.0, -0.3, 0.0),
        on_ground: false,
        in_water: true,
        crouching: false,
        support: None,
    };
    step_player_reactive_audio(
        &mut reactive,
        &splashed,
        Some(&blocks),
        Some(&regs),
        Some(&flat),
        &mut engine,
    );
    let swam = PlayerAudioSnapshot {
        position: DVec3::new(5.0, 63.0, 0.0),
        ..splashed
    };
    step_player_reactive_audio(
        &mut reactive,
        &swam,
        Some(&blocks),
        Some(&regs),
        Some(&flat),
        &mut engine,
    );

    let reactive_events: Vec<String> = step_calls
        .plays
        .lock()
        .expect("lock")
        .iter()
        .map(|req| req.event.clone())
        .collect();
    assert!(reactive_events.contains(&"minecraft:block.stone.step".to_owned()));
    assert!(reactive_events.contains(&EVENT_PLAYER_SPLASH.to_owned()));
    assert!(reactive_events.contains(&EVENT_PLAYER_SWIM.to_owned()));
}

#[test]
fn rain_ambient_audio_gates_on_sky_light_and_biome_precipitation() {
    use mcrs_minecraft_chunk::PalettedContainer;
    use mcrs_minecraft_client_column::{Column, Section};
    use mcrs_minecraft_client_column_cache::ColumnStore;
    use mcrs_minecraft_render_weather::{BiomeClimate, BiomeClimateTable};
    use mcrs_voxel::ColumnPos;

    let climates = BiomeClimateTable::from_entries(vec![
        BiomeClimate {
            has_precipitation: true,
            base_temperature: 0.8,
        },
        BiomeClimate {
            has_precipitation: false,
            base_temperature: 2.0,
        },
        BiomeClimate {
            has_precipitation: true,
            base_temperature: 0.0,
        },
    ]);

    let run_case = |sky_light: bool, biome_id: u8| -> Option<String> {
        let calls = RecordedCalls::default();
        let mut section = Section::air();
        section.biomes = PalettedContainer::Homogeneous(biome_id);
        let mut columns = ColumnStore::default();
        columns.enter(mcrs_minecraft_volume::ColumnLayout::new(0, 1).expect("layout"));
        columns.insert(ColumnPos::new(0, 0), Column::unlit(0, vec![Some(section)]));
        let mut roofs = Roofs::default();
        roofs.set_sky_light(sky_light);

        let mut app = App::new();
        app.insert_resource(ClientOptions::default())
            .insert_resource(AudioEngine::with_sink(SpySink {
                calls: calls.clone(),
            }))
            .insert_resource(WeatherLevel {
                rain: 1.0,
                thunder: 0.0,
            })
            .insert_resource(columns)
            .insert_resource(roofs)
            .insert_resource(climates.clone())
            .insert_resource(CameraWorldPosition(DVec3::new(2.0, 8.0, 2.0)))
            .insert_resource(ActiveCameraMedium(CameraMedium::Air))
            .add_plugins(ClientAudioPlugin);
        app.update();

        calls
            .ambients
            .lock()
            .expect("lock")
            .iter()
            .rev()
            .find(|(slot, _, _)| *slot == AmbientSlot::Rain)
            .and_then(|(_, event, gain)| (*gain > 0.0).then(|| event.clone()).flatten())
    };

    assert_eq!(run_case(true, 0).as_deref(), Some("minecraft:weather.rain"));
    assert_eq!(run_case(false, 0), None);
    assert_eq!(run_case(true, 1), None);
    assert_eq!(run_case(true, 2), None);
}
