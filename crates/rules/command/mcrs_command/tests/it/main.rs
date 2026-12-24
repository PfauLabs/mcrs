#![cfg(test)]

mod alloc_free;
mod exec;
mod parse;
mod suggest;

use mcrs_command::ArgumentSet;
use mcrs_command_graph::{
    ArgumentHandle, Contains, Graph, GraphBuilder, Node, NodeId, Requirement,
};
use mcrs_command_reader::{Argument, BoolArgument, IntegerArgument, Reader, StringArgument};
use mcrs_command_syntax::{SuggestionBuilder, SyntaxError};
use std::convert::Infallible;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Level(pub u8);

impl Requirement<u8> for Level {
    fn test(&self, source: &u8) -> bool {
        *source >= self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TestArgument {
    Bool(BoolArgument),
    Integer(IntegerArgument),
    String(StringArgument),
}

impl From<IntegerArgument> for TestArgument {
    fn from(value: IntegerArgument) -> Self {
        TestArgument::Integer(value)
    }
}

impl From<StringArgument> for TestArgument {
    fn from(value: StringArgument) -> Self {
        TestArgument::String(value)
    }
}

impl From<BoolArgument> for TestArgument {
    fn from(value: BoolArgument) -> Self {
        TestArgument::Bool(value)
    }
}

impl Contains<IntegerArgument> for TestArgument {
    fn get(&self) -> Option<&IntegerArgument> {
        match self {
            TestArgument::Integer(argument) => Some(argument),
            _ => None,
        }
    }
}

impl Contains<StringArgument> for TestArgument {
    fn get(&self) -> Option<&StringArgument> {
        match self {
            TestArgument::String(argument) => Some(argument),
            _ => None,
        }
    }
}

impl ArgumentSet<u8> for TestArgument {
    type Error = Infallible;

    fn check(
        &self,
        input: &str,
        start: usize,
        source: &mut u8,
    ) -> Result<usize, SyntaxError<Infallible>> {
        let mut reader = Reader::at(input, start);
        match self {
            TestArgument::Bool(argument) => argument.parse(&mut reader, source).map(drop),
            TestArgument::Integer(argument) => argument.parse(&mut reader, source).map(drop),
            TestArgument::String(argument) => argument.parse(&mut reader, source).map(drop),
        }?;
        Ok(reader.cursor())
    }
}

pub fn argument_of<T>(graph: &TestGraph, handle: ArgumentHandle<T>) -> Option<&T>
where
    TestArgument: Contains<T>,
{
    graph.node(handle.node())?.argument()?.get()
}

pub fn suggest_type(_: NodeId, node: &TestNode, builder: &mut SuggestionBuilder<'_, '_, ()>) {
    if let Some(TestArgument::Bool(_)) = node.argument() {
        BoolArgument::suggest(builder);
    }
}

pub type TestNode = Node<TestArgument, Level, u32>;
pub type TestGraph = Graph<TestArgument, Level, u32>;
pub type Builder = GraphBuilder<TestArgument, Level, u32>;

pub const OPEN: Level = Level(0);
pub const OP: Level = Level(2);

pub fn executable_literal(builder: &mut Builder, parent: NodeId, name: &str) -> NodeId {
    let node = builder.literal(parent, name, OPEN).unwrap();
    builder.executes(node, 0).unwrap();
    node
}
