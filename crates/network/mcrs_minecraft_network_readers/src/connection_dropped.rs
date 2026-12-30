use std::sync::Arc;
use std::task::Wake;

use mcrs_socket_recv::{Token, Wake as ReaderWake};
use tokio::sync::mpsc::UnboundedSender;

pub(crate) struct ConnectionDropped {
    pub(crate) token: Token,
    pub(crate) dropped: UnboundedSender<Token>,
    pub(crate) reader: ReaderWake,
}

impl Wake for ConnectionDropped {
    fn wake(self: Arc<Self>) {
        let _ = self.dropped.send(self.token);
        self.reader.wake();
    }
}
