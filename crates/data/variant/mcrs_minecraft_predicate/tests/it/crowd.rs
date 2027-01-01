use std::sync::LazyLock;

use glam::DVec3;
use mcrs_minecraft_block::definition::FluidState;
use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_predicate::ItemSubject;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_location_predicate::{LocationView, SmokeTable};
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_nbt::Compound;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_predicate::{ActiveEffect, EntityView, PredicateTables};
use mcrs_minecraft_registry_fixtures::{SWORD_TABLE, corpus, test_registries};
use mcrs_minecraft_resource_id::Id;
use mcrs_voxel::{BlockPos, BlockStateId};

#[derive(Clone, Default)]
pub struct Mob {
    pub entity_type: Option<Id<EntityType>>,
    pub position: Option<DVec3>,
    pub on_ground: Option<bool>,
    pub support: Option<BlockPos>,
    pub movement_position: Option<BlockPos>,
    pub movement: Option<DVec3>,
    pub fall_distance: Option<f64>,
    pub saved_data: Option<Compound>,
    pub burning: Option<bool>,
    pub pose: Option<Pose>,
    pub sprinting: Option<bool>,
    pub swimming: Option<bool>,
    pub in_water: Option<bool>,
    pub living: Option<bool>,
    pub fall_flying: Option<bool>,
    pub flying_ability: Option<bool>,
    pub baby: Option<bool>,
    pub effects: Vec<(Id<MobEffect>, ActiveEffect)>,
    pub tick_count: Option<u32>,
    pub vehicle: Option<usize>,
    pub passengers: Option<Vec<usize>>,
    pub attack_target: Option<usize>,
    pub team: Option<String>,
    pub tags: Option<Vec<String>>,
    pub equipment: Option<Vec<Worn>>,
    pub slots: Option<Vec<Held>>,
}

#[derive(Clone)]
pub struct Worn {
    pub slot: EquipmentSlot,
    pub stack: Option<ItemStack>,
}

#[derive(Clone)]
pub struct Held {
    pub slot: u16,
    pub stack: Option<ItemStack>,
}

static SMOKE: LazyLock<SmokeTable> =
    LazyLock::new(|| SmokeTable::bake(test_registries(), corpus()).expect("block tags"));

pub fn smoke() -> &'static SmokeTable {
    &SMOKE
}

pub fn tables() -> PredicateTables<'static> {
    PredicateTables::new(smoke(), &SWORD_TABLE)
}

fn subject(stack: Option<&ItemStack>) -> ItemSubject<'_> {
    match stack {
        Some(stack) => ItemSubject::from(stack),
        None => ItemSubject::Empty,
    }
}

#[derive(Default)]
pub struct Crowd {
    pub blocks: Vec<(BlockPos, BlockStateId)>,
    pub fluid: Option<FluidState>,
    pub block_light: Option<u8>,
    pub sky_light: Option<u8>,
    pub sky_light_level: Option<f32>,
    pub mobs: Vec<Mob>,
}

impl Crowd {
    fn mob(&self, entity: usize) -> &Mob {
        self.mobs.get(entity).expect("an entity of the crowd")
    }
}

impl EntityView for Crowd {
    type Entity = usize;

    fn entity_type(&self, entity: usize) -> Option<Id<EntityType>> {
        self.mob(entity).entity_type
    }

    fn position(&self, entity: usize) -> Option<DVec3> {
        self.mob(entity).position
    }

    fn is_on_ground(&self, entity: usize) -> Option<bool> {
        self.mob(entity).on_ground
    }

    fn support_position(&self, entity: usize) -> Option<BlockPos> {
        self.mob(entity).support
    }

    fn movement_position(&self, entity: usize) -> Option<BlockPos> {
        self.mob(entity).movement_position
    }

    fn reported_movement(&self, entity: usize) -> Option<DVec3> {
        self.mob(entity).movement
    }

    fn fall_distance(&self, entity: usize) -> Option<f64> {
        self.mob(entity).fall_distance
    }

    fn saved_data(&self, entity: usize, data: &mut Compound) -> bool {
        match &self.mob(entity).saved_data {
            Some(saved) => {
                data.merge(saved);
                true
            }
            None => false,
        }
    }

    fn is_burning(&self, entity: usize) -> Option<bool> {
        self.mob(entity).burning
    }

