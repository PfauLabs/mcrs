use bevy_ecs::{
    entity::Entity,
    message::{MessageReader, MessageWriter},
    query::With,
    system::{Local, Query, Res, ResMut},
};
use glam::DVec3;
use mcrs_minecraft_damage::{DamageTags, DamageTypeRules, Footing, HitOutcome};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, send_own_entity_state};
use mcrs_minecraft_engine_damage::{Damaged, knockback_resistance};
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion_state::{BodyRequest, BodyWrite};
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player::PlayerSignal;
use mcrs_minecraft_engine_player_state::{
    ClientOnGround, PlayerFileState, PlayerRequest, player_network_id,
};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_key::{EntityUuid, KeyedStream};
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEntityMotion;
use mcrs_minecraft_protocol_field::LpVec3;
use mcrs_minecraft_replication::MobSignal;

use crate::attack_knockback::{AttackHit, AttackKnockbacks};

const MAX_EXHAUSTION: f32 = 40.0;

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

pub(crate) fn knock_back(
    mut knockbacks: ResMut<AttackKnockbacks>,
    mut hits: MessageReader<Damaged>,
    rules: Option<Res<DamageTypeRules>>,
    clock: Res<BirthClock>,
    players: Players,
    mobs: Query<(&EntityUuid, &Body, Option<&Attributes>), With<Mob>>,
    mut file_states: Query<&mut PlayerFileState>,
    mut bodies: MessageWriter<BodyRequest>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut signals: MessageWriter<PlayerSignal>,
    mut sprint_stops: MessageWriter<PlayerRequest>,
    mut composed: Local<Vec<Composed>>,
) {
    let tick = clock.0;
    composed.clear();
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
                    knockback_resistance(attributes),
                    Footing::of(on_ground.is_some_and(|ground| ground.0)),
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
        } else if let Ok((key, body, attributes)) = mobs.get(hit.target) {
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
                knockback_resistance(attributes),
                Footing::of(state.flags.on_ground),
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
                bodies.write(BodyRequest::new(
                    hit.target,
                    BodyWrite::Impulse(after - before),
                ));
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
