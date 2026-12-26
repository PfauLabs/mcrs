use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};

use mcrs_minecraft_network::packet_io::ByteStream;
use tokio::io::{AsyncRead, AsyncWrite, Empty, ReadBuf, Sink};
use tokio::sync::oneshot;

use crate::link::ShapedStream;

pub(crate) struct Lent {
    stream: Option<ShapedStream>,
    back: Option<oneshot::Sender<ShapedStream>>,
}

impl Lent {
    pub fn new(stream: ShapedStream) -> (Self, oneshot::Receiver<ShapedStream>) {
        let (back, returned) = oneshot::channel();
        let lent = Self {
            stream: Some(stream),
            back: Some(back),
        };
        (lent, returned)
    }

    fn stream(&mut self) -> io::Result<Pin<&mut ShapedStream>> {
        let stream = self.stream.as_mut().ok_or(io::ErrorKind::NotConnected)?;
        Ok(Pin::new(stream))
    }
}

impl Drop for Lent {
    fn drop(&mut self) {
        if let (Some(stream), Some(back)) = (self.stream.take(), self.back.take()) {
            let _ = back.send(stream);
        }
    }
}

impl AsyncRead for Lent {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        out: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        self.stream()?.poll_read(context, out)
    }
}

impl AsyncWrite for Lent {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.stream()?.poll_write(context, bytes)
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.stream()?.poll_flush(context)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.stream()?.poll_shutdown(context)
    }
}

impl ByteStream for Lent {
    type Reader = Empty;
    type Writer = Sink;

    fn split_stream(self) -> (Self::Reader, Self::Writer) {
        (tokio::io::empty(), tokio::io::sink())
    }
}
