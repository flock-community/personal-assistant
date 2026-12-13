//! The desktop app's stack runner without a window (ADR 0060): `make stack` on a machine with no desktop session.
//! The client's Update and Restart reach it through the control endpoint, as in the desktop app.

use std::{
    env,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
    sync::{Arc, mpsc},
    thread,
    time::Duration,
};

use pa_stack::{Launched, Source, Stack, control};
use signal_hook::{
    consts::{SIGHUP, SIGINT, SIGTERM},
    iterator::Signals,
};

const REBUILD_CHECK_EVERY: Duration = Duration::from_secs(5);

enum Event {
    Quit,
    Relaunch,
}

struct Headless {
    launched: Arc<Launched>,
    events: mpsc::Sender<Event>,
}

impl control::Host for Headless {
    fn relaunch_pending(&self) -> bool {
        self.launched.relaunch_pending()
    }

    fn relaunch(&self) {
        let _ = self.events.send(Event::Relaunch);
    }
}

/// No one is there to choose Restart, so a rebuilt runner restarts itself once the stack is not busy (an update
/// rebuilds the runner first and restarts the stack after).
fn relaunch_now(rebuilt: bool, busy: bool) -> bool {
    rebuilt && !busy
}

/// `$XDG_STATE_HOME/personal-assistant-stack`, apart from the desktop app's log, so the two never share the noted
/// model server.
fn log_dir() -> PathBuf {
    env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| Path::new(&home).join(".local/state")))
        .unwrap_or_else(env::temp_dir)
        .join("personal-assistant-stack")
}

fn main() -> ExitCode {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let repo = repo.canonicalize().unwrap_or(repo);
    let stack = match Stack::new(Source::Checkout(repo), &log_dir(), Box::new(|_| {})) {
        Ok(stack) => stack,
        Err(e) => {
            eprintln!("pa-stack: could not open the log in {}: {e}", log_dir().display());
            return ExitCode::FAILURE;
        }
    };
    stack.echo_log();
    stack.note(&format!("the log is {}", stack.log_path().display()));

    let launched = Arc::new(Launched::now());
    let (events, received) = mpsc::channel();
    match Signals::new([SIGINT, SIGTERM, SIGHUP]) {
        Ok(mut signals) => {
            let events = events.clone();
            thread::spawn(move || {
                if signals.forever().next().is_some() {
                    let _ = events.send(Event::Quit);
                }
            });
        }
        Err(e) => {
            stack.note(&format!("could not watch for signals ({e}); a signal leaves the stack running"))
        }
    }
    control::serve(stack.clone(), Headless { launched: launched.clone(), events });
    stack.start();
    stack.watch_for_updates();

    loop {
        let event = match received.recv_timeout(REBUILD_CHECK_EVERY) {
            Ok(event) => event,
            Err(mpsc::RecvTimeoutError::Timeout)
                if relaunch_now(launched.relaunch_pending(), stack.busy().is_some()) =>
            {
                stack.note("the runner was rebuilt");
                Event::Relaunch
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => Event::Quit,
        };
        return match event {
            Event::Quit => {
                stack.quit(false);
                ExitCode::SUCCESS
            }
            Event::Relaunch => relaunch(&stack, &launched),
        };
    }
}

/// Replaces this process with the binary on disk. The model server keeps running and the new runner takes it over.
fn relaunch(stack: &Arc<Stack>, launched: &Launched) -> ExitCode {
    let Some(exe) = launched.exe() else {
        stack.note("cannot relaunch: the runner does not know its own binary");
        stack.quit(false);
        return ExitCode::FAILURE;
    };
    stack.note("relaunching the runner");
    stack.quit(true);
    let e = Command::new(exe).args(env::args_os().skip(1)).exec();
    stack.note(&format!("could not relaunch {}: {e}", exe.display()));
    ExitCode::FAILURE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relaunches_a_rebuilt_runner_once_the_stack_is_free() {
        assert!(relaunch_now(true, false));
        assert!(!relaunch_now(true, true));
        assert!(!relaunch_now(false, false));
    }
}
