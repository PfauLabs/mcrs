#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReadMode {
    #[default]
    Auto,
    IoUring,
    Epoll,
    Tokio,
}
