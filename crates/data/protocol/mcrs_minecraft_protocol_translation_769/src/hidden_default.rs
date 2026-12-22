pub(crate) struct Modifier {
    pub(crate) attribute: &'static str,
    pub(crate) id: &'static str,
    pub(crate) amount: f64,
    pub(crate) operation: &'static str,
    pub(crate) slot: &'static str,
}

pub(crate) enum HiddenValue {
    Modifiers(&'static [Modifier]),
    Song(&'static str),
}

pub(crate) struct HiddenDefault {
    pub(crate) item: u32,
    pub(crate) component: &'static str,
    pub(crate) value: HiddenValue,
}
