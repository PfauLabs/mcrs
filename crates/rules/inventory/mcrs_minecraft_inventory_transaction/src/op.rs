#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op<I, S> {
    Split {
        from: I,
        to: I,
        count: u8,
    },
    Merge {
        from: I,
        to: I,
    },
    Swap {
        left: I,
        right: I,
    },
    Drop {
        from: I,
        count: u8,
    },
    Set {
        slot: I,
        stack: Option<S>,
        count: u8,
    },
}

impl<I, S> Op<I, S> {
    #[must_use]
    pub fn and_then_stack<T>(self, stack_of: impl FnOnce(S) -> Option<T>) -> Op<I, T> {
        match self {
            Self::Split { from, to, count } => Op::Split { from, to, count },
            Self::Merge { from, to } => Op::Merge { from, to },
            Self::Swap { left, right } => Op::Swap { left, right },
            Self::Drop { from, count } => Op::Drop { from, count },
            Self::Set { slot, stack, count } => Op::Set {
                slot,
                stack: stack.and_then(stack_of),
                count,
            },
        }
    }
}
