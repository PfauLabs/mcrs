use alloc::format;
use alloc::vec::Vec;

use bevy_ecs::message::MessageReader;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::query::With;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use mcrs_minecraft_engine_damage::Died;
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity_data::CustomName;
use mcrs_minecraft_engine_mob::EntityIndex;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_player_death::DeathMessage;
use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_entity::damage_type::DamageType;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_item::ItemHoverMap;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_text::Text;

use crate::death_message_text::death_message_text;

pub(crate) fn describe_player_deaths(
    mut deaths: MessageReader<Died>,
    rules: Option<Res<GameRules>>,
    registries: Option<Res<CurrentRegistries>>,
    players: Query<(&EntityUuid, &GameProfile), With<Player>>,
    index: Option<Res<EntityIndex>>,
    mobs: Query<(Option<&CustomName>, &EntityType), With<Mob>>,
    mut messages: MessageWriter<DeathMessage>,
) {
    if !rules.is_some_and(|rules| rules.is_on(GameRule::ShowDeathMessages)) {
        deaths.clear();
        return;
    }
    let damage_types = registries
        .as_deref()
        .and_then(|registries| registries.registry::<DamageType>());
    for death in deaths.read() {
        let Ok((_, profile)) = players.get(death.target) else {
            continue;
        };
        let victim = Text::text(profile.username.clone());
        let damage_type = damage_types.and_then(|registry| {
            usize::try_from(death.source.damage_type)
                .ok()
                .and_then(|index| registry.values().get(index))
        });
        let cause = death.source.cause;
        let name = |uuid: EntityUuid| {
            player_name(&players, uuid).or_else(|| {
                let mob = index.as_deref()?.get(uuid)?;
                mobs.get(mob)
                    .ok()
                    .map(|(name, &entity_type)| mob_name(name, entity_type))
            })
        };
        let attacker = cause
            .causing
            .and_then(name)
            .or_else(|| cause.direct.and_then(name));
        messages.write(DeathMessage {
            player: death.target,
            text: death_message_text(victim, damage_type, attacker),
        });
    }
}

fn player_name(
    players: &Query<(&EntityUuid, &GameProfile), With<Player>>,
    uuid: EntityUuid,
) -> Option<Text> {
    players
        .iter()
        .find(|(id, _)| **id == uuid)
        .map(|(_, profile)| Text::text(profile.username.clone()))
}

fn mob_name(name: Option<&CustomName>, entity_type: EntityType) -> Text {
    let custom_name = name
        .and_then(|name| name.0.as_ref())
        .and_then(|name| name.map(&ItemHoverMap).ok());
    if let Some(name) = custom_name {
        name
    } else {
        let location = entity_type.location();
        let key = format!("entity.{}.{}", location.namespace(), location.path());
        Text::translate(key, Vec::new())
    }
}
