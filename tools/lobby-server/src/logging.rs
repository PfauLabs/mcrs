use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, Layer, Registry};

#[cfg(feature = "spans")]
use crate::spans::SpanTimes;
use mcrs_minecraft_lobby_scenario::Clock;
use mcrs_minecraft_lobby_scenario::SpanRecords;

pub(crate) struct Spans {
    #[cfg(feature = "spans")]
    times: SpanTimes,
}

impl Spans {
    #[cfg(feature = "spans")]
    pub fn take(&self) -> SpanRecords {
        self.times.take()
    }

    #[cfg(not(feature = "spans"))]
    pub fn take(&self) -> SpanRecords {
        SpanRecords::default()
    }
}

fn text_layer(filter: &str) -> anyhow::Result<impl Layer<Registry>> {
    Ok(tracing_subscriber::fmt::layer()
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .with_filter(EnvFilter::try_new(filter)?))
}

#[cfg(not(feature = "spans"))]
pub(crate) fn start(filter: &str, _: Clock) -> anyhow::Result<Spans> {
    tracing_subscriber::registry()
        .with(text_layer(filter)?)
        .try_init()?;
    Ok(Spans {})
}

#[cfg(feature = "spans")]
pub(crate) fn start(filter: &str, clock: Clock) -> anyhow::Result<Spans> {
    use tracing_subscriber::filter::LevelFilter;

    let times = SpanTimes::new(clock);
    let layers = tracing_subscriber::registry()
        .with(text_layer(filter)?)
        .with(times.clone().with_filter(LevelFilter::INFO));
    #[cfg(feature = "tracy")]
    let layers = layers.with(tracing_tracy::TracyLayer::default().with_filter(LevelFilter::INFO));
    layers.try_init()?;
    Ok(Spans { times })
}
