use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::query::{QueryData, With};
use bevy_ecs::system::{Commands, Populated, Res};
use mcrs_minecraft_damage::{FireTicks, Flammability};
use mcrs_minecraft_engine_damage::HitTarget;
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_entity_data::OnFire;
use mcrs_minecraft_engine_entity_motion::BlockContacts;
use mcrs_minecraft_engine_player_state::{PlayerBody, ShiftKey};
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_motion_state::FluidContact;

use crate::hurt_step::{HurtStep, Victim, show_fire};

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct PlayerVictim {
    entity: Entity,
    key: &'static EntityUuid,
    transform: &'static Transform,
    body: PlayerBody,
    mode: &'static PlayerGameMode,
    shift: &'static ShiftKey,
    shown: Option<&'static OnFire>,
    ticks: &'static mut FireTicks,
}

impl PlayerVictimItem<'_, '_> {
    fn victim(&self) -> Victim {
        Victim {
            target: HitTarget {
                entity: self.entity,
                key: *self.key,
                position: self.transform.translation,
            },
            flammability: Flammability {
                is_player: true,
                fire_immune: false,
            },
            spared_by_bush: false,
            shift: self.shift.0,
            height: self.body.dimensions().height,
        }
    }
}

pub(crate) fn burn_players(
    mut players: Populated<PlayerVictim, With<Player>>,
    contacts: Res<BlockContacts>,
    mut step: HurtStep,
    mut commands: Commands,
) {
    for mut player in &mut players {
        let in_lava = contacts
            .of(player.key)
            .is_some_and(|contact| contact.body.fluid.in_lava());
        let mut fire = *player.ticks;
        step.burn(&player.victim(), &mut fire, in_lava);
        show_fire(commands.reborrow(), player.entity, player.shown, fire);
        player.ticks.set_if_neq(fire);
    }
}

pub(crate) fn touch_players(
    mut players: Populated<PlayerVictim, With<Player>>,
    contacts: Res<BlockContacts>,
    mut step: HurtStep,
) {
    for mut player in &mut players {
        if player.mode.0 == GameMode::Spectator {
            continue;
        }
        let contact = contacts.of(player.key);
        let fluid = contact.map_or_else(FluidContact::default, |contact| contact.body.fluid);
        let mut fire = *player.ticks;
        step.touch(&player.victim(), &mut fire, contact, fluid);
        player.ticks.set_if_neq(fire);
    }
}
