use mcrs_minecraft_mob_view::OrderId;
use mcrs_minecraft_mob_view::PathFailure;
use mcrs_minecraft_mob_view::PathOrder;
use mcrs_minecraft_mob_view::Progress;

#[cfg_attr(
    feature = "bevy",
    derive(bevy_ecs::component::Component),
    require(crate::PathWalk, crate::MobControl)
)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Navigation {
    command: Option<Command>,
    held: Option<HeldOrder>,
    ended: Option<EndedOrder>,
    last_id: OrderId,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Command {
    Go(HeldOrder),
    Stop,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct HeldOrder {
    pub(crate) id: OrderId,
    pub(crate) order: PathOrder,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct EndedOrder {
    id: OrderId,
    outcome: Progress,
}

impl Navigation {
    pub const fn go(&mut self, order: PathOrder) -> OrderId {
        let id = self.last_id.next();
        self.last_id = id;
        self.command = Some(Command::Go(HeldOrder { id, order }));
        id
    }

    pub const fn stop(&mut self) {
        self.command = Some(Command::Stop);
    }

    pub fn end(&mut self, id: OrderId) {
        if self.order().is_some_and(|(current, _)| current == id) {
            self.stop();
        }
    }

    #[must_use]
    pub const fn order(&self) -> Option<(OrderId, &PathOrder)> {
        match (&self.command, &self.held) {
            (Some(Command::Go(order)), _) | (None, Some(order)) => Some((order.id, &order.order)),
            _ => None,
        }
    }

    #[must_use]
    pub fn unchecked_order(&self) -> Option<(OrderId, &PathOrder)> {
        match &self.command {
            Some(Command::Go(next)) if !self.keeps_route(&next.order) => {
                Some((next.id, &next.order))
            }
            _ => None,
        }
    }

    pub fn answer_check(&mut self, id: OrderId, answer: Result<PathOrder, PathFailure>) {
        if self.unchecked_order().is_none_or(|(next, _)| next != id) {
            return;
        }
        match answer {
            Ok(order) => self.command = Some(Command::Go(HeldOrder { id, order })),
            Err(failure) => {
                if let Some(Command::Go(order)) = self.command.take() {
                    self.hold(order);
                    self.finish(Progress::Unreachable(failure));
                }
            }
        }
    }

    pub(crate) fn keeps_route(&self, next: &PathOrder) -> bool {
        self.held().is_some_and(|held| {
            held.target == next.target && held.reach == next.reach && held.length == next.length
        })
    }

    #[must_use]
    pub fn progress(&self, id: OrderId) -> Progress {
        if self.order().is_some_and(|(current, _)| current == id) {
            return Progress::Running;
        }
        self.ended
            .filter(|ended| ended.id == id)
            .map_or(Progress::Dropped, |ended| ended.outcome)
    }

    pub(crate) const fn take_command(&mut self) -> Option<Command> {
        self.command.take()
    }

    pub(crate) const fn held(&self) -> Option<&PathOrder> {
        match &self.held {
            Some(held) => Some(&held.order),
            None => None,
        }
    }

    pub(crate) const fn hold(&mut self, order: HeldOrder) {
        self.held = Some(order);
    }

    pub(crate) const fn drop_held(&mut self) {
        self.held = None;
    }

    pub(crate) fn finish(&mut self, outcome: Progress) {
        if let Some(HeldOrder { id, .. }) = self.held.take() {
            self.ended = Some(EndedOrder { id, outcome });
        }
    }
}
