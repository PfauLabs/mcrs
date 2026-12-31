#![cfg(test)]
mod borrowed;
mod cost;
mod depth;
mod edits;
mod encoded_tree;
mod equality;
mod file;
mod network;
mod skip;
mod support;
mod tree;

#[global_allocator]
static ALLOCATOR: mcrs_test_alloc::CountingAllocator = mcrs_test_alloc::CountingAllocator;
