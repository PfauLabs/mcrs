mod counting_allocator;

pub use counting_allocator::{
    CountingAllocator, ProcessTotals, allocations, largest_request, process_totals,
};
