use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::system::Query;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, send_own_entity_state};
use mcrs_minecraft_engine_player_state::player_network_id;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_shared::PlayerEnteredWorld;
use mcrs_minecraft_mob_effect::{ActiveEffects, EffectChange, EffectSnapshot};
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::MobEffectFlags;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundRemoveMobEffect, ClientboundUpdateMobEffect,
};

use crate::effect_changed::EffectChanged;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Blend {
    FadeIn,
    Instant,
}

pub(crate) fn send_effect_packets(
    mut changes: MessageReader<EffectChanged>,
    players: Query<(&Owner, Option<&ActiveEffects>)>,
    mut writer: MessageWriter<OutboundPlayerPacket>,
) {
    for changed in changes.read() {
        let Ok((&Owner(session), effects)) = players.get(changed.target) else {
            continue;
        };
        let holds = |kind| effects.is_some_and(|effects| effects.contains(kind));
        match changed.change {
            EffectChange::Added(effect) if holds(effect.kind) => {
                send_update(&mut writer, session, effect, Blend::FadeIn);
            }
            EffectChange::Updated(effect) | EffectChange::Refreshed(effect)
                if holds(effect.kind) =>
            {
                send_update(&mut writer, session, effect, Blend::Instant);
            }
            EffectChange::Added(_) | EffectChange::Updated(_) | EffectChange::Refreshed(_) => {}
            EffectChange::Removed(kind) => send_own_entity_state(
                &mut writer,
                session,
                &ClientboundRemoveMobEffect {
                    entity_id: VarInt(player_network_id(session)),
                    effect: kind,
                },
                "effect removal",
            ),
        }
    }
}

pub(crate) fn send_entered_effects(
    mut entered: MessageReader<PlayerEnteredWorld>,
    players: Query<(&ActiveEffects, &Owner)>,
    mut writer: MessageWriter<OutboundPlayerPacket>,
) {
    for (effects, &Owner(session)) in players
        .iter_many(entered.read().map(|entry| entry.player))
        .flatten()
    {
        for effect in effects.iter() {
            send_update(&mut writer, session, effect.snapshot(), Blend::Instant);
        }
    }
}

fn send_update(
    writer: &mut MessageWriter<OutboundPlayerPacket>,
    session: PlayerSession,
    effect: EffectSnapshot,
    blend: Blend,
) {
    let packet = ClientboundUpdateMobEffect {
        entity_id: VarInt(player_network_id(session)),
        effect: effect.kind,
        amplifier: VarInt(i32::from(effect.amplifier)),
        duration: VarInt(effect.duration.to_raw()),
        flags: MobEffectFlags::new()
            .with_ambient(effect.flags.ambient)
            .with_visible(effect.flags.visible)
            .with_icon(effect.flags.icon)
            .with_blend(blend == Blend::FadeIn),
    };
    send_own_entity_state(writer, session, &packet, "effect");
}
