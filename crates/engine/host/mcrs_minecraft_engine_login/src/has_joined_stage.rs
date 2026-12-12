use std::collections::VecDeque;
use std::net::IpAddr;
use std::thread;

use bevy_ecs::entity::Entity;
use mcrs_engine_link::{InFlight, Stage, Step, TaskOutcome};
use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_session::{HasJoinedClass, HasJoinedRequest, SessionCall};

pub type HasJoinedCall = fn(&SessionCall, &HasJoinedRequest<'_>) -> HasJoinedClass;

pub(crate) fn session_has_joined_call(
    session: &SessionCall,
    request: &HasJoinedRequest<'_>,
) -> HasJoinedClass {
    session.has_joined(request)
}

pub(crate) struct HasJoinedJob {
    pub(crate) connection: Entity,
    pub(crate) url: String,
    pub(crate) name: String,
    pub(crate) server_hash: String,
    pub(crate) client_ip: Option<IpAddr>,
    pub(crate) call: HasJoinedCall,
}

pub(crate) enum HasJoinedInput {
    Start(HasJoinedJob),
    Cancel(Entity),
}

pub(crate) struct HasJoinedAnswer {
    pub(crate) connection: Entity,
    pub(crate) class: HasJoinedClass,
}

pub(crate) struct HasJoinedStage {
    limit: usize,
    session: SessionCall,
    waiting: VecDeque<HasJoinedJob>,
    running: InFlight<Entity, ()>,
    done: Vec<HasJoinedAnswer>,
}

impl HasJoinedStage {
    pub(crate) fn new(limit: usize, session: SessionCall) -> Self {
        Self {
            limit,
            session,
            waiting: VecDeque::new(),
            running: InFlight::default(),
            done: Vec::new(),
        }
    }

    fn has_room(&self) -> bool {
        self.running.len() < self.limit
    }
}

impl Stage for HasJoinedStage {
    const NAME: &'static str = "has-joined";

    type Input = HasJoinedInput;
    type Output = HasJoinedAnswer;
    type TaskOutput = HasJoinedClass;

    fn receive(&mut self, input: HasJoinedInput) {
        match input {
            HasJoinedInput::Start(job) => self.waiting.push_back(job),
            HasJoinedInput::Cancel(connection) => {
                self.waiting.retain(|job| job.connection != connection);
            }
        }
    }

    fn finish(&mut self, outcome: TaskOutcome<HasJoinedClass>) {
        let id = outcome.id();
        let class = match outcome {
            TaskOutcome::Finished { output, .. } => output,
            TaskOutcome::Dropped { .. } => HasJoinedClass::Unavailable,
        };
        if let Some(connection) = self.running.retire(id) {
            self.done.push(HasJoinedAnswer { connection, class });
        }
    }

    fn step(&mut self, step: &mut Step<'_, Self>) {
        while self.has_room() {
            let Some(job) = self.waiting.pop_front() else {
                break;
            };
            let end = step.begin_task();
            let id = end.id();
            let connection = job.connection;
            let session = self.session.clone();
            let spawned = thread::Builder::new()
                .name(Self::NAME.to_owned())
                .spawn(move || {
                    let class = (job.call)(
                        &session,
                        &HasJoinedRequest {
                            url: &job.url,
                            client_version: VERSION.id,
                            username: &job.name,
                            server_hash: &job.server_hash,
                            client_ip: job.client_ip,
                        },
                    );
                    end.finish(class);
                });
            if let Err(error) = spawned {
                tracing::warn!(%error, "the has-joined thread did not start");
            }
            self.running.push(id, connection, ());
        }
        for answer in self.done.drain(..) {
            step.emit(answer);
        }
    }

    fn has_work(&self) -> bool {
        !self.done.is_empty() || (!self.waiting.is_empty() && self.has_room())
    }
}
