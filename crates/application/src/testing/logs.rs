//! The log lines a test causes, as `message field=value ...`, so a test can assert that a line carries ids, counts and
//! timings and never what the user or a Connector wrote.

use std::fmt::{Debug, Write as _};
use std::sync::{Arc, Mutex, Once};

use tracing::field::{Field, Visit};
use tracing::subscriber::DefaultGuard;
use tracing::{Event, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::{Context, SubscriberExt};

/// Records the lines this workspace's crates log on this thread, at every level, while the guard lives. A `#[tokio::test]` runs its
/// spawned tasks on this thread too.
#[derive(Clone, Default)]
pub struct Logs {
    lines: Arc<Mutex<Vec<String>>>,
}

impl Logs {
    pub fn capture() -> (Self, DefaultGuard) {
        install_global_subscriber();
        let logs = Self::default();
        let subscriber = tracing_subscriber::registry().with(Recorder(logs.clone()));
        (logs, tracing::subscriber::set_default(subscriber))
    }

    pub fn lines(&self) -> Vec<String> {
        self.lines.lock().expect("log lines").clone()
    }

    /// The lines whose message is `message`.
    pub fn of(&self, message: &str) -> Vec<String> {
        self.lines()
            .into_iter()
            .filter(|line| line == message || line.starts_with(&format!("{message} ")))
            .collect()
    }
}

/// Without a global subscriber, a callsite first reached on a thread with no capture caches `Interest::never` and
/// stays silent in the capturing test that races it.
fn install_global_subscriber() {
    static GLOBAL: Once = Once::new();
    GLOBAL.call_once(|| {
        let _ = tracing::subscriber::set_global_default(tracing_subscriber::registry());
    });
}

struct Recorder(Logs);

impl<S: Subscriber> Layer<S> for Recorder {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        if !event.metadata().target().starts_with("pa_") {
            return;
        }
        let mut line = Line::default();
        event.record(&mut line);
        self.0.lines.lock().expect("log lines").push(format!("{}{}", line.message, line.fields));
    }
}

#[derive(Default)]
struct Line {
    message: String,
    fields: String,
}

impl Visit for Line {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.message = value.to_string();
        } else {
            let _ = write!(self.fields, " {}={value}", field.name());
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        if field.name() == "message" {
            self.message = format!("{value:?}");
        } else {
            let _ = write!(self.fields, " {}={value:?}", field.name());
        }
    }
}
