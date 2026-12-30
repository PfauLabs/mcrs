use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::query::{QueryData, With, Without};
use bevy_ecs::system::{Commands, Populated, Query, Res, ResMut, SystemParam};
use bevy_ecs::world::Ref;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_damage::{DamageSource, Hit};
use mcrs_minecraft_engine_damage::{HitTarget, PendingHits};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity_motion::{BlockContact, BlockContacts};
use mcrs_minecraft_engine_entity_motion_state::ticked;
use mcrs_minecraft_engine_health::{Dying, Health};
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_entity_key::{EntityUuid, WriterKey};
use mcrs_minecraft_entity_kind::FireImmune;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_value::OnFire;
use mcrs_minecraft_environment_damage::{
    BurnStep, FireContact, FireTicks, Flammability, FlammableKind, Lava, TouchStep,
};
use mcrs_minecraft_game_mode::{Abilities, GameMode, PlayerGameMode};
use mcrs_minecraft_motion_state::{Age, FluidContact, Transform};
use mcrs_minecraft_resource_id::Id;

use crate::fire_types::FireTypes;
use crate::ignition::OfferIgnition;

const BURN_DAMAGE: f32 = 1.0;
const FIRE_DAMAGE: f32 = 1.0;
const SOUL_FIRE_DAMAGE: f32 = 2.0;
const LAVA_DAMAGE: f32 = 4.0;

#[derive(Clone, Copy)]
pub(crate) struct Victim {
    target: HitTarget,
    flammability: Flammability,
    alive: bool,
    fluid: FluidContact,
}

#[derive(SystemParam)]
pub(crate) struct FireStep<'w, 's> {
    contacts: Res<'w, BlockContacts>,
    blocks: Res<'w, Blocks>,
    types: Res<'w, FireTypes>,
    clock: Res<'w, BirthClock>,
    pending: ResMut<'w, PendingHits>,
    commands: Commands<'w, 's>,
}

impl FireStep<'_, '_> {
    fn burn(&mut self, victim: &Victim, fire: &mut FireTicks, shown: Option<&OnFire>) {
        let lava = if victim.fluid.in_lava() {
            Lava::Inside
        } else {
            Lava::Outside
        };
        if fire.burn(victim.flammability, lava) == BurnStep::Burns {
            push_hit(
                &mut self.pending,
                victim.target,
                self.types.on_fire,
                BURN_DAMAGE,
            );
        }
        show(self.commands.reborrow(), victim.target.entity, shown, *fire);
    }

    fn touch(&mut self, victim: &Victim, before: FireTicks) -> Option<FireTicks> {
        let contact = self
            .contacts
            .of(&victim.target.key)
            .filter(|_| victim.alive)
            .cloned();
        let mut touched = FireContact {
            fire: false,
            lava: victim.alive && (victim.fluid.path_lava || victim.fluid.in_lava()),
            extinguishes: victim.alive && (victim.fluid.path_water || victim.fluid.in_water()),
        };
        if let Some(contact) = contact {
            self.touch_blocks(victim.target, &contact, &mut touched);
        }
        if touched.lava && !victim.flammability.fire_immune {
            push_hit(
                &mut self.pending,
                victim.target,
                self.types.lava,
                LAVA_DAMAGE,
            );
        }
        match before.touch(
            touched,
            victim.flammability,
            &victim.target.key,
            self.clock.0,
        ) {
            TouchStep::Settled(fire) => Some(fire),
            TouchStep::Ignites(offer) => {
                self.commands.queue(OfferIgnition {
                    entity: victim.target.entity,
                    offer,
                });
                None
            }
        }
    }

    fn touch_blocks(
        &mut self,
        target: HitTarget,
        contact: &BlockContact,
        touched: &mut FireContact,
    ) {
        for &state in self.contacts.blocks(contact) {
            let block = self.blocks.block_index(state);
            let damage = if block == Some(Block::Fire.id()) {
                FIRE_DAMAGE
            } else if block == Some(Block::SoulFire.id()) {
                SOUL_FIRE_DAMAGE
            } else {
                touched.lava |= block == Some(Block::LavaCauldron.id());
                touched.extinguishes |= block == Some(Block::WaterCauldron.id())
                    || block == Some(Block::PowderSnowCauldron.id())
                    || block == Some(Block::PowderSnow.id());
                continue;
            };
            touched.fire = true;
            push_hit(&mut self.pending, target, self.types.in_fire, damage);
        }
    }
}

fn push_hit(
    pending: &mut PendingHits,
    target: HitTarget,
    damage_type: Option<Id<DamageType>>,
    amount: f32,
) {
    let Some(damage_type) = damage_type else {
        return;
    };
    let writer = WriterKey::Entity { key: target.key };
    let hit = Hit::new(amount, DamageSource::of(damage_type));
    pending.push(target, writer, hit, None);
}

