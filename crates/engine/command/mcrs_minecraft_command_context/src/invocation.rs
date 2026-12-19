use mcrs_minecraft_engine_channel::SourceState;
use mcrs_minecraft_engine_session::PlayerSession;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerMessage {
    pub timestamp: u64,
}

#[derive(Clone, Debug)]
pub struct Invocation {
    pub output: PlayerSession,
    pub source: SourceState,
    pub(crate) stage: usize,
    pub(crate) player_message: Option<PlayerMessage>,
}

impl Invocation {
    pub fn new(
        output: PlayerSession,
        source: SourceState,
        stage: usize,
        player_message: Option<PlayerMessage>,
    ) -> Self {
        Self {
            output,
            source,
            stage,
            player_message,
        }
    }

    #[must_use]
    pub fn stage(&self) -> usize {
        self.stage
    }

    #[must_use]
    pub fn player_message(&self) -> Option<PlayerMessage> {
        self.player_message
    }
}
