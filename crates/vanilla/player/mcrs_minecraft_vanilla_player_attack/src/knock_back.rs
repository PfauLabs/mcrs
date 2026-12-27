use bevy_ecs::{
    message::{MessageReader, MessageWriter},
    query::{With, Without},
    system::{Query, Res, ResMut},
};
use glam::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_damage::{DamageTags, DamageTypeRules, Footing, HitOutcome};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, send_own_entity_state};
use mcrs_minecraft_engine_damage::Damaged;
use mcrs_minecraft_engine_entity::{Transform, Velocity};
use mcrs_minecraft_engine_entity_motion::Still;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player::PlayerSignal;
use mcrs_minecraft_engine_player_state::{PlayerFileState, PlayerRequest, player_network_id};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_key::{EntityUuid, KeyedStream};
use mcrs_minecraft_motion_state::OnGround;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEntityMotion;
use mcrs_minecraft_protocol_field::LpVec3;
use mcrs_minecraft_replication::MobSignal;

use crate::attack_knockback::{AttackHit, AttackKnockbacks};

const MAX_EXHAUSTION: f32 = 40.0;

type Players<'w, 's> = Query<
    'w,
    's,
    (
        &'static EntityUuid,
        &'static Owner,
        &'static Transform,
        Option<&'static OnGround>,
        Option<&'static Attributes>,
    ),
>;

fn footing(on_ground: bool) -> Footing {
    if on_ground {
        Footing::Ground
    } else {
        Footing::Air
    }
}

fn resistance(attributes: Option<&Attributes>) -> f64 {
    attributes
        .and_then(|attributes| attributes.instances().value(Attribute::KnockbackResistance))
        .unwrap_or(0.0)
}

pub(crate) fn knock_back(
    mut knockbacks: ResMut<AttackKnockbacks>,
    mut hits: MessageReader<Damaged>,
    rules: Option<Res<DamageTypeRules>>,
    clock: Res<BirthClock>,
    players: Players,
    mut mobs: Query<
        (
            &EntityUuid,
            &Transform,
            &mut Velocity,
            &OnGround,
            Option<&Attributes>,
        ),
        (With<Mob>, Without<Still>),
    >,
    mut file_states: Query<&mut PlayerFileState>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut signals: MessageWriter<PlayerSignal>,
    mut sprint_stops: MessageWriter<PlayerRequest>,
) {
    let tick = clock.0;
    for hit in hits.read() {
        let Some(attack) = knockbacks.of(hit.hit) else {
            continue;
        };
        let full = hit.report.outcome == HitOutcome::Full
            && rules.as_deref().is_none_or(|rules| {
                !rules
                    .tags(hit.source.damage_type)
                    .contains(DamageTags::NO_KNOCKBACK)
            });
        if let Ok((uuid, owner, transform, on_ground, attributes)) = players.get(hit.target) {
            if full {
                let velocity = attack.knockback.push(
                    DVec3::ZERO,
                    Some(transform.translation),
                    resistance(attributes),
                    footing(on_ground.is_some_and(|ground| ground.0)),
                    &KeyedStream::new(uuid, tick),
                );
                let packet = ClientboundSetEntityMotion {
                    entity_id: VarInt(player_network_id(owner.0)),
                    velocity: LpVec3(velocity),
                };
                send_own_entity_state(&mut packets, owner.0, &packet, "knockback");
                if attack.hit == AttackHit::Sweep {
                    signals.write(PlayerSignal::new(
                        hit.target,
                        MobSignal::Motion { velocity },
                    ));
                }
            }
        } else if let Ok((key, transform, mut velocity, on_ground, attributes)) =
            mobs.get_mut(hit.target)
        {
            let after = attack.knockback.push(
                velocity.0,
                full.then_some(transform.translation),
                resistance(attributes),
                footing(on_ground.0),
                &KeyedStream::new(key, tick),
            );
            if after != velocity.0 {
                velocity.0 = after;
            }
        }
        let AttackHit::Primary {
            attacker,
            sprint_changed,
            exhaustion,
        } = attack.hit
        else {
            continue;
        };
        if exhaustion > 0.0
            && let Ok(mut state) = file_states.get_mut(attacker)
        {
            state.food_exhaustion_level =
                (state.food_exhaustion_level + exhaustion).min(MAX_EXHAUSTION);
        }
        if attack.knockback.strength > 0.0 {
            sprint_stops.write(PlayerRequest::stop_sprint(attacker, sprint_changed));
        }
    }
    knockbacks.0.clear();
}
