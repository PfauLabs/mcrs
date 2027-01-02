use mcrs_minecraft_random_tick::{GameTick, SequenceClock, SubTick};
use mcrs_minecraft_simulation_queue::{
    BlockEvent, DrainEnd, Drained, EventQueue, Queued, QueuedEvent,
};
use mcrs_voxel::{BlockPos, SectionPos};

const A: u16 = 10;
const P: BlockPos = BlockPos::new(0, 64, 0);
const Q: BlockPos = BlockPos::new(0, 80, 0);

struct Shard {
    clock: SequenceClock,
    queue: EventQueue<u16>,
}

impl Shard {
    fn new() -> Self {
        Self {
            clock: SequenceClock::new(),
            queue: EventQueue::new(),
        }
    }

    fn queue(&mut self, pos: BlockPos, a: i32, b: i32) -> Queued {
        let sequence = self.clock.stamp(GameTick(1));
        self.queue.queue(QueuedEvent {
            sequence,
            event: BlockEvent {
                pos,
                block: A,
                a,
                b,
            },
        })
    }
}

type Delivered = (BlockPos, i32, i32);

fn delivered(event: QueuedEvent<u16>) -> Delivered {
    (event.event.pos, event.event.a, event.event.b)
}

fn drain<E>(queue: &mut EventQueue<u16>, bound: u32, eligible: E) -> (Vec<Delivered>, DrainEnd)
where
    E: Fn(SectionPos) -> bool,
{
    let mut out = Vec::new();
    loop {
        match queue.next_eligible(bound, &eligible) {
            Drained::Event(event) => out.push(delivered(event)),
            Drained::Done(end) => return (out, end),
        }
    }
}

fn not_in(pos: BlockPos) -> impl Fn(SectionPos) -> bool {
    move |section| section != SectionPos::from(pos)
}

#[test]
fn an_equal_pending_event_is_dropped_and_the_first_keeps_its_place() {
    let mut shard = Shard::new();
    let results =
        [(P, 1, 0), (Q, 0, 0), (P, 1, 0), (P, 2, 0)].map(|(pos, a, b)| shard.queue(pos, a, b));
    assert_eq!(
        results,
        [
            Queued::Accepted,
            Queued::Accepted,
            Queued::Duplicate,
            Queued::Accepted
        ]
    );
    let (out, _) = drain(&mut shard.queue, u32::MAX, |_| true);
    assert_eq!(out, [(P, 1, 0), (Q, 0, 0), (P, 2, 0)]);
}

#[test]
fn events_queued_during_the_drain_are_delivered_in_the_same_drain() {
    let mut shard = Shard::new();
    shard.queue(P, 0, 0);
    let mut out = Vec::new();
    while let Drained::Event(event) = shard.queue.next_eligible(u32::MAX, |_| true) {
        out.push(event.event.pos);
        if out.len() == 1 {
            shard.queue(Q, 0, 0);
            assert_eq!(shard.queue(P, 0, 0), Queued::Accepted);
        }
    }
    assert_eq!(out, [P, Q, P]);
    assert_eq!(
        drain(&mut shard.queue, u32::MAX, |_| true),
        (Vec::new(), DrainEnd::default())
    );
}

#[test]
fn deferred_events_wait_in_order_and_precede_later_ones() {
    let mut shard = Shard::new();
    shard.queue(Q, 1, 0);
    shard.queue(P, 0, 0);
    shard.queue(Q, 2, 0);

    let (out, end) = drain(&mut shard.queue, u32::MAX, not_in(Q));
    assert_eq!((out, end.deferred), (vec![(P, 0, 0)], 2));
    assert_eq!(shard.queue(Q, 1, 0), Queued::Duplicate);
    shard.queue(P, 3, 0);

    let (out, _) = drain(&mut shard.queue, u32::MAX, |_| true);
    assert_eq!(out, [(Q, 1, 0), (Q, 2, 0), (P, 3, 0)]);
}

#[test]
fn a_bounded_drain_leaves_the_rest_in_order_behind_the_deferred() {
    let mut shard = Shard::new();
    shard.queue(Q, 0, 0);
    for a in 1..=5 {
        shard.queue(P, a, 0);
    }
    let (out, end) = drain(&mut shard.queue, 3, not_in(Q));
    assert_eq!(out, [(P, 1, 0), (P, 2, 0), (P, 3, 0)]);
    assert_eq!(
        end,
        DrainEnd {
            deferred: 1,
            left_by_bound: 2
        }
    );
    let (out, end) = drain(&mut shard.queue, 3, |_| true);
    assert_eq!(out, [(Q, 0, 0), (P, 4, 0), (P, 5, 0)]);
    assert_eq!(end, DrainEnd::default());
}

