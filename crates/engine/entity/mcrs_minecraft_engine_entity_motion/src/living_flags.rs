use mcrs_minecraft_collision_query::GridFlags;
use mcrs_minecraft_damage::Vitals;

pub(crate) fn living_flags(vitals: Option<&Vitals>) -> GridFlags {
    if vitals.is_none_or(Vitals::is_alive) {
        GridFlags::PUSHABLE
    } else {
        GridFlags::empty()
    }
}
