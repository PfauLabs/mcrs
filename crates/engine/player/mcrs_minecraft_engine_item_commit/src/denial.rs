use mcrs_minecraft_engine_item::RequestSource;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Denial {
    pub source: RequestSource,
    pub code: u16,
}
