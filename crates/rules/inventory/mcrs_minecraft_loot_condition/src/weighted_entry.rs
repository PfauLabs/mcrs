#[derive(Debug, Clone, PartialEq)]
pub struct WeightedEntry<N> {
    pub weight: i32,
    pub data: N,
}
