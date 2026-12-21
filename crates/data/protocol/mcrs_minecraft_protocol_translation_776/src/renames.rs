use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_predicate_key::custom_stat_keys::CustomStat;
use mcrs_minecraft_protocol_layout::Layouts;

pub(crate) const COMPONENTS: [(DataComponentType, &str); 1] = [(
    DataComponentType::AttackAnimation,
    "minecraft:swing_animation",
)];

pub(crate) const CUSTOM_STATS: [(CustomStat, CustomStat); 1] =
    [(CustomStat::SleepInStrawBed, CustomStat::SleepInBed)];

pub(crate) fn older_component(older: &Layouts, newer: DataComponentType) -> Option<u32> {
    let name = COMPONENTS.iter().find(|row| row.0 == newer)?.1;
    let at = older
        .data_component_types?
        .names()
        .iter()
        .position(|known| *known == name)?;
    u32::try_from(at).ok()
}

pub(crate) fn newer_component(older: &Layouts, id: u32) -> Option<DataComponentType> {
    let name = older
        .data_component_types?
        .names()
        .get(usize::try_from(id).ok()?)?;
    COMPONENTS
        .iter()
        .find(|row| row.1 == *name)
        .map(|row| row.0)
}

pub(crate) fn older_name(newer: &str) -> Option<&'static str> {
    let key = DataComponentType::read(newer)?;
    COMPONENTS.iter().find(|row| row.0 == key).map(|row| row.1)
}
