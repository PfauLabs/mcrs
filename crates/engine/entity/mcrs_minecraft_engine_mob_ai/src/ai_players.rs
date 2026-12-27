use bevy_ecs::prelude::With;
use bevy_ecs::query::QueryData;
use bevy_ecs::system::Query;
use glam::DVec3;
use mcrs_minecraft_engine_damage::Health;
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_player_state::PlayerBody;
use mcrs_minecraft_engine_player_state::player_network_id;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_inventory_player::ArmourSlot;
use mcrs_minecraft_mob_ai::PlayerFlags;
use mcrs_minecraft_mob_ai::PlayerRow;
use mcrs_minecraft_mob_ai::PlayerRows;
use mcrs_minecraft_mob_combat::Concealment;
use mcrs_minecraft_mob_combat::visibility_factor;
use mcrs_minecraft_mob_effect::ActiveEffects;
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_pose::Pose;

type PlayerData = (
    &'static Owner,
    &'static EntityUuid,
    &'static Transform,
    Option<&'static PlayerGameMode>,
    Option<&'static Health>,
    PlayerBody,
    Option<&'static ActiveEffects>,
    Option<&'static Slots>,
);

pub(crate) type Players<'w, 's> = Query<'w, 's, PlayerData, With<Player>>;

pub(crate) struct AiPlayers<'q, 'w, 's>(pub(crate) &'q Players<'w, 's>);

type PlayerItem<'a> = <PlayerData as QueryData>::Item<'a, 'a>;

impl AiPlayers<'_, '_, '_> {
    pub(crate) fn qualified_within(&self, position: DVec3, reach: f64) -> bool {
        self.0.iter().any(|(_, _, transform, mode, health, ..)| {
            player_flags(mode, health).is_qualified()
                && transform.translation.distance_squared(position) < reach * reach
        })
    }

    pub(crate) fn player(&self, key: EntityUuid) -> Option<PlayerRow> {
        self.0
            .iter()
            .find(|(_, uuid, ..)| **uuid == key)
            .map(player_row)
    }
}

impl PlayerRows for AiPlayers<'_, '_, '_> {
    fn players(&self) -> impl Iterator<Item = PlayerRow> {
        self.0.iter().map(player_row)
    }
}

fn player_row(
    (owner, uuid, transform, mode, health, body, effects, slots): PlayerItem<'_>,
) -> PlayerRow {
    PlayerRow {
        player: EntityId(player_network_id(owner.0).cast_unsigned()),
        key: *uuid,
        position: transform.translation,
        eye_height: body.dimensions().eye_height,
        flags: player_flags(mode, health),
        visibility: visibility_factor(Concealment {
            sneaking: *body.pose == Pose::Crouching,
            invisible_armor: effects
                .is_some_and(|effects| effects.contains(MobEffect::Invisibility))
                .then(|| armor_pieces(slots)),
        }),
        vehicle: None,
    }
}

fn armor_pieces(slots: Option<&Slots>) -> u8 {
    let worn = [
        ArmourSlot::Feet,
        ArmourSlot::Legs,
        ArmourSlot::Chest,
        ArmourSlot::Head,
    ]
    .into_iter()
    .filter(|slot| slots.is_some_and(|slots| slots.get(usize::from(slot.index())).is_some()))
    .count();
    u8::try_from(worn).unwrap_or(u8::MAX)
}

fn player_flags(mode: Option<&PlayerGameMode>, health: Option<&Health>) -> PlayerFlags {
    let alive = if health.is_none_or(Health::has_health) {
        PlayerFlags::ALIVE
    } else {
        PlayerFlags::NONE
    };
    match mode.map(|mode| mode.0) {
        Some(GameMode::Spectator) => alive
            .union(PlayerFlags::SPECTATOR)
            .union(PlayerFlags::INVULNERABLE),
        Some(GameMode::Creative) => alive.union(PlayerFlags::INVULNERABLE),
        _ => alive,
    }
}
