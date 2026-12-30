use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::message::Messages;
use bevy_ecs::query::With;
use bevy_ecs::query::Without;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Commands;
use bevy_ecs::system::In;
use bevy_ecs::system::Local;
use bevy_ecs::system::ParamSet;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use bevy_ecs::world::World;
use glam::DVec3;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_health::Health;
use mcrs_minecraft_engine_item::Dropped;
use mcrs_minecraft_engine_item::ItemCommandsExt;
use mcrs_minecraft_engine_item::StackCommandsExt;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_player_state::PlayerShape;
use mcrs_minecraft_engine_session::Owner as PlayerOwner;
use mcrs_minecraft_engine_slot_gate::GateQuery;
use mcrs_minecraft_engine_slot_gate::SlotPolicy;
use mcrs_minecraft_engine_slots::Selected;
use mcrs_minecraft_engine_slots::SlotChanged;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_inventory_player::INVENTORY_SLOTS;
use mcrs_minecraft_inventory_player::Slot;
use mcrs_minecraft_inventory_player::Stacking;
use mcrs_minecraft_inventory_player::insert;
use mcrs_minecraft_inventory_transaction::Filter;
use mcrs_minecraft_item_entity::ItemEntity;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::Damage;

use crate::Collect;
use crate::ItemCollector;
use crate::Owner;
use crate::PickedUp;
use crate::max_count::max_count;
use crate::merge_items::ITEM_SIZE;
use crate::step_items::Stepped;

#[derive(Resource, Debug, Default)]
pub(crate) struct Claimed(Vec<Entity>);

#[derive(Clone, Copy, Debug)]
pub(crate) struct Collector {
    uuid: u128,
    entity: Entity,
    reach: Aabb,
    mode: Collect,
}

type PlayerParts = (
    Entity,
    &'static EntityUuid,
    &'static Transform,
    PlayerShape,
    Option<&'static PlayerGameMode>,
    Option<&'static Health>,
);

fn player_mode(game_mode: Option<&PlayerGameMode>, health: Option<&Health>) -> Option<Collect> {
    if !health.is_none_or(Health::has_health) {
        return None;
    }
    match game_mode.map_or(GameMode::Survival, |mode| mode.0) {
        GameMode::Survival | GameMode::Adventure => Some(Collect::Survival),
        GameMode::Creative => Some(Collect::Creative),
        GameMode::Spectator => None,
    }
}

