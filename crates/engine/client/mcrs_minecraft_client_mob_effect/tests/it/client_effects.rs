use bevy_app::{App, FixedUpdate};
use bevy_ecs::entity::Entity;
use mcrs_minecraft_client_mob_effect::ClientMobEffectPlugin;
use mcrs_minecraft_client_session::{JoinedGame, LocalPlayer, LocalPlayerSpawned, PlayerSpawn};
use mcrs_minecraft_client_session_fixtures::{OWN_PLAYER, receive};
use mcrs_minecraft_mob_effect::{ActiveEffects, DarknessBlend, EffectDuration};
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_numeric::Ticked;
use mcrs_minecraft_protocol::{ConnectionState, Packet};
use mcrs_minecraft_protocol_clientbound::KeptPlayerData;
use mcrs_minecraft_protocol_clientbound::MobEffectFlags;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundRemoveMobEffect, ClientboundUpdateMobEffect,
};
use mcrs_minecraft_wire::{Encode, VarInt};

const TOLERANCE: f32 = 1e-4;

struct Client {
    app: App,
    connection: Entity,
    player: Entity,
}

#[derive(Clone, Copy)]
enum Blend {
    FadeIn,
    Settled,
}

impl Client {
    fn new() -> Self {
        let mut app = App::new();
        app.add_plugins(ClientMobEffectPlugin);
        let connection = app
            .world_mut()
            .spawn((
                ConnectionState::Game,
                JoinedGame {
                    player_id: OWN_PLAYER,
                    dimensions: Vec::new(),
                },
            ))
            .id();
        let player = app.world_mut().spawn(LocalPlayer).id();
        Self {
            app,
            connection,
            player,
        }
    }

    fn deliver<P: Packet + Encode>(&mut self, packet: P) {
        receive(&mut self.app, self.connection, &packet).unwrap();
    }

    fn update(&mut self, entity_id: i32, effect: MobEffect, duration: i32, blend: Blend) {
        self.deliver(ClientboundUpdateMobEffect {
            entity_id: VarInt(entity_id),
            effect,
            amplifier: VarInt(0),
            duration: VarInt(duration),
            flags: MobEffectFlags::new()
                .with_visible(true)
                .with_icon(true)
                .with_blend(matches!(blend, Blend::FadeIn)),
        });
    }

    fn remove(&mut self, effect: MobEffect) {
        self.deliver(ClientboundRemoveMobEffect {
            entity_id: VarInt(OWN_PLAYER),
            effect,
        });
    }

    fn respawn(&mut self) {
        let entity = self.player;
        self.app.world_mut().trigger(LocalPlayerSpawned {
            entity,
            spawn: PlayerSpawn::Respawn(KeptPlayerData::new().with_attribute_modifiers(true)),
        });
        self.app.world_mut().flush();
    }

    fn tick(&mut self, ticks: u32) {
        for _ in 0..ticks {
            self.app.world_mut().run_schedule(FixedUpdate);
        }
    }

    fn duration(&self, effect: MobEffect) -> Option<EffectDuration> {
        let effects = self.app.world().get::<ActiveEffects>(self.player)?;
        effects.get(effect).map(|effect| effect.level.duration)
    }

    fn blend(&self) -> Option<DarknessBlend> {
        self.app.world().get::<DarknessBlend>(self.player).copied()
    }

    fn darkness(&self) -> Option<(EffectDuration, f32)> {
        Some((self.duration(MobEffect::Darkness)?, self.blend()?.0.current))
    }
}

fn assert_darkness(
    case: &str,
    actual: Option<(EffectDuration, f32)>,
    expected: Option<(u32, f32)>,
) {
    match (actual, expected) {
        (None, None) => {}
        (Some((duration, f)), Some((ticks, expected_f))) => {
            assert_eq!(duration, EffectDuration::Ticks(ticks), "{case}: d");
            assert!(
                (f - expected_f).abs() <= TOLERANCE,
                "{case}: f is {f}, the specification states {expected_f}"
            );
        }
        _ => panic!("{case}: held darkness {actual:?}, the specification states {expected:?}"),
    }
}

