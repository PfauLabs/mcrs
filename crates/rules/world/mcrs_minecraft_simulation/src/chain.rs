use crate::message::UpdateRequest;
use crate::output::StepReport;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_scheduled_tick::Kinds;
use mcrs_voxel::BlockPos;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChainLimit {
    Limited(u32),
    Unlimited,
}

impl ChainLimit {
    pub fn from_property(value: i32) -> Self {
        u32::try_from(value).map_or(Self::Unlimited, Self::Limited)
    }
}

pub(crate) fn neighbour(pos: BlockPos, direction: Direction) -> Option<BlockPos> {
    let normal = direction.normal();
    Some(BlockPos::new(
        pos.x.checked_add(normal.x)?,
        pos.y.checked_add(normal.y)?,
        pos.z.checked_add(normal.z)?,
    ))
}

pub(crate) struct Frame<K: Kinds> {
    pub(crate) request: UpdateRequest<K>,
    pub(crate) next: u8,
}

pub(crate) struct Chain<K: Kinds> {
    stack: Vec<Frame<K>>,
    added: Vec<UpdateRequest<K>>,
    count: u32,
    running: bool,
}

impl<K: Kinds> Default for Chain<K> {
    fn default() -> Self {
        Self {
            stack: Vec::new(),
            added: Vec::new(),
            count: 0,
            running: false,
        }
    }
}

impl<K: Kinds> Chain<K> {
    pub(crate) fn reset(&mut self) {
        self.stack.clear();
        self.added.clear();
        self.count = 0;
        self.running = false;
    }

    pub(crate) fn enter(&mut self) -> bool {
        let outermost = !self.running;
        self.running = true;
        outermost
    }

    pub(crate) fn seed(&mut self) {
        self.running = true;
        self.count = 0;
    }

    pub(crate) fn count_offer(
        &mut self,
        limit: ChainLimit,
        pos: BlockPos,
        report: &mut StepReport,
    ) -> bool {
        let (over, first_over) = match limit {
            ChainLimit::Limited(limit) => (self.count >= limit, self.count == limit),
            ChainLimit::Unlimited => (false, false),
        };
        self.count = self.count.saturating_add(1);
        if first_over {
            report.chain_overflows = report.chain_overflows.saturating_add(1);
            report.first_chain_overflow.get_or_insert(pos);
        }
        !over
    }

    pub(crate) fn add(&mut self, request: UpdateRequest<K>) {
        self.added.push(request);
    }

    pub(crate) fn end(&mut self) {
        self.count = 0;
        self.running = false;
    }

    pub(crate) fn next_frame(&mut self) -> Option<Frame<K>> {
        self.stack.extend(
            self.added
                .drain(..)
                .rev()
                .map(|request| Frame { request, next: 0 }),
        );
        self.stack.pop()
    }

    pub(crate) fn resume(&mut self, frame: Frame<K>) {
        self.stack.push(frame);
    }
}

pub(crate) fn next_direction(
    order: &[Direction; 6],
    skip: Option<Direction>,
    from: u8,
) -> Option<(Direction, u8)> {
    let mut index = from;
    loop {
        let direction = *order.get(usize::from(index))?;
        index = index.saturating_add(1);
        if Some(direction) != skip {
            return Some((direction, index));
        }
    }
}

pub(crate) fn has_direction_after(
    order: &[Direction; 6],
    skip: Option<Direction>,
    next: u8,
) -> bool {
    next_direction(order, skip, next).is_some()
}
