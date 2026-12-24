use mcrs_minecraft_entity_key::mix;
use uuid::{Builder, Uuid};

use crate::content::PlaceId;

pub(crate) fn of_text(place: PlaceId) -> Uuid {
    made([1, place.0, 0, 0])
}

pub(crate) fn of_player(place: PlaceId, player: Uuid) -> Uuid {
    let (high, low) = player.as_u64_pair();
    made([2, place.0, high, low])
}

pub(crate) fn of_blank(column: usize, row: usize) -> Uuid {
    made([3, column as u64, row as u64, 0])
}

fn made(words: [u64; 4]) -> Uuid {
    let lane = |seed: u64| words.iter().fold(seed, |hash, word| mix(hash ^ word));
    let bits = u128::from(lane(1)) << 64 | u128::from(lane(2));
    Builder::from_custom_bytes(bits.to_be_bytes()).into_uuid()
}
