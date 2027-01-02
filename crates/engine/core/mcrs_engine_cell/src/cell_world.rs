pub trait CellWorld: Send + 'static {
    type Input: Send + 'static;
    type Output: Send + 'static;

    fn tick(&mut self, input: Self::Input) -> Self::Output;
}
