use core::num::NonZeroU32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LimitSetting<T> {
    Off,
    AtMost(T),
}

impl<T> LimitSetting<T> {
    pub fn limit(self) -> Option<T> {
        match self {
            Self::Off => None,
            Self::AtMost(limit) => Some(limit),
        }
    }

    pub(crate) fn parse(raw: &str, limit: impl FnOnce(&str) -> Option<T>) -> Option<Self> {
        if raw.eq_ignore_ascii_case("off") {
            return Some(Self::Off);
        }
        limit(raw).map(Self::AtMost)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RateSetting {
    pub at_once: NonZeroU32,
    pub seconds_for_one: NonZeroU32,
}

impl RateSetting {
    pub(crate) fn parse(raw: &str) -> Option<Self> {
        let (at_once, seconds_for_one) = raw.split_once('/')?;
        Some(Self {
            at_once: at_once.trim().parse().ok()?,
            seconds_for_one: seconds_for_one.trim().parse().ok()?,
        })
    }
}
