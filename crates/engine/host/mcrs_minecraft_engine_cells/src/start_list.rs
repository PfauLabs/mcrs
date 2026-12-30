use std::path::{Path, PathBuf};

use bevy_ecs::resource::Resource;
use bevy_tasks::IoTaskPool;
use flume::{Receiver, Sender};
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_save::{SaveError, StartListChange, change_start_dimensions};

struct AskedChange {
    world: PathBuf,
    key: ResourceKeyBuf<Dimension>,
    change: StartListChange,
    answer: Sender<Result<(), SaveError>>,
}

#[derive(Resource)]
pub(crate) struct StartListWriter {
    asked: Sender<AskedChange>,
    waiting: Option<Receiver<AskedChange>>,
}

impl Default for StartListWriter {
    fn default() -> Self {
        let (asked, waiting) = flume::unbounded();
        Self {
            asked,
            waiting: Some(waiting),
        }
    }
}

impl StartListWriter {
    pub(crate) fn update(
        &mut self,
        world: &Path,
        key: &ResourceKeyBuf<Dimension>,
        change: StartListChange,
    ) -> StartListUpdate {
        if let Some(waiting) = self.waiting.take() {
            IoTaskPool::get().spawn(write_changes(waiting)).detach();
        }
        let (answer, written) = flume::bounded(1);
        StartListUpdate {
            writer: self.asked.clone(),
            asked: AskedChange {
                world: world.to_owned(),
                key: key.clone(),
                change,
                answer,
            },
            written,
        }
    }
}

pub(crate) struct StartListUpdate {
    writer: Sender<AskedChange>,
    asked: AskedChange,
    written: Receiver<Result<(), SaveError>>,
}

impl StartListUpdate {
    pub(crate) async fn write(self) -> Result<(), SaveError> {
        let world = self.asked.world.clone();
        let stopped = || SaveError::Io {
            path: world,
            source: std::io::Error::other("the writer of the start list has stopped"),
        };
        if self.writer.send_async(self.asked).await.is_err() {
            return Err(stopped());
        }
        match self.written.recv_async().await {
            Ok(result) => result,
            Err(_) => Err(stopped()),
        }
    }
}

async fn write_changes(waiting: Receiver<AskedChange>) {
    while let Ok(asked) = waiting.recv_async().await {
        let AskedChange {
            world,
            key,
            change,
            answer,
        } = asked;
        let result = IoTaskPool::get()
            .spawn(async move { change_start_dimensions(&world, key, change) })
            .await;
        if answer.send_async(result).await.is_err() {
            tracing::debug!("nobody waits for a change of the start list");
        }
    }
}
