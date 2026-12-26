use std::mem;

use flume::{TryRecvError, TrySendError};
#[cfg(not(target_family = "wasm"))]
use tokio::sync::oneshot;
use tokio::sync::watch;

use crate::ReceivedPacket;
use crate::traffic::{LinkState, update};

pub(crate) struct InboundSender {
    packets: flume::Sender<ReceivedPacket>,
    credits: flume::Receiver<usize>,
    queued: usize,
    limit: usize,
    waits: bool,
    link: watch::Sender<LinkState>,
    #[cfg(not(target_family = "wasm"))]
    receiver: Option<oneshot::Receiver<()>>,
}

pub(crate) enum Refused {
    Full(ReceivedPacket),
    Closed,
}

pub(crate) struct Closed;

pub(crate) struct InboundReceiver {
    packets: flume::Receiver<ReceivedPacket>,
    credits: Option<flume::Sender<usize>>,
    #[cfg(not(target_family = "wasm"))]
    _alive: Option<oneshot::Sender<()>>,
}

pub(crate) fn channel(
    capacity: usize,
    limit: usize,
    link: watch::Sender<LinkState>,
) -> (InboundSender, InboundReceiver) {
    let (packet_sender, packet_receiver) = flume::bounded(capacity);
    #[cfg(not(target_family = "wasm"))]
    let (alive, receiver) = oneshot::channel();
    let (credit_sender, credit_receiver) = flume::unbounded();
    (
        InboundSender {
            packets: packet_sender,
            credits: credit_receiver,
            queued: 0,
            limit,
            waits: false,
            link,
            #[cfg(not(target_family = "wasm"))]
            receiver: Some(receiver),
        },
        InboundReceiver {
            packets: packet_receiver,
            credits: Some(credit_sender),
            #[cfg(not(target_family = "wasm"))]
            _alive: Some(alive),
        },
    )
}

impl InboundSender {
    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn take_receiver(&mut self) -> Option<oneshot::Receiver<()>> {
        self.receiver.take()
    }

    fn fits(&self, bytes: usize) -> bool {
        self.queued == 0 || self.queued.saturating_add(bytes) <= self.limit
    }

    fn return_credit(&mut self, credit: usize) {
        self.queued = self.queued.saturating_sub(credit);
    }

    pub(crate) fn try_send(&mut self, packet: ReceivedPacket) -> Result<(), Refused> {
        let mut progressed = false;
        while let Ok(credit) = self.credits.try_recv() {
            self.return_credit(credit);
            progressed = true;
        }
        let bytes = packet.payload.len();
        let refused = if self.fits(bytes) {
            self.packets.try_send(packet)
        } else {
            Err(TrySendError::Full(packet))
        };
        match refused {
            Ok(()) => {
                self.queued = self.queued.saturating_add(bytes);
                if mem::take(&mut self.waits) {
                    update(&self.link, |link| link.reader_waits = false);
                }
                Ok(())
            }
            Err(TrySendError::Disconnected(_)) => Err(Refused::Closed),
            Err(TrySendError::Full(_)) if self.packets.is_disconnected() => Err(Refused::Closed),
            Err(TrySendError::Full(packet)) => {
                if !mem::replace(&mut self.waits, true) || progressed {
                    update(&self.link, LinkState::count_reader_wait);
                }
                Err(Refused::Full(packet))
            }
        }
    }

    pub(crate) async fn room(&mut self) -> Result<(), Closed> {
        let credit = self.credits.recv_async().await.map_err(|_| Closed)?;
        self.return_credit(credit);
        if self.waits {
            update(&self.link, LinkState::count_reader_wait);
        }
        Ok(())
    }
}

impl InboundReceiver {
    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn from_packets(packets: flume::Receiver<ReceivedPacket>) -> Self {
        Self {
            packets,
            credits: None,
            #[cfg(not(target_family = "wasm"))]
            _alive: None,
        }
    }

    pub(crate) fn is_closed(&self) -> bool {
        self.packets.is_disconnected()
    }

