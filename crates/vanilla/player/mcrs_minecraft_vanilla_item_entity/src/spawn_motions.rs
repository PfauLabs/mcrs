use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_ecs::query::Without;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Local;
use bevy_ecs::system::Populated;
use bevy_ecs::system::Res;
use glam::DVec3;
use mcrs_minecraft_collision_world::block_at;
use mcrs_minecraft_engine_dimension::EntityBirths;
use mcrs_minecraft_engine_entity_motion::{Body, LifelessStart, StartKind, spawn_server_body};
use mcrs_minecraft_engine_entity_motion_replication::Appearance;
use mcrs_minecraft_engine_entity_motion_replication::SpawnOrder;
use mcrs_minecraft_engine_item::Dropped;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_entity::EntityTypeData;
use mcrs_minecraft_entity_key::BirthSequences;
use mcrs_minecraft_entity_key::BirthSource;
use mcrs_minecraft_entity_key::KeyedStream;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_item_entity::ItemEntity;
use mcrs_minecraft_item_entity::Start;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_replication::SpawnLook;

use crate::spawn_requested::FixedKey;
use crate::wire_stack::wire_stack_of;
use mcrs_minecraft_vanilla_item_launch::Form;
use mcrs_minecraft_vanilla_item_launch::Launching;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Newcomer {
    sequence: Option<u64>,
    index: usize,
    stack: Entity,
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "writes the wire form of the stack of each new item entity into a reused buffer, only for entities that lack a motion state; the spawn packet owns the frame, so a patched stack whose frame does not fit inline is copied once"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(2))]
pub(crate) fn spawn_motions(
    mut commands: Commands,
    pending: Populated<
        (Entity, &Dropped, Option<&Launching>, Option<&FixedKey>),
        (With<Kind>, Without<Body>),
    >,
    births: EntityBirths,
    mut sequences: Local<BirthSequences>,
    mut stacks: Stacks,
    table: Res<ItemTable>,
    registries: Res<CurrentRegistries>,
    mut bytes: Local<Vec<u8>>,
    mut batch: Local<Vec<Newcomer>>,
) {
    if let Err(error) = StartKind::Lifeless.check(EntityType::Item) {
        tracing::error!(%error, "a dropped stack waits for its item entity");
        return;
    }
    batch.clear();
    for (index, (stack, _, launching, _)) in pending.iter().enumerate() {
        batch.push(Newcomer {
            sequence: launching.map(|launching| launching.sequence),
            index,
            stack,
        });
    }
    let names = RegistryNames::new(&registries, &table);
    batch.sort_unstable_by_key(|newcomer| (newcomer.sequence, newcomer.index));
    for newcomer in &batch {
        let Ok((stack, dropped, launching, fixed)) = pending.get(newcomer.stack) else {
            continue;
        };
        let Some(wire) = wire_stack_of(&mut stacks, &names, stack, &mut bytes) else {
            commands.entity(stack).despawn();
            continue;
        };
        let (source, form) = match launching {
            Some(launching) => (launching.source, launching.form),
            None => (
                BirthSource::Block(block_at(dropped.pos)),
                Form::Fixed(Start {
                    position: dropped.pos,
                    velocity: DVec3::ZERO,
                }),
            ),
        };
        let key = match fixed {
            Some(fixed) => fixed.0,
            None => births.born(&source, sequences.next(births.tick(), &source)),
        };
        let start = form.start(&KeyedStream::new(&key, births.tick()));
        let body = BodyState {
            position: start.position,
            velocity: start.velocity,
            ..BodyState::default()
        };
        let motion = (
            Age::new(0),
            Appearance {
                kind: &EntityTypeData::ITEM,
                look: SpawnLook::Item(wire),
            },
        );
        let mut entity = commands.entity(stack);
        entity.remove::<(Launching, FixedKey)>();
        match newcomer.sequence {
            Some(sequence) => entity.insert((motion, SpawnOrder(sequence))),
            None => entity.insert(motion),
        };
        if let Err(error) = spawn_server_body(
            entity.reborrow(),
            key,
            EntityType::Item,
            LifelessStart::new(body),
        ) {
            tracing::error!(%error, "an item entity gets no body");
        }
        entity.insert_if_new(ItemEntity::default());
    }
}
