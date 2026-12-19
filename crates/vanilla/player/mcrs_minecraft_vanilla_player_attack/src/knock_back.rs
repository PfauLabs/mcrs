use bevy_ecs::{
    change_detection::DetectChanges, change_detection::DetectChangesMut, entity::Entity,
    message::MessageReader, message::MessageWriter, system::Local, system::Query, system::Res,
    system::ResMut,
};
use glam::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_damage::{DamageTags, DamageTypeRules, Footing, HitOutcome};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, send_own_entity_state};
use mcrs_minecraft_engine_damage::Damaged;
use mcrs_minecraft_engine_entity::{Transform, Velocity};
use mcrs_minecraft_engine_entity_motion_state::MotionState;
use mcrs_minecraft_engine_mob::{EntityWrite, EntityWrites, Mob};
use mcrs_minecraft_engine_player_state::{ClientOnGround, PlayerSprinting, player_network_id};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_key::{EntityUuid, KeyedStream, WriterKey};
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEntityMotion;
use mcrs_minecraft_protocol_field::LpVec3;

use crate::attack_knockback::{AttackKnockback, AttackKnockbacks};
use crate::birth_tick::birth_tick;

const ATTACKER_SLOWDOWN: DVec3 = DVec3::new(0.6, 1.0, 0.6);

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
        Option<&'static mut Velocity>,
        &'static mut PlayerSprinting,
        Option<&'static ClientOnGround>,
        Option<&'static AttributeInstances>,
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
    mut players: Players,
    mobs: Query<(&MotionState, &Mob)>,
    mut writes: Option<ResMut<EntityWrites>>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut composed: Local<Vec<Composed>>,
) {
    let tick = birth_tick(clock.as_deref());
    composed.clear();
    let mut sequence: u32 = 0;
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
        if let Ok((uuid, owner, transform, velocity, _, on_ground, attributes)) =
            players.get(hit.target)
        {
            if full {
                let after = attack.knockback.push(
                    velocity.map_or(DVec3::ZERO, |velocity| velocity.0),
                    Some(transform.translation),
                    attributes
                        .and_then(|attributes| attributes.value(Attribute::KnockbackResistance))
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
        } else if let Ok((MotionState(state), mob)) = mobs.get(hit.target) {
            let earlier = composed
                .iter_mut()
                .find(|composed| composed.target == hit.target);
            let before = earlier
                .as_ref()
                .map_or(state.body.velocity, |earlier| earlier.velocity);
            let after = attack.knockback.push(
                before,
                full.then_some(state.body.position),
                mob.kind
                    .attribute_bases()
                    .and_then(|bases| bases.base(Attribute::KnockbackResistance))
                    .unwrap_or(0.0),
                footing(state.body.flags.on_ground),
                &KeyedStream::new(&state.key, tick),
            );
            match earlier {
                Some(earlier) => earlier.velocity = after,
                None => composed.push(Composed {
                    target: hit.target,
                    velocity: after,
                }),
            }
            if let Some(writes) = writes.as_deref_mut()
                && after != before
            {
                writes.push(EntityWrite {
                    target: state.key,
                    writer: WriterKey::Entity {
                        key: attack.attacker_uuid,
                    },
                    sequence,
                    effect: after - before,
                });
                sequence = sequence.wrapping_add(1);
            }
        }
        if attack.knockback.strength <= 0.0 {
            continue;
        }
        let Ok((_, _, _, velocity, mut sprinting, ..)) = players.get_mut(attack.attacker) else {
            continue;
        };
        if let Some(mut velocity) = velocity {
            velocity.0 *= ATTACKER_SLOWDOWN;
        }
        if sprinting.last_changed() == attack.sprint_changed {
            sprinting.set_if_neq(PlayerSprinting(false));
        }
    }
    knockbacks.0.clear();
}