    pub(crate) fn has_input(&self) -> bool {
        !self.packets.is_empty() || self.is_closed()
    }

    pub(crate) fn try_recv(&mut self) -> Result<ReceivedPacket, TryRecvError> {
        let packet = self.packets.try_recv()?;
        if let Some(credits) = &self.credits
            && credits.try_send(packet.payload.len()).is_err()
        {
            self.credits = None;
        }
        Ok(packet)
    }
}

#[cfg(test)]
#[cfg(not(target_family = "wasm"))]
mod tests {
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    use std::sync::atomic::Ordering;
    use std::task::Context;
    use std::task::Poll;
    use std::task::Wake;
    use std::task::Waker;

    use bytes::Bytes;

    use super::*;
    use crate::Instant;

    impl InboundSender {
        async fn send(
            &mut self,
            mut packet: ReceivedPacket,
        ) -> Result<(), flume::SendError<ReceivedPacket>> {
            loop {
                match self.try_send(packet) {
                    Ok(()) => return Ok(()),
                    Err(Refused::Full(refused)) => packet = refused,
                    Err(Refused::Closed) => panic!("the receiver closed before the packet waited"),
                }
                if self.room().await.is_err() {
                    return Err(flume::SendError(packet));
                }
            }
        }
    }

    fn packet(id: i32, size: usize) -> ReceivedPacket {
        ReceivedPacket {
            timestamp: Instant::now(),
            id,
            payload: Bytes::from(vec![0; size]),
            verdict: None,
            sources: 1,
        }
    }

    fn poll<F: Future>(future: Pin<&mut F>) -> Poll<F::Output> {
        future.poll(&mut Context::from_waker(Waker::noop()))
    }

    fn send_now(sender: &mut InboundSender, packet: ReceivedPacket) {
        assert!(
            matches!(
                poll(Box::pin(sender.send(packet)).as_mut()),
                Poll::Ready(Ok(()))
            ),
            "the packet fits both queue bounds"
        );
    }

    #[derive(Default)]
    struct Woken(AtomicBool);

    impl Wake for Woken {
        fn wake(self: Arc<Self>) {
            self.0.store(true, Ordering::Relaxed);
        }
    }

    #[test]
    fn byte_budget_allows_the_exact_boundary_and_reclaims_dequeued_payloads() {
        let (mut sender, mut receiver) = channel(4, 8, watch::Sender::default());
        send_now(&mut sender, packet(1, 4));
        send_now(&mut sender, packet(2, 4));
        let mut pending = Box::pin(sender.send(packet(3, 1)));
        assert!(
            poll(pending.as_mut()).is_pending(),
            "the payload budget is full"
        );
        assert_eq!(receiver.try_recv().unwrap().id, 1);
        assert!(
            matches!(poll(pending.as_mut()), Poll::Ready(Ok(()))),
            "dequeue returns byte credit"
        );
        assert_eq!(receiver.try_recv().unwrap().id, 2);
        assert_eq!(receiver.try_recv().unwrap().id, 3);
    }

    #[test]
    fn oversized_packets_wait_for_an_empty_queue_and_admit_no_following_payload() {
        let (mut sender, mut receiver) = channel(4, 8, watch::Sender::default());
        send_now(&mut sender, packet(1, 4));
        {
            let mut oversized = Box::pin(sender.send(packet(2, 12)));
            assert!(
                poll(oversized.as_mut()).is_pending(),
                "an oversized frame must be alone"
            );
            assert_eq!(receiver.try_recv().unwrap().id, 1);
            assert!(
                matches!(poll(oversized.as_mut()), Poll::Ready(Ok(()))),
                "one legal large frame fits"
            );
        }
        let mut following = Box::pin(sender.send(packet(3, 1)));
        assert!(
            poll(following.as_mut()).is_pending(),
            "the large frame exhausts the budget"
        );
        assert_eq!(receiver.try_recv().unwrap().id, 2);
        assert!(
            matches!(poll(following.as_mut()), Poll::Ready(Ok(()))),
            "the large frame returned its credit"
        );
        assert_eq!(receiver.try_recv().unwrap().id, 3);
    }

