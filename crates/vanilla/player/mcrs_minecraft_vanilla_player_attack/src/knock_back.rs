use bevy_ecs::{
    entity::Entity, message::MessageReader, message::MessageWriter, query::With, system::Local,
    system::Query, system::Res, system::ResMut,
};
use glam::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_damage::{DamageTags, DamageTypeRules, Footing, HitOutcome};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, send_own_entity_state};
use mcrs_minecraft_engine_damage::Damaged;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion_state::{BodyRequest, BodyWrite, RequestAttempt};
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player_state::{ClientOnGround, PlayerRequest, player_network_id};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity::attribute_bases;
use mcrs_minecraft_entity_key::{EntityUuid, KeyedStream, RequestOrder};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEntityMotion;
use mcrs_minecraft_protocol_field::LpVec3;

use crate::attack_knockback::{AttackKnockback, AttackKnockbacks};
use crate::birth_tick::birth_tick;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Composed {
    target: Entity,
    velocity: DVec3,
}

type Players<'w, 's> = Query<
    'w,
    's,
    (
        &'static EntityUuid,
        &'static Owner,
        &'static Transform,
        Option<&'static ClientOnGround>,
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

fn take(knockbacks: &mut AttackKnockbacks, hit: &Damaged) -> Option<AttackKnockback> {
    knockbacks
        .0
        .extract_if(.., |knockback| {
            knockback.target == hit.target
                && hit.source.cause.direct == Some(knockback.attacker_uuid)
        })
        .next()
}

pub(crate) fn knock_back(
    mut knockbacks: ResMut<AttackKnockbacks>,
    mut hits: MessageReader<Damaged>,
    rules: Option<Res<DamageTypeRules>>,
    clock: Option<Res<BirthClock>>,
    players: Players,
    mobs: Query<(&EntityUuid, &Body, &EntityType), With<Mob>>,
    mut bodies: MessageWriter<BodyRequest>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut sprint_stops: MessageWriter<PlayerRequest>,
    mut composed: Local<Vec<Composed>>,
) {
    let tick = birth_tick(clock.as_deref());
    composed.clear();
    for hit in hits.read() {
        if hit.report.outcome == HitOutcome::Rejected {
            continue;
        }
        let Some(attack) = take(&mut knockbacks, hit) else {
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
                let after = attack.knockback.push(
                    DVec3::ZERO,
                    Some(transform.translation),
                    attributes
                        .and_then(|attributes| {
                            attributes.instances().value(Attribute::KnockbackResistance)
                        })
                        .unwrap_or(0.0),
                    footing(on_ground.is_some_and(|ground| ground.0)),
                    &KeyedStream::new(uuid, tick),
                );
                let packet = ClientboundSetEntityMotion {
                    entity_id: VarInt(player_network_id(owner.0)),
                    velocity: LpVec3(after),
                };
                send_own_entity_state(&mut packets, owner.0, &packet, "knockback");
            }
        } else if let Ok((key, body, &entity_type)) = mobs.get(hit.target) {
            let state = body.state();
            let earlier = composed
                .iter_mut()
                .find(|composed| composed.target == hit.target);
            let before = earlier
                .as_ref()
                .map_or(state.velocity, |earlier| earlier.velocity);
            let after = attack.knockback.push(
                before,
                full.then_some(state.position),
                attribute_bases(entity_type)
                    .and_then(|bases| bases.base(Attribute::KnockbackResistance))
                    .unwrap_or(0.0),
                footing(state.flags.on_ground),
                &KeyedStream::new(key, tick),
            );
            match earlier {
                Some(earlier) => earlier.velocity = after,
                None => composed.push(Composed {
                    target: hit.target,
                    velocity: after,
                }),
            }
            if after != before {
                bodies.write(BodyRequest {
                    target: hit.target,
                    order: RequestOrder::Arrival,
                    write: BodyWrite::Impulse(after - before),
                    attempt: RequestAttempt::First,
                });
            }
        }
        if attack.knockback.strength <= 0.0 {
            continue;
        }
        sprint_stops.write(PlayerRequest::stop_sprint(
            attack.attacker,
            attack.sprint_changed,
        ));
    }
    knockbacks.0.clear();
}
