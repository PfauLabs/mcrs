#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClimbRule {
    Block,
    Wall,
    Never,
}
