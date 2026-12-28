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
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion::{BodyStart, Contacts, spawn_server_entity};
use mcrs_minecraft_engine_entity_motion_replication::Appearance;
use mcrs_minecraft_engine_entity_motion_replication::SpawnOrder;
use mcrs_minecraft_engine_item::Dropped;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_entity_key::BirthSequences;
use mcrs_minecraft_entity_key::BirthSource;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::KeyedStream;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_item_entity::ItemEntity;
use mcrs_minecraft_item_entity::Start;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_registries::registry_names::SetForm;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_replication::SpawnLook;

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
        (Entity, &Transform, Option<&Launching>, Option<&EntityUuid>),
        (With<Dropped>, With<Kind>, Without<Contacts>),
    >,
    births: EntityBirths,
    mut sequences: Local<BirthSequences>,
    mut stacks: Stacks,
    table: Res<ItemTable>,
    registries: Res<CurrentRegistries>,
    form: Option<Res<SetForm>>,
    mut bytes: Local<Vec<u8>>,
    mut batch: Local<Vec<Newcomer>>,
) {
    batch.clear();
    for (index, (stack, _, launching, _)) in pending.iter().enumerate() {
        batch.push(Newcomer {
            sequence: launching.map(|launching| launching.sequence),
            index,
            stack,
        });
    }
    let names = RegistryNames::new(&registries, &table)
        .in_form(form.as_deref().copied().unwrap_or_default());
    batch.sort_unstable_by_key(|newcomer| (newcomer.sequence, newcomer.index));
    for newcomer in &batch {
        let Ok((stack, placed, launching, requested)) = pending.get(newcomer.stack) else {
            continue;
        };
        let Some(wire) = wire_stack_of(&mut stacks, &names, stack, &mut bytes) else {
            commands.entity(stack).despawn();
            continue;
        };
        let (source, form) = match launching {
            Some(launching) => (launching.source, launching.form),
            None => (
                BirthSource::Block(block_at(placed.translation)),
                Form::Fixed(Start {
                    position: placed.translation,
                    velocity: DVec3::ZERO,
                }),
            ),
        };
        let key = match requested {
            Some(&key) => key,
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
                look: SpawnLook::Item(wire),
            },
        );
        let mut entity = commands.entity(stack);
        entity.remove::<Launching>();
        match newcomer.sequence {
            Some(sequence) => entity.insert((motion, SpawnOrder(sequence))),
            None => entity.insert(motion),
        };
        spawn_server_entity(
            entity.reborrow(),
            key,
            EntityType::Item,
            BodyStart::new(body),
        );
        entity.insert_if_new(ItemEntity::default());
    }
}
