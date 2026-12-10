use crate::shape::Word;
use crate::tape::TextTape;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Leaf<'a> {
    Unit,
    Bool(bool),
    Byte(u8),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    String(&'a str),
    Name(&'a str),
    Word(Word),
    Position { x: i32, y: i32, z: i32 },
    Bounds(Bounds),
    Text(TextTape<'a>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bounds {
    Int { min: Option<i32>, max: Option<i32> },
    Double { min: Option<f64>, max: Option<f64> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Header {
    Present,
    Absent,
    Entry(i32),
    Tag(i32),
    Case(u32),
}