fn show(mut commands: Commands, entity: Entity, shown: Option<&OnFire>, fire: FireTicks) {
    let burning = OnFire(fire.is_burning());
    if shown.copied().unwrap_or_default() != burning {
        commands.entity(entity).try_insert(burning);
    }
}

fn burning_time(attributes: Option<&Attributes>) -> f64 {
    attributes
        .and_then(|attributes| attributes.instances().value(Attribute::BurningTime))
        .unwrap_or(1.0)
}

#[derive(QueryData)]
pub(crate) struct NonPlayer {
    entity: Entity,
    key: &'static EntityUuid,
    kind: &'static EntityType,
    transform: &'static Transform,
    fluid: &'static FluidContact,
    attributes: Option<&'static Attributes>,
    fire_immune: Option<&'static FireImmune>,
    health: Option<&'static Health>,
    shown: Option<&'static OnFire>,
    age: Ref<'static, Age>,
}

impl NonPlayerItem<'_, '_> {
    fn victim(&self) -> Victim {
        Victim {
            target: HitTarget {
                entity: self.entity,
                key: *self.key,
                position: self.transform.translation,
            },
            flammability: Flammability {
                kind: FlammableKind::OtherEntity,
                fire_immune: FireImmune::of_entity(self.fire_immune, Some(self.kind)),
                invulnerable: false,
                burning_time: burning_time(self.attributes),
            },
            alive: self.health.is_none_or(Health::has_health),
            fluid: *self.fluid,
        }
    }
}

pub(crate) fn burn_mobs(
    mut burning: Query<(NonPlayer, &mut FireTicks), Without<Player>>,
    others: Query<NonPlayer, (Without<Player>, Without<FireTicks>)>,
    contacts: Res<BlockContacts>,
    mut step: FireStep,
) {
    for (mob, mut ticks) in &mut burning {
        if !ticked(&mob.age) {
            continue;
        }
        let victim = mob.victim();
        let mut fire = *ticks;
        step.burn(&victim, &mut fire, mob.shown);
        let burned_out = !fire.is_burning();
        let Some(settled) = step.touch(&victim, fire) else {
            ticks.set_if_neq(fire);
            continue;
        };
        if burned_out && !settled.is_burning() {
            step.commands.entity(mob.entity).try_remove::<FireTicks>();
        }
        ticks.set_if_neq(settled);
    }
    for contact in contacts.entries() {
        let Ok(mob) = others.get(contact.toucher.entity) else {
            continue;
        };
        if let Some(fire) = step.touch(&mob.victim(), FireTicks::default())
            && fire.is_burning()
        {
            step.commands.entity(mob.entity).try_insert(fire);
        }
    }
}

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct FlammablePlayer {
    entity: Entity,
    key: &'static EntityUuid,
    transform: &'static Transform,
    fluid: &'static FluidContact,
    mode: &'static PlayerGameMode,
    fire_immune: &'static FireImmune,
    health: Option<&'static Health>,
    attributes: Option<&'static Attributes>,
    shown: Option<&'static OnFire>,
    ticks: &'static mut FireTicks,
}

impl FlammablePlayerItem<'_, '_> {
    fn victim(&self) -> Victim {
        Victim {
            target: HitTarget {
                entity: self.entity,
                key: *self.key,
                position: self.transform.translation,
            },
            flammability: Flammability {
                kind: FlammableKind::Player,
                fire_immune: self.fire_immune.0,
                invulnerable: Abilities::new(self.mode.0).invulnerable,
                burning_time: burning_time(self.attributes),
            },
            alive: self.health.is_none_or(Health::has_health),
            fluid: *self.fluid,
        }
    }
}

pub(crate) fn burn_players(
    mut players: Populated<FlammablePlayer, With<Player>>,
    mut step: FireStep,
) {
    for mut player in &mut players {
        let victim = player.victim();
        let mut fire = *player.ticks;
        step.burn(&victim, &mut fire, player.shown);
        player.ticks.set_if_neq(fire);
    }
}

pub(crate) fn touch_players(
    mut players: Populated<FlammablePlayer, With<Player>>,
    mut step: FireStep,
) {
    for mut player in &mut players {
        let victim = player.victim();
        if player.mode.0 == GameMode::Spectator || !victim.alive {
            continue;
        }
        if let Some(fire) = step.touch(&victim, *player.ticks) {
            player.ticks.set_if_neq(fire);
        }
    }
}

pub(crate) fn clear_fire_at_death(
    death: On<Add<Dying>>,
    mut players: Query<(Option<&OnFire>, &mut FireTicks), With<Player>>,
    mut commands: Commands,
) {
    let Ok((shown, mut ticks)) = players.get_mut(death.entity) else {
        return;
    };
    let cleared = FireTicks::new(ticks.ticks().min(0));
    ticks.set_if_neq(cleared);
    show(commands.reborrow(), death.entity, shown, cleared);
}
