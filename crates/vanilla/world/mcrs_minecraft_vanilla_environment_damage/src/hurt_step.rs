use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::query::With;
use bevy_ecs::system::{Commands, Res, ResMut, Single, SystemParam};
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_damage::{
    BurnStep, DamageSource, Extinguish, FireContact, FireTicks, Flammability, Hit,
};
use mcrs_minecraft_engine_block_update::BlockSetRequest;
use mcrs_minecraft_engine_damage::{HitTarget, PendingHits};
use mcrs_minecraft_engine_dimension::{Dimension, GameRules};
use mcrs_minecraft_engine_entity_data::OnFire;
use mcrs_minecraft_engine_entity_motion::{BlockContact, BlockContacts, BlockTouch};
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_key::WriterKey;
use mcrs_minecraft_entity_tick::MovePath;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_motion_state::FluidContact;
use mcrs_voxel::BlockStateId;

use crate::block_hurts::{BlockHurt, BlockHurts};
use crate::rain::Rain;

const BURN_DAMAGE: f32 = 1.0;
const FIRE_DAMAGE: f32 = 1.0;
const SOUL_FIRE_DAMAGE: f32 = 2.0;
const LAVA_DAMAGE: f32 = 4.0;
const CACTUS_DAMAGE: f32 = 1.0;
const CAMPFIRE_DAMAGE: f32 = 1.0;
const SOUL_CAMPFIRE_DAMAGE: f32 = 2.0;
const BUSH_DAMAGE: f32 = 1.0;
const MAGMA_DAMAGE: f32 = 1.0;
const LEAST_BUSH_MOVE: f64 = 0.003;

pub(crate) struct Victim {
    pub(crate) target: HitTarget,
    pub(crate) flammability: Flammability,
    pub(crate) spared_by_bush: bool,
    pub(crate) shift: bool,
    pub(crate) height: f32,
}

#[derive(SystemParam)]
pub(crate) struct HurtStep<'w, 's> {
    contacts: Res<'w, BlockContacts>,
    hurts: Res<'w, Baked<BlockHurts>>,
    clock: Res<'w, BirthClock>,
    rules: Option<Res<'w, GameRules>>,
    dimension: Single<'w, 's, Entity, With<Dimension>>,
    pending: ResMut<'w, PendingHits>,
    rain: Rain<'w, 's>,
    writes: MessageWriter<'w, BlockSetRequest>,
}

impl HurtStep<'_, '_> {
    pub(crate) fn burn(&mut self, victim: &Victim, fire: &mut FireTicks, in_lava: bool) {
        if fire.burn(victim.flammability, in_lava) == BurnStep::Burns {
            let burning = self.hurts.types.on_fire;
            push(&mut self.pending, victim.target, burning, BURN_DAMAGE);
        }
    }

    pub(crate) fn touch(
        &mut self,
        victim: &Victim,
        fire: &mut FireTicks,
        contact: Option<&BlockContact>,
        fluid: FluidContact,
    ) {
        let types = self.hurts.types;
        let mut fire_damage: Option<f32> = None;
        let mut touched = FireContact {
            fire: false,
            lava: fluid.path_lava,
            extinguisher: fluid.path_water,
        };
        let blocks = contact.map_or(&[][..], |contact| self.contacts.blocks(contact));
        for block in blocks {
            let (damage_type, amount) = match (block.touch, self.hurts.of(block.state)) {
                (BlockTouch::Step, BlockHurt::MagmaBlock) if !victim.shift => {
                    (types.hot_floor, MAGMA_DAMAGE)
                }
                (BlockTouch::Inside, hurt) => match hurt {
                    BlockHurt::Fire | BlockHurt::SoulFire => {
                        let damage = if hurt == BlockHurt::Fire {
                            FIRE_DAMAGE
                        } else {
                            SOUL_FIRE_DAMAGE
                        };
                        touched.fire = true;
                        fire_damage = Some(fire_damage.map_or(damage, |most| most.max(damage)));
                        continue;
                    }
                    BlockHurt::Lava => {
                        touched.lava = true;
                        continue;
                    }
                    BlockHurt::Cauldron { .. } | BlockHurt::PowderSnow => {
                        touched.extinguisher = true;
                        continue;
                    }
                    BlockHurt::Cactus => (types.cactus, CACTUS_DAMAGE),
                    BlockHurt::Campfire => (types.campfire, CAMPFIRE_DAMAGE),
                    BlockHurt::SoulCampfire => (types.campfire, SOUL_CAMPFIRE_DAMAGE),
                    BlockHurt::SweetBerryBush
                        if !victim.spared_by_bush
                            && contact.is_some_and(|contact| moves_in_bush(contact.body.path)) =>
                    {
                        (types.sweet_berry_bush, BUSH_DAMAGE)
                    }
                    BlockHurt::Nothing | BlockHurt::SweetBerryBush | BlockHurt::MagmaBlock => {
                        continue;
                    }
                },
                (BlockTouch::Step, _) => continue,
            };
            push(&mut self.pending, victim.target, damage_type, amount);
        }
        let key = &victim.target.key;
        let extinguish = fire.touch(touched, victim.flammability, key, self.clock.0, || {
            self.rain.wets(victim.target.position, victim.height)
        });
        if let Some(amount) = fire_damage {
            push(&mut self.pending, victim.target, types.in_fire, amount);
        }
        if touched.lava && !victim.flammability.fire_immune {
            push(&mut self.pending, victim.target, types.lava, LAVA_DAMAGE);
        }
        if extinguish == Extinguish::Flames
            && let Some(contact) = contact
        {
            self.spend_extinguishers(victim, contact);
        }
    }

    fn spend_extinguishers(&mut self, victim: &Victim, contact: &BlockContact) {
        let griefs = victim.flammability.is_player
            || self
                .rules
                .as_ref()
                .is_none_or(|rules| rules.is_on(GameRule::MobGriefing));
        for block in self.contacts.blocks(contact) {
            if block.touch != BlockTouch::Inside {
                continue;
            }
            let state = match self.hurts.of(block.state) {
                BlockHurt::Cauldron { emptied } => emptied,
                BlockHurt::PowderSnow if griefs => BlockStateId::AIR,
                _ => continue,
            };
            self.writes
                .write(BlockSetRequest::set(*self.dimension, block.at, state));
        }
    }
}

pub(crate) fn show_fire(
    mut commands: Commands,
    entity: Entity,
    shown: Option<&OnFire>,
    fire: FireTicks,
) {
    let burning = OnFire(fire.is_burning());
    if shown.copied().unwrap_or_default() != burning {
        commands.entity(entity).try_insert(burning);
    }
}

fn moves_in_bush(MovePath { start, end }: MovePath) -> bool {
    let moved = (end - start).abs();
    moved.x >= LEAST_BUSH_MOVE || moved.z >= LEAST_BUSH_MOVE
}

pub(crate) fn push(
    pending: &mut PendingHits,
    target: HitTarget,
    damage_type: Option<u32>,
    amount: f32,
) {
    let Some(damage_type) = damage_type else {
        return;
    };
    let writer = WriterKey::Entity { key: target.key };
    let hit = Hit::new(amount, DamageSource::of(damage_type));
    pending.push(target, writer, hit, None);
}
