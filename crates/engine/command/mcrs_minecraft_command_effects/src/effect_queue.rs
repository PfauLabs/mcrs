use crate::worlds::Worlds;
use bevy_app::{App, Plugin};
use bevy_ecs::resource::Resource;
use bevy_ecs::world::World;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug)]
pub struct QueuedEffect {
    pub apply: fn(&mut Worlds<'_>),
    pub(crate) discard: fn(&mut World),
}

impl QueuedEffect {
    pub(crate) fn of<E: Send + Sync + 'static>() -> Self {
        Self {
            apply: apply_next::<E>,
            discard: discard_next::<E>,
        }
    }
}

#[derive(Resource)]
pub struct EffectQueue<E: Send + Sync + 'static> {
    pub(crate) values: VecDeque<E>,
    apply: fn(&mut Worlds<'_>, E),
}

fn apply_next<E: Send + Sync + 'static>(worlds: &mut Worlds<'_>) {
    let next = worlds
        .world_mut()
        .get_resource_mut::<EffectQueue<E>>()
        .and_then(|mut queue| Some((queue.apply, queue.values.pop_front()?)));
    if let Some((apply, effect)) = next {
        apply(worlds, effect);
    } else {
        tracing::error!("a command effect is not in the queue of its world");
    }
}

fn discard_next<E: Send + Sync + 'static>(world: &mut World) {
    if let Some(mut queue) = world.get_resource_mut::<EffectQueue<E>>() {
        queue.values.pop_front();
    }
}

pub(crate) struct EffectPlugin<E> {
    pub(crate) apply: fn(&mut Worlds<'_>, E),
}

impl<E> Clone for EffectPlugin<E> {
    fn clone(&self) -> Self {
        Self { apply: self.apply }
    }
}

impl<E: Send + Sync + 'static> Plugin for EffectPlugin<E> {
    fn build(&self, app: &mut App) {
        app.insert_resource(EffectQueue {
            values: VecDeque::new(),
            apply: self.apply,
        });
    }

    fn is_unique(&self) -> bool {
        false
    }
}
