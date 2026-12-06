#![no_std]

extern crate alloc;

mod argument;
mod argument_handle;
mod argument_set;
mod build_error;
mod contains;
mod context_view;
mod error;
mod exec;
mod fork_mode;
mod graph;
mod graph_builder;
mod node;
mod node_id;
mod node_kind;
mod parse;
mod reader;
mod requirement;
mod span;
mod suggest;
mod usage;

pub use argument::{
    Argument, BoolArgument, DoubleArgument, FloatArgument, IntegerArgument, LongArgument,
    NumberArgument, StringArgument,
};
pub use argument_handle::ArgumentHandle;
pub use argument_set::ArgumentSet;
pub use build_error::BuildError;
pub use contains::Contains;
pub use context_view::{ContextView, SuggestionParent};
pub use error::{ErrorKind, LibraryError, SyntaxError};
pub use exec::{
    Chain, End, Executor, Failure, Limits, Resume, SourceLists, Stage, execute, resume,
};
pub use fork_mode::ForkMode;
pub use graph::Graph;
pub use graph_builder::GraphBuilder;
pub use node::Node;
pub use node_id::NodeId;
pub use node_kind::NodeKind;
pub use parse::{ParseResult, ParseScratch};
pub use reader::{Reader, SEPARATOR, StringValue, is_whitespace};
pub use requirement::Requirement;
pub use span::{Span, StringSpan};
pub use suggest::{
    Suggestion, SuggestionBuilder, SuggestionList, SuggestionText, eq_ignore_case, recycle,
    starts_with_ignore_case,
};
pub use usage::{Presence, UsageDepth};
