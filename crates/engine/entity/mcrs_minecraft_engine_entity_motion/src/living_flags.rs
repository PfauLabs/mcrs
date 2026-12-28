use mcrs_minecraft_collision_query::PushFlags;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_entity_tick::Liveness;

pub(crate) const fn liveness(dying: Option<&Dying>) -> Liveness {
    match dying {
        Some(_) => Liveness::Dying,
        None => Liveness::Alive,
    }
}

pub(crate) const fn living_flags(liveness: Liveness) -> PushFlags {
    match liveness {
        Liveness::Alive => PushFlags::PUSHABLE,
        Liveness::Dying => PushFlags::empty(),
    }
}
