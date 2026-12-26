use std::convert::Infallible;
use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use tokio::io::AsyncWrite;
use tokio::net::TcpStream;

use crate::{Backend, Next, Received, Token};

pub struct ReadHalf(Infallible);

pub struct WriteHalf(Infallible);

pub struct Receiver(Infallible);

pub fn split(_stream: TcpStream) -> io::Result<(ReadHalf, WriteHalf)> {
    Err(io::ErrorKind::Unsupported.into())
}

impl Receiver {
    pub fn open(_backend: Backend) -> io::Result<Self> {
        Err(io::ErrorKind::Unsupported.into())
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        match self.0 {}
    }

    pub fn add(&mut self, socket: ReadHalf) -> io::Result<Token> {
        match socket.0 {}
    }

    pub fn set(&mut self, _token: Token, _next: Next) -> io::Result<()> {
        match self.0 {}
    }

    pub fn collect(
        &mut self,
        _period: Duration,
        _each: impl FnMut(Token, Received<'_>) -> Next,
    ) -> io::Result<()> {
        match self.0 {}
    }
}

impl AsyncWrite for WriteHalf {
    fn poll_write(self: Pin<&mut Self>, _: &mut Context<'_>, _: &[u8]) -> Poll<io::Result<usize>> {
        match self.0 {}
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.0 {}
    }

    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.0 {}
    }
}
