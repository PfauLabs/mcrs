use bevy_ecs::component::Component;
use mcrs_minecraft_protocol_field::Hand;

use crate::item_use::UseItemState;

const HELD_KEY_TICKS: u8 = 4;
const MAX_CLICKS: u8 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Step {
    MainTarget,
    MainItem,
    OffTarget,
    OffItem,
}

impl Step {
    pub(crate) const fn target(hand: Hand) -> Self {
        match hand {
            Hand::Main => Self::MainTarget,
            Hand::Off => Self::OffTarget,
        }
    }

    pub(crate) const fn item(hand: Hand) -> Self {
        match hand {
            Hand::Main => Self::MainItem,
            Hand::Off => Self::OffItem,
        }
    }

    pub(crate) const fn hand(self) -> Hand {
        match self {
            Self::MainTarget | Self::MainItem => Hand::Main,
            Self::OffTarget | Self::OffItem => Hand::Off,
        }
    }
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Click {
    last: Option<Step>,
    ticks_since_start: Option<u8>,
    held: bool,
    checked: Option<Hand>,
    claimed: bool,
    started_this_tick: u8,
}

impl Click {
    #[must_use]
    pub(crate) fn with_step(self, step: Step) -> Self {
        if self.last.is_some_and(|last| last < step) {
            return Self {
                last: Some(step),
                ..self
            };
        }
        Self {
            last: Some(step),
            ticks_since_start: Some(0),
            held: self.ticks_since_start == Some(HELD_KEY_TICKS),
            checked: None,
            claimed: false,
            started_this_tick: self.started_this_tick.saturating_add(1),
        }
    }

    #[must_use]
    pub(crate) const fn with_check(self, hand: Hand, claimed: bool) -> Self {
        Self {
            checked: Some(hand),
            claimed,
            ..self
        }
    }

    pub(crate) const fn is_over_limit(self) -> bool {
        self.started_this_tick > MAX_CLICKS
    }

    #[must_use]
    pub(crate) const fn after_server_tick(self) -> Self {
        Self {
            started_this_tick: 0,
            ..self
        }
    }

    pub(crate) const fn is_held(self) -> bool {
        self.held
    }

    pub(crate) fn answer(self, hand: Hand) -> Option<UseItemState> {
        if self.claimed {
            Some(UseItemState::Claimed)
        } else {
            (self.checked == Some(hand)).then_some(UseItemState::Open)
        }
    }

    #[must_use]
    pub(crate) fn after_client_tick(self) -> Self {
        Self {
            last: None,
            ticks_since_start: self
                .ticks_since_start
                .filter(|&ticks| ticks < HELD_KEY_TICKS)
                .map(|ticks| ticks + 1),
            ..self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn itu_clk_002_a_later_step_of_the_client_tick_continues_the_click() {
        use Step::{MainItem, MainTarget, OffItem, OffTarget};
        for (first, second, continues) in [
            (MainTarget, MainItem, true),
            (MainTarget, OffTarget, true),
            (MainItem, OffItem, true),
            (MainItem, MainItem, false),
            (MainItem, MainTarget, false),
            (OffItem, MainItem, false),
        ] {
            let claimed = Click::default()
                .with_step(first)
                .with_check(Hand::Main, true);
            assert_eq!(
                claimed.with_step(second).claimed,
                continues,
                "{first:?} then {second:?}"
            );
            assert!(
                !claimed.after_client_tick().with_step(second).claimed,
                "{first:?}, the end of the client tick, {second:?}"
            );
        }
    }

    #[test]
    fn itu_clk_004_a_click_4_client_ticks_after_the_last_one_is_held() {
        assert!(!Click::default().with_step(Step::MainItem).held);
        for (ticks, held) in [(1, false), (3, false), (4, true), (5, false), (400, false)] {
            let first = Click::default().with_step(Step::MainItem);
            let waited = (0..ticks).fold(first, |click, _| click.after_client_tick());
            let second = waited.with_step(Step::MainTarget);
            assert_eq!(second.held, held, "{ticks} client ticks");
            assert_eq!(
                second.with_step(Step::MainItem).held,
                held,
                "{ticks} client ticks"
            );
        }
    }
}
