use crate::ItemComponent;

pub trait Neutral: ItemComponent + 'static {
    const NEUTRAL: &'static Self;
}
