use std::time::Duration;

use bevy_app::{App, Plugin, Update};
use bevy_ecs::prelude::{Commands, IntoScheduleConfigs, Res, ResMut, Resource};
use mcrs_engine_link::{Link, Placement, Stage, Step};
use mcrs_minecraft_engine_connection::LoginMode;
use mcrs_minecraft_engine_login::login::{LoginSettings, ServicesKeysSource};
use mcrs_minecraft_engine_shared::WallClockStart;
use mcrs_minecraft_profile_key::ServicesKeys;
use mcrs_minecraft_session::{ServicesKeysAnswer, ServicesKeysFailure, SessionCall};

const REFRESH_PERIOD: Duration = Duration::from_secs(24 * 60 * 60);
const FIRST_RETRY: Duration = Duration::from_secs(1);
const LONGEST_RETRY: Duration = Duration::from_secs(60 * 60);

pub(crate) struct ServicesKeysPlugin;

impl Plugin for ServicesKeysPlugin {
    fn build(&self, _: &mut App) {}

    fn finish(&self, app: &mut App) {
        if !matches!(app.world().get_resource(), Some(LoginMode::Online)) {
            return;
        }
        let Some(settings) = app.world().get_resource::<LoginSettings>() else {
            return;
        };
        if let Some(url) = settings.services_keys_url() {
            let fetch = ServicesKeysFetch::new(url.to_owned());
            app.insert_resource(fetch);
            app.add_systems(Update, refresh_services_keys.run_if(services_keys_due));
        } else if settings.services_keys != ServicesKeysSource::Off {
            tracing::warn!(
                "chat sessions are not checked: the session server is not the default one, and services_keys names no URL"
            );
        }
    }
}

struct ServicesKeysStage {
    session: SessionCall,
    url: String,
    asked: bool,
}

impl Stage for ServicesKeysStage {
    const NAME: &'static str = "services-keys";

    type Input = ();
    type Output = Result<ServicesKeysAnswer, ServicesKeysFailure>;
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
struct ServicesKeysFetch {
    link: Link<ServicesKeysStage>,
    due_unix_millis: Option<u64>,
    retry: Duration,
}

impl ServicesKeysFetch {
    fn new(url: String) -> Self {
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

fn services_keys_due(fetch: Res<ServicesKeysFetch>, clock: Res<WallClockStart>) -> bool {
    match fetch.due_unix_millis {
        Some(due) => clock.now().unix_millis >= due,
        None => fetch.link.has_replies(),
    }
}

fn refresh_services_keys(
    fetch: ResMut<ServicesKeysFetch>,
    held: Option<Res<ServicesKeys>>,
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
        Ok(ServicesKeysAnswer { keys, unusable }) => {
            if unusable > 0 {
                tracing::warn!(
                    unusable,
                    "the services sent profile key signers that are not usable"
                );
            }
            commands.insert_resource(keys);
            fetch.retry = FIRST_RETRY;
            REFRESH_PERIOD
        }
        Err(failure) => {
            let wait = fetch.retry;
            if wait > FIRST_RETRY {
                tracing::debug!(%failure, "the retry for the services keys failed");
            } else if held.is_some() {
                tracing::warn!(%failure, "the services keys are not refreshed, the earlier keys stay in use");
            } else {
                tracing::warn!(%failure, "no services keys for profile keys");
            }
            fetch.retry = wait.saturating_mul(2).min(LONGEST_RETRY);
            wait
        }
    };
    let wait = u64::try_from(wait.as_millis()).unwrap_or(u64::MAX);
    fetch.due_unix_millis = Some(clock.now().unix_millis.saturating_add(wait));
}
