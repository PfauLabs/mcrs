use mcrs_minecraft_engine_channel::SourceState;
use mcrs_minecraft_engine_session::PlayerSession;

#[derive(Clone, Debug)]
pub struct Invocation {
    pub output: PlayerSession,
    pub source: SourceState,
    pub(crate) stage: usize,
}

impl Invocation {
    pub fn new(output: PlayerSession, source: SourceState, stage: usize) -> Self {
        Self {
            output,
            source,
            stage,
        }
    }

    #[must_use]
    pub fn stage(&self) -> usize {
        self.stage
    }
}