#[test]
fn events_waiting_on_a_section_never_hold_back_the_deliverable_ones() {
    let mut shard = Shard::new();
    for a in 0..4 {
        shard.queue(Q, a, 0);
    }
    shard.queue(P, 9, 0);
    let (out, end) = drain(&mut shard.queue, 2, not_in(Q));
    assert_eq!(out, [(P, 9, 0)]);
    assert_eq!(end.deferred, 4);
    let (out, _) = drain(&mut shard.queue, 2, not_in(Q));
    assert!(out.is_empty());
    let (out, _) = drain(&mut shard.queue, u32::MAX, |_| true);
    assert_eq!(out, [(Q, 0, 0), (Q, 1, 0), (Q, 2, 0), (Q, 3, 0)]);
}

fn event(pos: BlockPos, a: i32, sequence: SubTick) -> QueuedEvent<u16> {
    QueuedEvent {
        sequence,
        event: BlockEvent {
            pos,
            block: A,
            a,
            b: 0,
        },
    }
}

#[test]
fn an_event_with_a_stamp_older_than_the_tail_is_delivered_first() {
    let mut shard = Shard::new();
    shard.clock.stamp(GameTick(1));
    shard.queue(P, 1, 0);
    shard.queue(Q, 2, 0);
    let older = event(Q, 0, SubTick::runtime(GameTick(1), 0));
    assert_eq!(shard.queue.queue(older), Queued::Accepted);
    let (out, _) = drain(&mut shard.queue, u32::MAX, |_| true);
    assert_eq!(out, [(Q, 0, 0), (P, 1, 0), (Q, 2, 0)]);
}

fn stamp(counter: u32) -> SubTick {
    SubTick::runtime(GameTick(1), counter)
}

fn drained_once_past_q(
    events: [(BlockPos, i32); 4],
    bound: u32,
) -> (EventQueue<u16>, QueuedEvent<u16>) {
    let mut queue = EventQueue::new();
    for (pos, a) in events {
        queue.queue(event(pos, a, stamp(a as u32)));
    }
    let Drained::Event(first) = queue.next_eligible(bound, not_in(Q)) else {
        panic!("P's first event is deliverable");
    };
    (queue, first)
}

#[test]
fn an_event_queued_in_the_middle_of_a_drain_keeps_its_bound_and_deferrals() {
    let (mut queue, first) = drained_once_past_q([(Q, 0), (P, 1), (P, 2), (P, 3)], 3);
    queue.queue(event(P, 9, stamp(9)));

    let mut out = vec![delivered(first)];
    let end = loop {
        match queue.next_eligible(3, not_in(Q)) {
            Drained::Event(event) => out.push(delivered(event)),
            Drained::Done(end) => break end,
        }
    };
    assert_eq!(out, [(P, 1, 0), (P, 2, 0), (P, 3, 0)]);
    assert_eq!(
        end,
        DrainEnd {
            deferred: 1,
            left_by_bound: 1
        }
    );
    let (out, _) = drain(&mut queue, u32::MAX, |_| true);
    assert_eq!(out, [(Q, 0, 0), (P, 9, 0)]);
}

#[test]
fn drains_deliver_in_stamp_order_with_ties_in_queue_order() {
    let mut seed = 0x9e37_79b9_u32;
    let mut next = move |bound: u32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 16) % bound
    };
    for _ in 0..200 {
        let mut queue = EventQueue::new();
        let mut model: Vec<(u32, i32, i32)> = Vec::new();
        let mut serial = 0;
        for _ in 0..24 {
            let section = next(2);
            let stamp_counter = next(4) * 2 + section;
            let pos = if section == 0 { P } else { Q };
            serial += 1;
            queue.queue(QueuedEvent {
                sequence: stamp(stamp_counter),
                event: BlockEvent {
                    pos,
                    block: A,
                    a: i32::try_from(stamp_counter).unwrap(),
                    b: serial,
                },
            });
            model.push((stamp_counter, serial, section as i32));
        }
        model.sort_by_key(|&(stamp, _, _)| stamp);
        let blocked = next(2);
        let bound = next(30) + 1;
        let blocked_pos = if blocked == 0 { P } else { Q };
        let (first, _) = drain(&mut queue, bound, not_in(blocked_pos));
        let eligible: Vec<_> = model
            .iter()
            .filter(|&&(_, _, section)| section != blocked as i32)
            .collect();
        let expected_first: Vec<_> = eligible
            .iter()
            .take(bound as usize)
            .map(|&&(stamp, serial, _)| (stamp, serial))
            .collect();
        let got_first: Vec<_> = first
            .iter()
            .map(|&(_, a, b)| (u32::try_from(a).unwrap(), b))
            .collect();
        assert_eq!(got_first, expected_first);
        let (rest, _) = drain(&mut queue, u32::MAX, |_| true);
        let got_rest: Vec<_> = rest
            .iter()
            .map(|&(_, a, b)| (u32::try_from(a).unwrap(), b))
            .collect();
        let mut expected_rest: Vec<_> = model
            .iter()
            .map(|&(stamp, serial, _)| (stamp, serial))
            .filter(|key| !expected_first.contains(key))
            .collect();
        expected_rest.sort_by_key(|&(stamp, _)| stamp);
        assert_eq!(got_rest, expected_rest);
    }
}
