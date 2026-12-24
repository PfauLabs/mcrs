use std::time::Duration;

use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::prelude::{Commands, Res, ResMut, Resource};
use bevy_time::{Real, Time};
use mcrs_engine_link::{Link, Placement, Stage, Step};
use mcrs_minecraft_profile_key::ServicesKeys;
use mcrs_minecraft_session::SessionCall;
use tracing::{debug, warn};

const REFRESH_PERIOD: Duration = Duration::from_secs(24 * 60 * 60);
const FIRST_RETRY: Duration = Duration::from_secs(60);
const LONGEST_RETRY: Duration = Duration::from_secs(60 * 60);

pub(crate) struct ServicesKeysStage {
    session: SessionCall,
    url: String,
    asked: bool,
    failing: bool,
}

impl Stage for ServicesKeysStage {
    const NAME: &'static str = "services-keys";

    type Input = ();
    type Output = Option<ServicesKeys>;
    type TaskOutput = ();

    fn receive(&mut self, (): ()) {
        self.asked = true;
    }

    fn step(&mut self, step: &mut Step<'_, Self>) {
        if !self.asked {
            return;
        }
        self.asked = false;
        let answer = match self.session.player_certificate_keys(&self.url) {
            Ok(encodings) => {
                let keys = ServicesKeys::from_der(encodings);
                if keys.is_empty() {
                    Err("the services answered with no usable key for profile keys".to_owned())
                } else {
                    Ok(keys)
                }
            }
            Err(failure) => Err(format!(
                "the request for the services keys failed: {failure}"
            )),
        };
        let keys = match answer {
            Ok(keys) => Some(keys),
            Err(failure) if self.failing => {
                debug!("{failure}");
                None
            }
            Err(failure) => {
                warn!("{failure}");
                None
            }
        };
        self.failing = keys.is_none();
        step.emit(keys);
    }

    fn has_work(&self) -> bool {
        self.asked
    }
}

#[derive(Resource)]
pub(crate) struct ServicesKeysFetch {
    link: Link<ServicesKeysStage>,
    due: Option<Duration>,
    retry: Duration,
}

impl ServicesKeysFetch {
    pub(crate) fn new(url: String) -> Self {
        let stage = ServicesKeysStage {
            session: SessionCall::new(),
            url,
            asked: false,
            failing: false,
        };
        Self {
            link: Link::new(stage, Placement::Thread),
            due: Some(Duration::ZERO),
            retry: FIRST_RETRY,
        }
    }
}

pub(crate) fn fetch_due(fetch: Res<ServicesKeysFetch>, time: Res<Time<Real>>) -> bool {
    fetch.due.is_some_and(|at| time.elapsed() >= at)
}

pub(crate) fn fetch_answered(fetch: Res<ServicesKeysFetch>) -> bool {
    fetch.due.is_none() && fetch.link.has_replies()
}

pub(crate) fn request_services_keys(mut fetch: ResMut<ServicesKeysFetch>) {
    fetch
        .reborrow()
        .map_unchanged(|fetch| &mut fetch.due)
        .set_if_neq(None);
    fetch.link.send(());
}

pub(crate) fn receive_services_keys(
    mut fetch: ResMut<ServicesKeysFetch>,
    held: Option<ResMut<ServicesKeys>>,
    time: Res<Time<Real>>,
    mut commands: Commands,
) {
    let Some(answer) = fetch.link.outputs().next_back() else {
        return;
    };
    let (period, retry) = if answer.is_some() || held.is_some() {
        (REFRESH_PERIOD, FIRST_RETRY)
    } else {
        let next = fetch.retry.saturating_mul(2).min(LONGEST_RETRY);
        (fetch.retry, next)
    };
    fetch
        .reborrow()
        .map_unchanged(|fetch| &mut fetch.retry)
        .set_if_neq(retry);
    let due = time.elapsed().checked_add(period);
    fetch.map_unchanged(|fetch| &mut fetch.due).set_if_neq(due);
    let Some(keys) = answer else {
        return;
    };
    match held {
        Some(mut held) => {
            held.set_if_neq(keys);
        }
        None => commands.insert_resource(keys),
    }
}