#[test]
fn packets_and_ticks_give_the_held_darkness() {
    let mut client = Client::new();
    client.update(OWN_PLAYER, MobEffect::Darkness, 200, Blend::FadeIn);
    assert_darkness("CEFX-TEST-001 step 1", client.darkness(), Some((200, 0.0)));
    assert_eq!(client.blend().map(|blend| blend.0.previous), Some(0.0));
    client.tick(11);
    assert_darkness("CEFX-TEST-001 step 2", client.darkness(), Some((189, 0.5)));
    client.update(OWN_PLAYER, MobEffect::Darkness, 260, Blend::Settled);
    assert_darkness("CEFX-TEST-001 step 3", client.darkness(), Some((260, 0.5)));
    client.tick(11);
    assert_darkness("CEFX-TEST-001 step 4", client.darkness(), Some((249, 1.0)));
    client.remove(MobEffect::Darkness);
    assert_darkness("CEFX-TEST-001 step 5", client.darkness(), None);
    assert!(
        client.blend().is_none(),
        "CEFX-STO-002 drops the blend state"
    );
    client.update(OWN_PLAYER, MobEffect::Darkness, 100, Blend::Settled);
    assert_darkness("CEFX-TEST-001 step 6", client.darkness(), Some((100, 1.0)));
    assert_eq!(client.blend().map(|blend| blend.0.previous), Some(1.0));
    client.respawn();
    assert_darkness("CEFX-TEST-001 step 7", client.darkness(), None);
    assert!(
        client
            .app
            .world()
            .get::<ActiveEffects>(client.player)
            .is_none()
    );

    client.update(OWN_PLAYER + 1, MobEffect::Darkness, 100, Blend::FadeIn);
    assert!(
        client
            .app
            .world()
            .get::<ActiveEffects>(client.player)
            .is_none(),
        "CEFX-TEST-001 an entity id that the client does not hold"
    );
}

#[test]
fn the_client_duration_stops_at_zero_and_keeps_the_effect() {
    let mut client = Client::new();
    client.update(OWN_PLAYER, MobEffect::Speed, 5, Blend::FadeIn);
    client.update(OWN_PLAYER, MobEffect::Haste, -1, Blend::FadeIn);
    for (case, ticks) in [("CEFX-TEST-002 after 5", 5), ("CEFX-TEST-002 after 15", 10)] {
        client.tick(ticks);
        assert_eq!(
            (
                client.duration(MobEffect::Speed),
                client.duration(MobEffect::Haste)
            ),
            (
                Some(EffectDuration::Ticks(0)),
                Some(EffectDuration::Infinite)
            ),
            "{case}"
        );
    }
}

#[test]
fn the_darkness_blend_fades_in_and_out() {
    let mut client = Client::new();
    client.update(OWN_PLAYER, MobEffect::Darkness, 100, Blend::FadeIn);
    client.tick(1);
    let blend = client.blend().unwrap();
    assert!(
        (blend.0.current - 0.045455).abs() <= TOLERANCE,
        "CEFX-TEST-003 1 tick"
    );
    assert!(
        (blend.0.at(0.5) - 0.022727).abs() <= TOLERANCE,
        "CEFX-TEST-003 pt=0.5"
    );
    client.tick(10);
    assert_darkness("CEFX-TEST-003 11 ticks", client.darkness(), Some((89, 0.5)));
    client.tick(11);
    assert_darkness("CEFX-TEST-003 22 ticks", client.darkness(), Some((78, 1.0)));
    client.tick(56);
    assert_darkness(
        "CEFX-TEST-003 d=22",
        client.darkness(),
        Some((22, 0.954545)),
    );
    client.tick(21);
    assert_eq!(
        client.darkness(),
        Some((EffectDuration::Ticks(1), 0.0)),
        "CEFX-TEST-003 d=1"
    );

    let mut late = Client::new();
    late.update(OWN_PLAYER, MobEffect::Darkness, 22, Blend::Settled);
    assert_eq!(
        late.blend(),
        Some(DarknessBlend(Ticked::new(0.0))),
        "CEFX-TEST-003 a packet with the duration 22"
    );
}
