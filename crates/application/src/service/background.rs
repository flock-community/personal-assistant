//! What the background work shares: it gives way to the user's turns (ADR 0038, ADR 0040).

use tokio::sync::watch;

/// Runs `call` unless a turn is running or starts first. None: the turn won, and `call` was dropped.
pub(crate) async fn until_turn<T>(
    turns: &mut watch::Receiver<usize>,
    call: impl Future<Output = T>,
) -> Option<T> {
    let turn_started = async {
        // The guard of `wait_for` is dropped here, so nothing is held across the await of the call.
        let _ = turns.wait_for(|running| *running > 0).await;
    };
    tokio::select! {
        out = call => Some(out),
        () = turn_started => None,
    }
}