pub(crate) fn collect_items(
    mut commands: Commands,
    stepped: Res<Stepped>,
    items: Query<(&ItemEntity, &Transform, Option<&Owner>)>,
    players: Query<PlayerParts, (With<Player>, With<PlayerOwner>)>,
    others: Query<(Entity, &ItemCollector), Without<Player>>,
    mut claimed: ResMut<Claimed>,
    mut sorted: Local<Vec<Collector>>,
) {
    claimed.0.clear();
    sorted.clear();
    sorted.extend(players.iter().filter_map(
        |(entity, uuid, transform, shape, game_mode, health)| {
            Some(Collector {
                uuid: uuid.as_u128(),
                entity,
                reach: pickup_box(shape.bounds(transform.translation), None),
                mode: player_mode(game_mode, health)?,
            })
        },
    ));
    sorted.extend(others.iter().map(|(entity, collector)| Collector {
        uuid: collector.uuid,
        entity,
        reach: pickup_box(collector.bounds, collector.vehicle),
        mode: collector.mode,
    }));
    sorted.sort_unstable_by_key(|collector| (collector.uuid, collector.entity));
    for stepped in &stepped.0 {
        let Ok((item, transform, owner)) = items.get(stepped.stack) else {
            continue;
        };
        let bounds = Aabb::of_entity(transform.translation, ITEM_SIZE, ITEM_SIZE);
        let owner = owner.map(|owner| owner.0);
        for &collector in &sorted {
            if item.can_be_picked_up_by(owner, collector.uuid)
                && collector.reach.intersects(&bounds)
            {
                let stack = stepped.stack;
                commands.queue(move |world: &mut World| {
                    if world.get_entity(stack).is_err()
                        || world.resource::<Claimed>().0.contains(&stack)
                    {
                        return;
                    }
                    let offer = Offer {
                        stack,
                        collector: collector.entity,
                        mode: collector.mode,
                        refused: refused_slots(world, stack, collector.entity),
                    };
                    if let Err(error) = world.run_system_cached_with(pick_up, offer) {
                        tracing::error!(%error, "the pickup of an item entity did not run");
                    }
                });
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Offer {
    stack: Entity,
    collector: Entity,
    mode: Collect,
    refused: u64,
}

fn refuses(refused: u64, index: u16) -> bool {
    refused
        .checked_shr(u32::from(index))
        .is_some_and(|bits| bits & 1 == 1)
}

fn refused_slots(world: &World, stack: Entity, collector: Entity) -> u64 {
    let Some(policy) = world.get::<SlotPolicy>(collector) else {
        return 0;
    };
    (0..INVENTORY_SLOTS)
        .filter(|&index| {
            let query = GateQuery {
                slot: SlotRef {
                    holder: collector,
                    index,
                },
                actor: collector,
                stack,
            };
            policy.access(index).place.answer(world, &query) == Filter::Refuses
        })
        .fold(0, |mask, index| {
            mask | 1_u64.checked_shl(u32::from(index)).unwrap_or(0)
        })
}

fn pick_up(
    In(offer): In<Offer>,
    mut commands: Commands,
    collectors: Query<(&Slots, Option<&Selected>)>,
    dropped: Query<&MotionId, With<Dropped>>,
    mut stacks: ParamSet<(Stacks, Query<&mut Count>)>,
    mut picked: MessageWriter<PickedUp>,
    mut claimed: ResMut<Claimed>,
    mut changes: Option<ResMut<Messages<SlotChanged>>>,
) {
    if claimed.0.contains(&offer.stack) {
        return;
    }
    let (Ok((slots, selected)), Ok(id)) =
        (collectors.get(offer.collector), dropped.get(offer.stack))
    else {
        return;
    };
    let reader = stacks.p0();
    let Some(count) = reader.count(offer.stack).map(Count::get) else {
        return;
    };
    let max = max_count(&reader, offer.stack);
    let damage: Option<Damage> = reader.view(offer.stack).and_then(|view| Holds::get(&view));
    let stacking = if damage.is_some_and(|damage| damage.0 > 0) {
        Stacking::Alone
    } else {
        Stacking::Stacks
    };
    let slot = |index: u16| match slots.get(usize::from(index)) {
        _ if refuses(offer.refused, index) => Slot::Other,
        None if usize::from(index) < slots.len() => Slot::Empty,
        Some(held) if reader.mergeable(offer.stack, held) => {
            let held_count = reader.count(held).map_or(max, Count::get);
            Slot::Alike {
                room: max.saturating_sub(held_count),
            }
        }
        _ => Slot::Other,
    };
    let mut merges = Vec::new();
    let end = insert(
        count,
        max,
        stacking,
        selected.map_or(0, |selected| selected.0),
        slot,
        |index, moved| merges.push((index, moved)),
    );
    let stays = match offer.mode {
        Collect::Survival => end.rest,
        Collect::Creative => 0,
    };
    if stays == count {
        return;
    }
    claimed.0.push(offer.stack);
    let mut counts = stacks.p1();
    merge_into(
        offer.collector,
        slots,
        counts.reborrow(),
        &merges,
        changes.as_deref_mut(),
    );
    let filled = end.empty.zip(Count::new(end.filled));
    match (filled, Count::new(end.rest)) {
        (Some((index, filled)), None) => {
            if let Ok(mut own) = counts.get_mut(offer.stack) {
                own.set_if_neq(filled);
            }
            commands.entity(offer.stack).put_at(offer.collector, index);
        }
        (Some((index, filled)), Some(rest)) => {
            if let Some(mut value) = stacks.p0().to_value(offer.stack) {
                value.set_count(filled);
                commands.spawn_stack(value).put_at(offer.collector, index);
            }
            keep_or_destroy(
                commands.reborrow(),
                stacks.p1(),
                offer.stack,
                rest,
                offer.mode,
            );
        }
        (None, Some(rest)) => {
            keep_or_destroy(
                commands.reborrow(),
                counts.reborrow(),
                offer.stack,
                rest,
                offer.mode,
            );
        }
        (None, None) => {
            commands.entity(offer.stack).despawn();
        }
    }
    picked.write(PickedUp {
        item: id.0,
        collector: offer.collector,
        count: count - stays,
    });
}

fn merge_into(
    holder: Entity,
    slots: &Slots,
    mut counts: Query<'_, '_, &mut Count>,
    merges: &[(u16, u8)],
    mut changes: Option<&mut Messages<SlotChanged>>,
) {
    for &(index, moved) in merges {
        if let Some(held) = slots.get(usize::from(index))
            && let Ok(mut held_count) = counts.get_mut(held)
            && let Some(next) = held_count.get().checked_add(moved).and_then(Count::new)
            && held_count.set_if_neq(next)
            && let Some(changes) = changes.as_deref_mut()
        {
            changes.write(SlotChanged {
                slot: SlotRef { holder, index },
            });
        }
    }
}

fn keep_or_destroy(
    mut commands: Commands<'_, '_>,
    mut counts: Query<'_, '_, &mut Count>,
    stack: Entity,
    rest: Count,
    mode: Collect,
) {
    if mode == Collect::Creative {
        commands.entity(stack).despawn();
    } else if let Ok(mut count) = counts.get_mut(stack) {
        *count = rest;
    }
}

#[must_use]
pub fn pickup_box(player: Aabb, vehicle: Option<Aabb>) -> Aabb {
    match vehicle {
        Some(vehicle) => Aabb::new(player.min.min(vehicle.min), player.max.max(vehicle.max))
            .inflate(DVec3::new(1.0, 0.0, 1.0)),
        None => player.inflate(DVec3::new(1.0, 0.5, 1.0)),
    }
}
