use alloc::boxed::Box;

#[derive(Clone, Debug, Default)]
pub enum Suggests<H> {
    #[default]
    Type,
    Strings(Box<[Box<str>]>),
    Source(H),
}
