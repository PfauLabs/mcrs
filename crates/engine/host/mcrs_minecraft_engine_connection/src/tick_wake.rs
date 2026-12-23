use std::time::{Duration, Instant};

use bevy_ecs::resource::Resource;
use flume::{Receiver, Selector, Sender};

const PASS_RESERVE: Duration = Duration::from_millis(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Woken {
    Muxer,
    PreGame,
}

struct WakeSignal {
    sender: Sender<()>,
    receiver: Receiver<()>,
}

impl Default for WakeSignal {
    fn default() -> Self {
        let (sender, receiver) = flume::bounded(1);
        Self { sender, receiver }
    }
}

#[derive(Resource, Default)]
pub struct TickWake {
    muxer: WakeSignal,
    pre_game: WakeSignal,
}

impl TickWake {
    #[must_use]
    pub fn muxer_waker(&self) -> Sender<()> {
        self.muxer.sender.clone()
    }

    #[must_use]
    pub fn pre_game_waker(&self) -> Sender<()> {
        self.pre_game.sender.clone()
    }

    pub fn wake_pre_game(&self) {
        let _ = self.pre_game.sender.try_send(());
    }

    pub fn wait(&self, deadline: Instant) -> Option<Woken> {
        let now = Instant::now();
        if now >= deadline {
            return None;
        }
        self.wait_for_both(now, deadline).or_else(|| {
            let woken = self.muxer.receiver.recv_deadline(deadline);
            woken.ok().map(|()| Woken::Muxer)
        })
    }

    fn wait_for_both(&self, now: Instant, deadline: Instant) -> Option<Woken> {
        let last_pass = deadline
            .checked_sub(PASS_RESERVE)
            .filter(|&last_pass| now < last_pass)?;
        Selector::new()
            .recv(&self.muxer.receiver, |woken| {
                woken.ok().map(|()| Woken::Muxer)
            })
            .recv(&self.pre_game.receiver, |woken| {
                woken.ok().map(|()| Woken::PreGame)
            })
            .wait_deadline(last_pass)
            .ok()
            .flatten()
    }
}