    #[test]
    fn packet_capacity_still_bounds_empty_payloads() {
        let (mut sender, mut receiver) = channel(2, 8, watch::Sender::default());
        send_now(&mut sender, packet(1, 0));
        send_now(&mut sender, packet(2, 0));
        let mut pending = Box::pin(sender.send(packet(3, 0)));
        assert!(
            poll(pending.as_mut()).is_pending(),
            "empty packets still occupy queue slots"
        );
        assert_eq!(receiver.try_recv().unwrap().id, 1);
        assert!(
            matches!(poll(pending.as_mut()), Poll::Ready(Ok(()))),
            "dequeue frees a slot"
        );
        drop(pending);
        assert_eq!(receiver.try_recv().unwrap().id, 2);
        assert_eq!(receiver.try_recv().unwrap().id, 3);
        for id in 4..=5 {
            assert!(
                matches!(
                    poll(Box::pin(sender.send(packet(id, 8))).as_mut()),
                    Poll::Ready(Ok(()))
                ),
                "a drained burst preserves future byte credits"
            );
            assert_eq!(receiver.try_recv().unwrap().id, id);
        }
    }

    #[test]
    fn dropping_the_receiver_ends_sends_waiting_for_bytes_or_slots() {
        for size in [0, 8] {
            let (mut sender, receiver) = channel(1, 8, watch::Sender::default());
            send_now(&mut sender, packet(1, size));
            let mut pending = Box::pin(sender.send(packet(2, 1)));
            let woken = Arc::new(Woken::default());
            let waker = Waker::from(Arc::clone(&woken));
            assert!(
                pending
                    .as_mut()
                    .poll(&mut Context::from_waker(&waker))
                    .is_pending(),
                "the queue is full"
            );
            drop(receiver);
            assert!(
                woken.0.load(Ordering::Relaxed),
                "dropping the receiver wakes the blocked producer"
            );
            let Poll::Ready(Err(error)) = poll(pending.as_mut()) else {
                panic!("a closed receiver must release a blocked producer");
            };
            assert_eq!(error.0.id, 2);
        }
    }

    #[test]
    fn dequeue_wakes_a_send_waiting_for_bytes_or_slots() {
        for size in [0, 8] {
            let (mut sender, mut receiver) = channel(1, 8, watch::Sender::default());
            send_now(&mut sender, packet(1, size));
            let mut pending = Box::pin(sender.send(packet(2, 1)));
            let woken = Arc::new(Woken::default());
            let waker = Waker::from(Arc::clone(&woken));
            assert!(
                pending
                    .as_mut()
                    .poll(&mut Context::from_waker(&waker))
                    .is_pending(),
                "the queue is full"
            );
            assert_eq!(receiver.try_recv().unwrap().id, 1);
            assert!(
                woken.0.load(Ordering::Relaxed),
                "dequeue wakes the blocked producer"
            );
            assert!(
                matches!(poll(pending.as_mut()), Poll::Ready(Ok(()))),
                "the freed capacity admits the packet"
            );
        }
    }

    #[test]
    fn cancelling_a_blocked_send_does_not_consume_the_remaining_budget() {
        let (mut sender, mut receiver) = channel(4, 8, watch::Sender::default());
        send_now(&mut sender, packet(1, 4));
        {
            let mut cancelled = Box::pin(sender.send(packet(2, 8)));
            assert!(
                poll(cancelled.as_mut()).is_pending(),
                "the larger packet has to wait"
            );
        }
        assert!(
            matches!(
                poll(Box::pin(sender.send(packet(3, 4))).as_mut()),
                Poll::Ready(Ok(()))
            ),
            "the cancelled send holds no credit"
        );
        assert_eq!(receiver.try_recv().unwrap().id, 1);
        assert_eq!(receiver.try_recv().unwrap().id, 3);
    }
}
