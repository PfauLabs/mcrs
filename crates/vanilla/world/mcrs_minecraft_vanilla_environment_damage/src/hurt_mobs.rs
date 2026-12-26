use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::query::{QueryData, With, Without};
use bevy_ecs::system::{Commands, Query, Res};
use mcrs_minecraft_collision_shape::InsideEffect;
use mcrs_minecraft_damage::{FireTicks, Flammability};
use mcrs_minecraft_engine_damage::HitTarget;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity_data::OnFire;
use mcrs_minecraft_engine_entity_motion::{BlockContacts, Body, body_dimensions};
use mcrs_minecraft_engine_entity_motion_state::MotionHold;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_kind::FireImmune;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::motion_row;

use crate::hurt_step::{HurtStep, Victim, show_fire};

#[derive(QueryData)]
pub(crate) struct MobVictim {
    entity: Entity,
    key: &'static EntityUuid,
    kind: &'static EntityType,
    body: &'static Body,
    attributes: Option<&'static Attributes>,
    fire_immune: Option<&'static FireImmune>,
}

impl MobVictimItem<'_, '_> {
    fn victim(&self) -> Victim {
        Victim {
            target: HitTarget {
                entity: self.entity,
                key: *self.key,
                position: self.body.state().position,
            },
            flammability: Flammability {
                is_player: false,
                fire_immune: self.fire_immune == Some(&FireImmune(true)),
            },
            spared_by_bush: motion_row(*self.kind)
                .is_some_and(|row| row.stuck_ignore.ignores(InsideEffect::SweetBerryBush)),
            shift: false,
            height: body_dimensions(*self.kind, self.attributes).map_or(0.0, |body| body.height),
        }
    }
}

pub(crate) type BurningMobs = (With<FireTicks>, Without<Player>);

type StepsNow = (Without<Player>, Without<MotionHold>);

pub(crate) fn contacts_collected(contacts: Res<BlockContacts>) -> bool {
    !contacts.entries().is_empty()
}

pub(crate) fn hurt_mobs(
    mut burning: Query<(MobVictim, Option<&OnFire>, &mut FireTicks), StepsNow>,
    others: Query<MobVictim, (StepsNow, Without<FireTicks>)>,
    contacts: Res<BlockContacts>,
    mut step: HurtStep,
    mut commands: Commands,
) {
    for (mob, shown, mut ticks) in &mut burning {
        let victim = mob.victim();
        let fluid = mob.body.state().fluid;
        let mut fire = *ticks;
        step.burn(&victim, &mut fire, fluid.in_lava());
        show_fire(commands.reborrow(), mob.entity, shown, fire);
        let burned_out = !fire.is_burning();
        step.touch(&victim, &mut fire, contacts.of(mob.key), fluid);
        if burned_out && !fire.is_burning() {
            commands.entity(mob.entity).try_remove::<FireTicks>();
        }
        ticks.set_if_neq(fire);
    }
    for contact in contacts.entries() {
        let Ok(mob) = others.get(contact.body.entity) else {
            continue;
        };
        let mut fire = FireTicks::default();
        step.touch(&mob.victim(), &mut fire, Some(contact), contact.body.fluid);
        if fire.is_burning() {
            commands.entity(mob.entity).try_insert(fire);
        }
    }
}