    fn pose(&self, entity: usize) -> Option<Pose> {
        self.mob(entity).pose
    }

    fn is_sprinting(&self, entity: usize) -> Option<bool> {
        self.mob(entity).sprinting
    }

    fn is_swimming(&self, entity: usize) -> Option<bool> {
        self.mob(entity).swimming
    }

    fn is_in_water(&self, entity: usize) -> Option<bool> {
        self.mob(entity).in_water
    }

    fn is_living(&self, entity: usize) -> Option<bool> {
        self.mob(entity).living
    }

    fn is_fall_flying(&self, entity: usize) -> Option<bool> {
        self.mob(entity).fall_flying
    }

    fn has_flying_ability(&self, entity: usize) -> Option<bool> {
        self.mob(entity).flying_ability
    }

    fn is_baby(&self, entity: usize) -> Option<bool> {
        self.mob(entity).baby
    }

    fn active_effect(&self, entity: usize, effect: Id<MobEffect>) -> Option<ActiveEffect> {
        self.mob(entity)
            .effects
            .iter()
            .find(|(kind, _)| *kind == effect)
            .map(|&(_, active)| active)
    }

    fn equipment(&self, entity: usize, slot: EquipmentSlot) -> Option<ItemSubject<'_>> {
        let worn = self.mob(entity).equipment.as_deref()?;
        let stack = worn.iter().find(|worn| worn.slot == slot);
        Some(subject(stack.and_then(|worn| worn.stack.as_ref())))
    }

    fn slot(&self, entity: usize, slot: u16) -> Option<ItemSubject<'_>> {
        let held = self.mob(entity).slots.as_deref()?;
        let held = held.iter().find(|held| held.slot == slot)?;
        Some(subject(held.stack.as_ref()))
    }

    fn tick_count(&self, entity: usize) -> Option<u32> {
        self.mob(entity).tick_count
    }

    fn vehicle(&self, entity: usize) -> Option<usize> {
        self.mob(entity).vehicle
    }

    fn passengers(&self, entity: usize) -> Option<impl Iterator<Item = usize>> {
        self.mob(entity)
            .passengers
            .as_deref()
            .map(|riders| riders.iter().copied())
    }

    fn attack_target(&self, entity: usize) -> Option<usize> {
        self.mob(entity).attack_target
    }

    fn team(&self, entity: usize) -> Option<&str> {
        self.mob(entity).team.as_deref()
    }

    fn has_scoreboard_tag(&self, entity: usize, tag: &str) -> Option<bool> {
        self.mob(entity)
            .tags
            .as_deref()
            .map(|tags| tags.iter().any(|held| held == tag))
    }
}

impl LocationView for Crowd {
    fn block_state(&self, pos: BlockPos) -> Option<BlockStateId> {
        self.blocks
            .iter()
            .find(|(at, _)| *at == pos)
            .map(|&(_, state)| state)
    }

    fn fluid_state(&self, pos: BlockPos) -> Option<FluidState> {
        self.is_loaded(pos).then(|| {
            self.fluid.unwrap_or(FluidState {
                fluid: Fluid::Empty.id(),
                level: 0,
                source: false,
            })
        })
    }

    fn block_light(&self, pos: BlockPos) -> Option<u8> {
        self.block_light.filter(|_| self.is_loaded(pos))
    }

    fn sky_light(&self, pos: BlockPos) -> Option<u8> {
        self.sky_light.filter(|_| self.is_loaded(pos))
    }

    fn sky_light_level(&self) -> Option<f32> {
        self.sky_light_level
    }
}

pub fn nested_mobs(base: Mob) -> Vec<Mob> {
    let rider = Mob {
        vehicle: Some(0),
        ..base.clone()
    };
    let mut mobs = vec![Mob {
        passengers: Some((1..=8).collect()),
        ..base
    }];
    mobs.extend((1..8).map(|_| rider.clone()));
    mobs.push(Mob {
        attack_target: Some(0),
        ..rider
    });
    mobs
}

pub fn alternate(levels: usize) -> String {
    let mut json = r#"{"targeted_entity": {}}"#.to_owned();
    for _ in 0..levels {
        json = format!(r#"{{"vehicle": {{"passenger": {json}}}, "targeted_entity": {{}}}}"#);
    }
    format!(r#"{{"passenger": {json}}}"#)
}
