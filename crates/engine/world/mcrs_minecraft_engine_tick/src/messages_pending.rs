use bevy_ecs::message::{Message, Messages};
use bevy_ecs::system::Res;

pub fn messages_pending<M: Message>(messages: Res<Messages<M>>) -> bool {
    !messages.is_empty()
}
