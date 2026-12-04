pub trait Sample: Sized {
    fn samples() -> Vec<Self>;

    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        Vec::new()
    }
}
