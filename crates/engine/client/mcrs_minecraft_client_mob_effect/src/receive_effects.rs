use bevy_ecs::entity::Entity;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::system::{Commands, Local, Query, Res, SystemParam};
use mcrs_minecraft_client_entity::NetworkEntities;
use mcrs_minecraft_client_session::{JoinedGame, LocalPlayer, LocalPlayerSpawned};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::{ClientEntity, Living};
use mcrs_minecraft_mob_effect::{
    ActiveEffects, BlendStart, DarknessBlend, Effect, EffectChange, EffectDuration, EffectFlags,
    EffectOutcome, immune,
};
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundRemoveMobEffect, ClientboundUpdateMobEffect,
};
use mcrs_minecraft_registries::CurrentRegistries;

#[derive(SystemParam)]
pub(crate) struct Holders<'w, 's> {
    connections: Query<'w, 's, &'static JoinedGame>,
    player: Query<'w, 's, Entity, With<LocalPlayer>>,
    network: Option<Res<'w, NetworkEntities>>,
    living: Query<'w, 's, &'static ClientEntity, With<Living>>,
}

impl Holders<'_, '_> {
    fn living(&self, connection: Entity, network_id: i32) -> Option<(Entity, EntityType)> {
        if self
            .connections
            .get(connection)
            .is_ok_and(|joined| joined.player_id == network_id)
        {
            return self
                .player
                .single()
                .ok()
                .map(|player| (player, EntityType::Player));
        }
        let entity = self.network.as_deref()?.get(network_id)?;
        let client = self.living.get(entity).ok()?;
        Some((entity, client.kind))
    }
}

pub(crate) fn on_update_mob_effect(
    event: On<Received<ClientboundUpdateMobEffect>>,
    holders: Holders,
    registries: Option<Res<CurrentRegistries>>,
    mut held: Query<Option<&mut ActiveEffects>>,
    mut commands: Commands,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let Some((entity, entity_type)) = holders.living(event.entity, packet.entity_id.0) else {
        return;
    };
    if registries
        .as_deref()
        .is_some_and(|registries| immune(registries, entity_type, packet.effect))
    {
        return;
    }
    let Ok(effects) = held.get_mut(entity) else {
        return;
    };
    let duration = EffectDuration::from_raw(packet.duration.0);
    let effect = Effect::new(
        packet.effect,
        u8::try_from(packet.amplifier.0.clamp(0, i32::from(u8::MAX))).unwrap_or(u8::MAX),
        duration,
        EffectFlags {
            ambient: packet.flags.ambient(),
            visible: packet.flags.visible(),
            icon: packet.flags.icon(),
        },
    );
    let started = if let Some(mut effects) = effects {
        let started = !effects.contains(packet.effect);
        effects.replace(effect);
        started
    } else {
        let mut effects = ActiveEffects::default();
        effects.replace(effect);
        commands.entity(entity).insert(effects);
        true
    };
    if started && packet.effect == MobEffect::Darkness {
        let start = if packet.flags.blend() {
            BlendStart::FadeIn
        } else {
            BlendStart::Settled
        };
        commands
            .entity(entity)
            .insert(DarknessBlend::start(duration, start));
    }
}

pub(crate) fn on_remove_mob_effect(
    event: On<Received<ClientboundRemoveMobEffect>>,
    holders: Holders,
    mut held: Query<&mut ActiveEffects>,
    mut changes: Local<Vec<EffectChange>>,
    mut commands: Commands,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let Some((entity, _)) = holders.living(event.entity, packet.entity_id.0) else {
        return;
    };
    let Ok(mut effects) = held.get_mut(entity) else {
        return;
    };
    let outcome = effects.remove(packet.effect, &mut changes);
    changes.clear();
    if outcome == EffectOutcome::Unchanged {
        return;
    }
    if packet.effect == MobEffect::Darkness {
        commands.entity(entity).remove::<DarknessBlend>();
    }
    if effects.is_empty() {
        commands.entity(entity).remove::<ActiveEffects>();
    }
}

pub(crate) fn drop_player_effects(event: On<LocalPlayerSpawned>, mut commands: Commands) {
    commands
        .entity(event.entity)
        .remove::<(ActiveEffects, DarknessBlend)>();
}
