use bevy_ecs::component::Component;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::query::With;
use bevy_ecs::system::Query;
use glam::DVec3;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, PacketTarget, to_target};
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_player_state::ClientOnGround;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_particle::ParticleOptions;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundLevelParticles, ParticleRandomization,
};
use mcrs_minecraft_registries::Wire;
use mcrs_minecraft_trig::{Sine, radians_from_degrees};
use smallvec::SmallVec;

use crate::attack_knockback::AttackKnockback;

const PARTICLE_VIEW_DISTANCE_SQ: f64 = 32.0 * 32.0;
const CRIT_PARTICLE_COUNT: i32 = 12;
const DAMAGE_INDICATOR_THRESHOLD: f32 = 2.0;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerFallState {
    pub last_y: Option<f64>,
    pub distance: f64,
}

pub(crate) fn track_player_fall(
    mut players: Query<(&Transform, Option<&ClientOnGround>, &mut PlayerFallState), With<Player>>,
) {
    for (transform, on_ground, mut fall) in &mut players {
        let y = transform.translation.y;
        if on_ground.is_some_and(|ground| ground.0) {
            fall.distance = 0.0;
        } else if let Some(prev) = fall.last_y {
            if y < prev {
                fall.distance += prev - y;
            } else if y > prev {
                fall.distance = 0.0;
            }
        }
        fall.last_y = Some(y);
    }
}

#[must_use]
pub(crate) fn crit_particles(pos: DVec3) -> ClientboundLevelParticles {
    ClientboundLevelParticles {
        particle: ParticleOptions::<Wire>::Crit,
        override_limiter: false,
        always_show: false,
        pos,
        dist: [0.3, 0.3, 0.3],
        max_speed: [0.25, 0.25, 0.25],
        count: VarInt(CRIT_PARTICLE_COUNT),
        randomization: ParticleRandomization::Default,
    }
}

#[must_use]
pub(crate) fn damage_indicator_particles(
    pos: DVec3,
    health_lost: f32,
) -> Option<ClientboundLevelParticles> {
    if health_lost <= DAMAGE_INDICATOR_THRESHOLD || !health_lost.is_finite() {
        return None;
    }
    let count = (f64::from(health_lost) * 0.5).trunc() as i32;
    if count <= 0 {
        return None;
    }
    Some(ClientboundLevelParticles {
        particle: ParticleOptions::<Wire>::DamageIndicator,
        override_limiter: false,
        always_show: false,
        pos,
        dist: [0.1, 0.0, 0.1],
        max_speed: [0.2, 0.2, 0.2],
        count: VarInt(count),
        randomization: ParticleRandomization::Default,
    })
}

#[must_use]
pub(crate) fn sweep_particles(
    attacker_pos: DVec3,
    attacker_height: f64,
    yaw: f32,
) -> ClientboundLevelParticles {
    let radians = radians_from_degrees(yaw);
    let dx = -f64::from(Sine::Nearest.sin(radians));
    let dz = f64::from(Sine::Nearest.cos(radians));
    ClientboundLevelParticles {
        particle: ParticleOptions::<Wire>::SweepAttack,
        override_limiter: false,
        always_show: false,
        pos: DVec3::new(
            attacker_pos.x + dx,
            attacker_pos.y + attacker_height * 0.5,
            attacker_pos.z + dz,
        ),
        dist: [dx as f32, 0.0, dz as f32],
        max_speed: [0.0, 0.0, 0.0],
        count: VarInt(0),
        randomization: ParticleRandomization::Default,
    }
}

fn broadcast_particles(
    packet: ClientboundLevelParticles,
    viewers: &[(PlayerSession, DVec3)],
    packets: &mut MessageWriter<OutboundPlayerPacket>,
) {
    let recipients: SmallVec<[PlayerSession; 8]> = viewers
        .iter()
        .filter(|(_, pos)| pos.distance_squared(packet.pos) <= PARTICLE_VIEW_DISTANCE_SQ)
        .map(|(session, _)| *session)
        .collect();
    if !recipients.is_empty() {
        packets.write(to_target(
            PacketTarget::PlayerSet(recipients),
            PacketPayload::LevelParticles(packet),
        ));
    }
}

