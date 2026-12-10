use crate::context_param::ContextParam;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScoreTarget {
    Entity(ContextParam),
    Name(Box<str>),
}
