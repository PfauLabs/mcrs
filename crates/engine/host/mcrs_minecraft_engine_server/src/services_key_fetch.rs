use std::time::Duration;

use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::prelude::{Commands, Res, ResMut, Resource};
use mcrs_engine_link::{Link, Placement, Stage, Step};
use mcrs_minecraft_engine_shared::WallClockStart;
use mcrs_minecraft_profile_key::ServicesKeys;
use mcrs_minecraft_session::{ServicesKeysFailure, SessionCall};

const REFRESH_PERIOD: Duration = Duration::from_secs(24 * 60 * 60);
const FIRST_RETRY: Duration = Duration::from_secs(60);
const LONGEST_RETRY: Duration = Duration::from_secs(60 * 60);

struct ServicesKeysStage {
    session: SessionCall,
    url: String,
    asked: bool,
}

impl Stage for ServicesKeysStage {
    const NAME: &'static str = "services-keys";

    type Input = ();
    type Output = Result<ServicesKeys, ServicesKeysFailure>;
    type TaskOutput = ();

    fn receive(&mut self, (): ()) {
        self.asked = true;
    }

    fn step(&mut self, step: &mut Step<'_, Self>) {
        if self.asked {
            self.asked = false;
            step.emit(self.session.services_keys(&self.url));
        }
    }

    fn has_work(&self) -> bool {
        self.asked
    }
}

#[derive(Resource)]
pub(crate) struct ServicesKeysFetch {
    link: Link<ServicesKeysStage>,
    due_unix_millis: Option<u64>,
    retry: Duration,
}

impl ServicesKeysFetch {
    pub(crate) fn new(url: String) -> Self {
        let stage = ServicesKeysStage {
            session: SessionCall::new(),
            url,
            asked: false,
        };
        Self {
            link: Link::new(stage, Placement::Thread),
            due_unix_millis: Some(0),
            retry: FIRST_RETRY,
        }
    }
}

pub(crate) fn services_keys_due(
    fetch: Option<Res<ServicesKeysFetch>>,
    clock: Res<WallClockStart>,
) -> bool {
    fetch.is_some_and(|fetch| match fetch.due_unix_millis {
        Some(due) => clock.now().unix_millis >= due,
        None => fetch.link.has_replies(),
    })
}

pub(crate) fn refresh_services_keys(
    fetch: ResMut<ServicesKeysFetch>,
    held: Option<ResMut<ServicesKeys>>,
    clock: Res<WallClockStart>,
    mut commands: Commands,
) {
    let fetch = fetch.into_inner();
    if fetch.due_unix_millis.take().is_some() {
        fetch.link.send(());
        return;
    }
    let Some(answer) = fetch.link.outputs().next_back() else {
        return;
    };
    let wait = match answer {
        Ok(keys) => {
            match held {
                Some(mut held) => {
                    held.set_if_neq(keys);
                }
                None => commands.insert_resource(keys),
            }
            fetch.retry = FIRST_RETRY;
            REFRESH_PERIOD
        }
        Err(failure) => {
            let wait = fetch.retry;
            if wait == FIRST_RETRY {
                tracing::warn!(%failure, "no services keys for profile keys");
            } else {
                tracing::debug!(%failure, "still no services keys for profile keys");
            }
            fetch.retry = wait.saturating_mul(2).min(LONGEST_RETRY);
            wait
        }
    };
    let wait = u64::try_from(wait.as_millis()).unwrap_or(u64::MAX);
    fetch.due_unix_millis = Some(clock.now().unix_millis.saturating_add(wait));
}
