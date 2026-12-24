use bevy_ecs::entity::Entity;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Commands, Query, Res, ResMut, SystemParam};
use glam::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_damage::{DamageSource, Footing, Hit, HitOutcome, Knockback};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, send_own_entity_state, to};
use mcrs_minecraft_engine_damage::{Damaged, HitKey, HitTarget, PendingHits, damage_type_id};
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion_state::{BodyRequest, BodyWrite};
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player::PlayerSignal;
use mcrs_minecraft_engine_player_state::{ClientOnGround, player_network_id};
use mcrs_minecraft_engine_projectile::{HitState, Projectile, ProjectileHit, Struck};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_data_key::damage_type_keys::ARROW;
use mcrs_minecraft_entity_key::{Cause, EntityUuid, KeyedStream, WriterKey};
use mcrs_minecraft_entity_kind::kind::Arrow;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundGameEvent, ClientboundSetEntityMotion,
};
use mcrs_minecraft_protocol_clientbound::game_event::GameEventKind;
use mcrs_minecraft_protocol_field::LpVec3;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_replication::MobSignal;

const BASE_DAMAGE: f64 = 2.0;
const MAX_AMOUNT: f64 = 2_147_483_647.0;
const BOUNCE: f64 = -0.1;
const SMALLEST_SPEED_SQUARED: f64 = 1.0E-7;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Strike {
    arrow: Entity,
    owner: Option<Entity>,
    target: HitTarget,
    velocity: DVec3,
    hit: HitKey,
    outcome: HitOutcome,
}

#[derive(Resource, Debug, Default)]
pub(crate) struct Strikes(Vec<Strike>);

impl Strikes {
    fn record(&mut self, hit: HitKey, outcome: HitOutcome) {
        let index = self
            .0
            .binary_search_by_key(&hit.sequence, |strike| strike.hit.sequence);
        if let Ok(index) = index
            && let Some(strike) = self.0.get_mut(index)
            && strike.hit == hit
        {
            strike.outcome = outcome;
        }
    }
}

pub(crate) fn has_strikes(strikes: Res<Strikes>) -> bool {
    !strikes.0.is_empty()
}

pub(crate) fn strike_entity(
    hit: On<ProjectileHit>,
    arrows: Query<&EntityUuid, With<Arrow>>,
    owners: Query<&EntityUuid>,
    registries: Option<Res<CurrentRegistries>>,
    mut pending: ResMut<PendingHits>,
    mut strikes: ResMut<Strikes>,
) {
    let (HitState::Open, Struck::Entity(target)) = (hit.state(), hit.struck) else {
        return;
    };
    let Ok(&arrow) = arrows.get(hit.entity) else {
        return;
    };
    let Some(damage_type) = registries.and_then(|registries| damage_type_id(&registries, ARROW))
    else {
        return;
    };
    let owner = hit.owner.and_then(|owner| owners.get(owner).ok()).copied();
    let mut source = DamageSource::of(damage_type);
    source.cause = Cause {
        causing: Some(owner.unwrap_or(arrow)),
        direct: Some(arrow),
    };
    let key = pending.push(
        target,
        WriterKey::Entity { key: arrow },
        Hit::new(arrow_amount(hit.velocity), source),
        None,
    );
    strikes.0.push(Strike {
        arrow: hit.entity,
        owner: hit.owner,
        target,
        velocity: hit.velocity,
        hit: key,
        outcome: HitOutcome::Rejected,
    });
}

fn arrow_amount(velocity: DVec3) -> f32 {
    let speed = f64::from(velocity.length() as f32);
    (speed * BASE_DAMAGE).clamp(0.0, MAX_AMOUNT).ceil() as f32
}

type StruckPlayer<'a> = (
    &'a EntityUuid,
    &'a Owner,
    &'a Transform,
    Option<&'a ClientOnGround>,
    Option<&'a Attributes>,
);