pub(crate) fn emit_attack_particles(
    attack: &AttackKnockback,
    health_lost: f32,
    viewers: &[(PlayerSession, DVec3)],
    packets: &mut MessageWriter<OutboundPlayerPacket>,
) {
    if attack.critical {
        broadcast_particles(crit_particles(attack.target_midpoint), viewers, packets);
    }
    if let Some(indicator) = damage_indicator_particles(attack.target_midpoint, health_lost) {
        broadcast_particles(indicator, viewers, packets);
    }
    if attack.sweep {
        broadcast_particles(
            sweep_particles(attack.position, attack.attacker_height, attack.yaw),
            viewers,
            packets,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_app::{App, FixedUpdate, Last};
    use bevy_ecs::entity::Entity;
    use bevy_ecs::message::MessageReader;
    use bevy_ecs::resource::Resource;
    use bevy_ecs::system::ResMut;
    use bytes::Bytes;
    use mcrs_minecraft_attack_cooldown::AttackCounter;
    use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
    use mcrs_minecraft_damage::{Defence, HitRecord, Vitals};
    use mcrs_minecraft_engine_damage::DamagePlugin;
    use mcrs_minecraft_engine_entity::Velocity;
    use mcrs_minecraft_engine_entity_motion_replication::{
        EntityMotionReplicationPlugin, NetworkIds,
    };
    use mcrs_minecraft_engine_entity_motion_state::Movers;
    use mcrs_minecraft_engine_packet_events::Received;
    use mcrs_minecraft_engine_player_state::{PlayerSprinting, player_network_id};
    use mcrs_minecraft_engine_session::Owner;
    use mcrs_minecraft_engine_tick::BirthClock;
    use mcrs_minecraft_entity::EntityTypeData;
    use mcrs_minecraft_entity_attribute::{AttributeInstances, InstanceEdit};
    use mcrs_minecraft_entity_data_key::{
        damage_type_keys::PLAYER_ATTACK, registry_keys::DAMAGE_TYPE,
    };
    use mcrs_minecraft_entity_key::EntityUuid;
    use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
    use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
    use mcrs_minecraft_pose::Pose;
    use mcrs_minecraft_protocol::Encode;
    use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundAttack;
    use mcrs_minecraft_registries::{
        Coverage, CurrentRegistries, Declaration, Entry, Registries, RegistriesBuilder,
        RegistryInput,
    };

    use crate::PlayerAttackPlugin;

    struct EmptyInput;

    impl<'s> RegistryInput<'s> for EmptyInput {
        const COVERAGE: Coverage = Coverage::Full;

        fn entries(&mut self, _declaration: &Declaration) -> Vec<Entry<'s>> {
            Vec::new()
        }
    }

    fn damage_registries() -> Registries {
        let decl = Declaration::fixed(
            DAMAGE_TYPE.location().to_buf(),
            vec![PLAYER_ATTACK.location().to_buf()],
        );
        RegistriesBuilder::new(vec![decl])
            .unwrap()
            .build(EmptyInput)
            .unwrap()
            .0
    }

    #[derive(Resource, Default)]
    struct Captured(Vec<OutboundPlayerPacket>);

    fn capture(mut reader: MessageReader<OutboundPlayerPacket>, mut out: ResMut<Captured>) {
        out.0.extend(reader.read().cloned());
    }

    fn player_attributes(attack_damage: f64, sweeping_ratio: f64) -> AttributeInstances {
        let mut instances = AttributeInstances::new(
            EntityTypeData::of(EntityType::Player)
                .unwrap()
                .attribute_bases()
                .unwrap(),
        );
        let _ = instances.apply(
            Attribute::AttackDamage,
            &InstanceEdit::SetBase(attack_damage),
        );
        let _ = instances.apply(
            Attribute::SweepingDamageRatio,
            &InstanceEdit::SetBase(sweeping_ratio),
        );
        instances
    }

    fn encode_attack(entity_id: i32) -> Bytes {
        let mut bytes = Vec::new();
        ServerboundAttack {
            entity_id: VarInt(entity_id),
        }
        .encode(&mut bytes)
        .unwrap();
        Bytes::from(bytes)
    }

    fn particles_for(
        captured: &[OutboundPlayerPacket],
        session: PlayerSession,
    ) -> Vec<ClientboundLevelParticles> {
        captured
            .iter()
            .filter_map(|packet| {
                let delivered = match &packet.target {
                    PacketTarget::SinglePlayer(target) => *target == session,
                    PacketTarget::PlayerSet(targets) => targets.contains(&session),
                    PacketTarget::AllPlayers => true,
                    PacketTarget::AllInDim(_) => false,
                };
                if !delivered {
                    return None;
                }
                match &packet.data {
                    PacketPayload::LevelParticles(particles) => Some(particles.clone()),
                    _ => None,
                }
            })
            .collect()
    }

    fn setup_arena(
        attack_damage: f64,
        sweeping_ratio: f64,
        on_ground: bool,
        velocity_y: f64,
    ) -> (App, Entity, Entity, PlayerSession, PlayerSession) {
        let mut app = App::new();
        app.insert_resource(CurrentRegistries::new(damage_registries()))
            .insert_resource(BirthClock(100))
            .init_resource::<Captured>()
            .init_resource::<Movers>()
            .init_resource::<NetworkIds>()
            .add_plugins((
                EntityMotionReplicationPlugin,
                DamagePlugin,
                PlayerAttackPlugin,
            ))
            .add_systems(Last, capture);

        let attacker_session = PlayerSession(1);
        let target_session = PlayerSession(2);
        let far_session = PlayerSession(3);

        let attacker = app
            .world_mut()
            .spawn((
                Player,
                EntityUuid::from_u128(1),
                Owner(attacker_session),
                PlayerGameMode(GameMode::Survival),
                player_attributes(attack_damage, sweeping_ratio),
                AttackCounter { reset_at: 0 },
                Transform::from_translation(DVec3::new(0.0, 65.5, 0.0)),
                Pose::Standing,
                PlayerSprinting(false),
                ClientOnGround(on_ground),
                Velocity(DVec3::new(0.0, velocity_y, 0.0)),
                Vitals::new(20.0),
            ))
            .id();

        let target = app
            .world_mut()
            .spawn((
                Player,
                EntityUuid::from_u128(2),
                Owner(target_session),
                PlayerGameMode(GameMode::Survival),
                player_attributes(1.0, 0.0),
                Transform::from_translation(DVec3::new(0.0, 64.0, 2.0)),
                Pose::Standing,
                PlayerSprinting(false),
                ClientOnGround(true),
                Vitals::new(20.0),
                Defence::default(),
                HitRecord::default(),
            ))
            .id();

        app.world_mut().spawn((
            Player,
            EntityUuid::from_u128(3),
            Owner(far_session),
            PlayerGameMode(GameMode::Survival),
            player_attributes(1.0, 0.0),
            Transform::from_translation(DVec3::new(100.0, 64.0, 0.0)),
            Pose::Standing,
            PlayerSprinting(false),
            ClientOnGround(true),
            Vitals::new(20.0),
        ));

        app.world_mut().run_schedule(FixedUpdate);
        app.world_mut().resource_mut::<BirthClock>().0 = 120;
        (app, attacker, target, target_session, far_session)
    }

    #[test]
    fn player_attack_emits_crit_and_damage_indicator_particles() {
        let (mut app, attacker, target, target_session, far_session) =
            setup_arena(6.0, 0.0, false, -0.35);
        let target_id = player_network_id(target_session);
        app.world_mut().trigger(Received::<ServerboundAttack>::new(
            attacker,
            encode_attack(target_id),
        ));
        app.world_mut().run_schedule(FixedUpdate);
        app.world_mut().run_schedule(Last);

        let health_after = app.world().get::<Vitals>(target).unwrap().health;
        assert!((health_after - 11.0).abs() < 1e-4, "got {health_after}");

        let captured = &app.world().resource::<Captured>().0;
        let near_particles = particles_for(captured, target_session);
        let far_particles = particles_for(captured, far_session);
        assert!(far_particles.is_empty());
        assert!(
            near_particles
                .iter()
                .any(|p| p.particle == ParticleOptions::<Wire>::Crit && p.count.0 > 0)
        );
        let indicator = near_particles
            .iter()
            .find(|p| p.particle == ParticleOptions::<Wire>::DamageIndicator)
            .expect("9.0 damage hit must emit ParticleOptions::DamageIndicator");
        assert_eq!(indicator.count, VarInt(4));
        assert!((indicator.pos.y - 64.9).abs() < 0.05);

        let (mut sweep_app, sweep_attacker, sweep_target, sweep_target_session, _) =
            setup_arena(5.0, 0.5, true, 0.0);
        let sweep_target_id = player_network_id(sweep_target_session);
        sweep_app
            .world_mut()
            .trigger(Received::<ServerboundAttack>::new(
                sweep_attacker,
                encode_attack(sweep_target_id),
            ));
        sweep_app.world_mut().run_schedule(FixedUpdate);
        sweep_app.world_mut().run_schedule(Last);

        let sweep_health = sweep_app
            .world()
            .get::<Vitals>(sweep_target)
            .unwrap()
            .health;
        assert!((sweep_health - 15.0).abs() < 1e-4);
        let sweep_seen = particles_for(
            &sweep_app.world().resource::<Captured>().0,
            sweep_target_session,
        );
        assert!(
            !sweep_seen
                .iter()
                .any(|p| p.particle == ParticleOptions::<Wire>::Crit)
        );
        assert!(
            sweep_seen
                .iter()
                .any(|p| p.particle == ParticleOptions::<Wire>::SweepAttack)
        );
        let sweep_indicator = sweep_seen
            .iter()
            .find(|p| p.particle == ParticleOptions::<Wire>::DamageIndicator)
            .expect("5.0 damage hit must emit DamageIndicator");
        assert_eq!(sweep_indicator.count, VarInt(2));
    }
}
