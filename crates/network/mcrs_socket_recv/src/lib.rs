#[cfg(not(target_os = "linux"))]
mod absent;
#[cfg(target_os = "linux")]
mod buffers;
#[cfg(target_os = "linux")]
mod epoll;
#[cfg(target_os = "linux")]
mod halves;
mod received;
#[cfg(target_os = "linux")]
mod receiver;
#[cfg(target_os = "linux")]
mod ring;
#[cfg(target_os = "linux")]
mod slots;
#[cfg(target_os = "linux")]
mod wake;

#[cfg(not(target_os = "linux"))]
pub use crate::absent::{ReadHalf, Receiver, Wake, WriteHalf, split};
#[cfg(target_os = "linux")]
pub use crate::halves::{ReadHalf, WriteHalf, split};
pub use crate::received::{Backend, Next, Received, Token};
#[cfg(target_os = "linux")]
pub use crate::receiver::Receiver;
#[cfg(target_os = "linux")]
pub use crate::wake::Wake;