#[derive(SystemParam)]
pub(crate) struct Targets<'w, 's> {
    players: Query<'w, 's, StruckPlayer<'static>>,
    mobs: Query<
        'w,
        's,
        (
            &'static EntityUuid,
            &'static Body,
            Option<&'static Attributes>,
        ),
        With<Mob>,
    >,
    clock: Res<'w, BirthClock>,
    bodies: MessageWriter<'w, BodyRequest>,
    packets: MessageWriter<'w, OutboundPlayerPacket>,
    signals: MessageWriter<'w, PlayerSignal>,
}

pub(crate) fn settle_strikes(
    mut strikes: ResMut<Strikes>,
    mut damaged: MessageReader<Damaged>,
    mut arrows: Query<&mut Projectile>,
    mut targets: Targets,
    mut commands: Commands,
) {
    for damaged in damaged.read() {
        strikes.record(damaged.hit, damaged.report.outcome);
    }
    for strike in strikes.0.drain(..) {
        let Ok(mut projectile) = arrows.get_mut(strike.arrow) else {
            continue;
        };
        let velocity = strike.velocity * BOUNCE;
        if strike.outcome == HitOutcome::Rejected
            && velocity.length_squared() >= SMALLEST_SPEED_SQUARED
        {
            projectile.resume();
            targets.bodies.write(BodyRequest::new(
                strike.arrow,
                BodyWrite::Velocity(velocity),
            ));
            continue;
        }
        if strike.outcome == HitOutcome::Full {
            targets.knock_back(&strike);
        }
        if strike.outcome != HitOutcome::Rejected {
            targets.ring_for_owner(&strike);
        }
        commands.entity(strike.arrow).try_despawn();
    }
}

impl Targets<'_, '_> {
    fn knock_back(&mut self, strike: &Strike) {
        let target = strike.target.entity;
        let knockback = |at: DVec3| Knockback {
            strength: 0.0,
            yaw: 0.0,
            position: at - strike.velocity,
        };
        if let Ok((key, owner, transform, on_ground, attributes)) = self.players.get(target) {
            let at = transform.translation;
            let velocity = knockback(at).push(
                DVec3::ZERO,
                Some(at),
                resistance(attributes),
                footing(on_ground.is_some_and(|ground| ground.0)),
                &KeyedStream::new(key, self.clock.0),
            );
            let packet = ClientboundSetEntityMotion {
                entity_id: VarInt(player_network_id(owner.0)),
                velocity: LpVec3(velocity),
            };
            send_own_entity_state(&mut self.packets, owner.0, &packet, "arrow knockback");
            self.signals
                .write(PlayerSignal::new(target, MobSignal::Motion { velocity }));
        } else if let Ok((key, body, attributes)) = self.mobs.get(target) {
            let state = body.state();
            let after = knockback(state.position).push(
                state.velocity,
                Some(state.position),
                resistance(attributes),
                footing(state.flags.on_ground),
                &KeyedStream::new(key, self.clock.0),
            );
            self.bodies.write(BodyRequest::new(
                target,
                BodyWrite::Impulse(after - state.velocity),
            ));
        }
    }

    fn ring_for_owner(&mut self, strike: &Strike) {
        let owner = strike.owner.filter(|&owner| owner != strike.target.entity);
        if self.players.contains(strike.target.entity)
            && let Some(Ok((_, owner, ..))) = owner.map(|owner| self.players.get(owner))
        {
            self.packets.write(to(
                owner.0,
                PacketPayload::GameEvent(ClientboundGameEvent {
                    game_event: GameEventKind::PlayArrowHitSound,
                }),
            ));
        }
    }
}

fn resistance(attributes: Option<&Attributes>) -> f64 {
    attributes.map_or(0.0, |attributes| {
        attributes
            .instances()
            .value_or_default(Attribute::KnockbackResistance)
    })
}

const fn footing(on_ground: bool) -> Footing {
    if on_ground {
        Footing::Ground
    } else {
        Footing::Air
    }
}
