use bevy_ecs::prelude::With;
use bevy_ecs::query::QueryData;
use bevy_ecs::system::Query;
use glam::DVec3;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_health::Health;
use mcrs_minecraft_engine_player_state::PlayerShape;
use mcrs_minecraft_engine_player_state::player_network_id;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_value::ShiftKey;
use mcrs_minecraft_game_mode::Abilities;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_inventory_player::ArmourSlot;
use mcrs_minecraft_mob_ai::CandidateState;
use mcrs_minecraft_mob_ai::Concealment;
use mcrs_minecraft_mob_ai::PlayerRow;
use mcrs_minecraft_mob_ai::PlayerRows;
use mcrs_minecraft_mob_ai::visibility_factor;
use mcrs_minecraft_mob_ai::visible_reach;
use mcrs_minecraft_mob_effect::ActiveEffects;
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_motion_state::Transform;

type PlayerData = (
    &'static Owner,
    &'static EntityUuid,
    &'static Transform,
    Option<&'static PlayerGameMode>,
    Option<&'static Health>,
    PlayerShape,
    Option<&'static ShiftKey>,
    Option<&'static ActiveEffects>,
    Option<&'static Slots>,
);

pub(crate) type Players<'w, 's> = Query<'w, 's, PlayerData, With<Player>>;

pub(crate) struct AiPlayers<'q, 'w, 's>(pub(crate) &'q Players<'w, 's>);

pub(crate) type PlayerItem<'a> = <PlayerData as QueryData>::Item<'a, 'a>;

impl AiPlayers<'_, '_, '_> {
    pub(crate) fn qualified_within(&self, position: DVec3, reach: f64) -> bool {
        reach > 0.0
            && self.0.iter().any(|(_, _, transform, mode, health, ..)| {
                candidate_state(mode, player_alive(health)).is_qualified()
                    && transform.translation.distance_squared(position) < reach * reach
            })
    }
}

impl PlayerRows for AiPlayers<'_, '_, '_> {
    fn player(&self, id: EntityId) -> Option<PlayerRow> {
        self.0
            .iter()
            .find(|(owner, ..)| network_id(owner) == id)
            .map(player_row)
    }

    fn visible_near(&self, position: DVec3, range: f64) -> impl Iterator<Item = PlayerRow> {
        let unconcealed = visibility_factor(Concealment {
            sneaking: false,
            invisible_armor: None,
        });
        let farthest = visible_reach(range, unconcealed);
        self.0.iter().filter_map(move |item| {
            let (_, _, transform, mode, health, _, shift, effects, slots) = item;
            if !candidate_state(mode, player_alive(health)).is_qualified() {
                return None;
            }
            let distance = transform.translation.distance_squared(position);
            if distance > farthest * farthest {
                return None;
            }
            let factor = visibility(shift.is_some_and(|shift| shift.0), effects, slots);
            let reach = visible_reach(range, factor);
            (distance <= reach * reach).then(|| row_with_visibility(item, factor))
        })
    }
}

fn network_id(owner: &Owner) -> EntityId {
    EntityId(player_network_id(owner.0).cast_unsigned())
}

pub(crate) fn player_row(item: PlayerItem<'_>) -> PlayerRow {
    let (.., shift, effects, slots) = item;
    let factor = visibility(shift.is_some_and(|shift| shift.0), effects, slots);
    row_with_visibility(item, factor)
}

fn row_with_visibility(
    (owner, uuid, transform, mode, health, shape, ..): PlayerItem<'_>,
    visibility: f32,
) -> PlayerRow {
    PlayerRow {
        player: network_id(owner),
        key: *uuid,
        position: transform.translation,
        eye_height: shape.dimensions().eye_height,
        state: candidate_state(mode, player_alive(health)),
        visibility,
        vehicle: None,
    }
}

pub(crate) fn visibility(
    sneaking: bool,
    effects: Option<&ActiveEffects>,
    slots: Option<&Slots>,
) -> f32 {
    visibility_factor(Concealment {
        sneaking,
        invisible_armor: effects
            .is_some_and(|effects| effects.contains(MobEffect::Invisibility))
            .then(|| armor_pieces(slots)),
    })
}

fn armor_pieces(slots: Option<&Slots>) -> u8 {
    let worn = ArmourSlot::ALL
        .into_iter()
        .filter(|slot| slots.is_some_and(|slots| slots.get(usize::from(slot.index())).is_some()))
        .count();
    u8::try_from(worn).unwrap_or(u8::MAX)
}

fn player_alive(health: Option<&Health>) -> bool {
    health.is_none_or(Health::has_health)
}

pub(crate) fn candidate_state(mode: Option<&PlayerGameMode>, alive: bool) -> CandidateState {
    let alive = if alive {
        CandidateState::ALIVE
    } else {
        CandidateState::empty()
    };
    let Some(&PlayerGameMode(mode)) = mode else {
        return alive;
    };
    let mut state = alive;
    if Abilities::new(mode).invulnerable {
        state = state.union(CandidateState::INVULNERABLE);
    }
    if mode == GameMode::Spectator {
        state = state.union(CandidateState::SPECTATOR);
    }
    state
}
