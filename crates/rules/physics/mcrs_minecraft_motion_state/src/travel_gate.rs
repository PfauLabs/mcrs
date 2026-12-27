use crate::TravelState;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TravelGate {
    Saved,
    MarkerOrNoGravity,
}

impl TravelGate {
    #[must_use]
    pub fn state(self, saved: TravelState, marker: bool, no_gravity: bool) -> TravelState {
        match self {
            TravelGate::MarkerOrNoGravity if marker || no_gravity => TravelState::Closed,
            TravelGate::Saved | TravelGate::MarkerOrNoGravity => saved,
        }
    }
}
