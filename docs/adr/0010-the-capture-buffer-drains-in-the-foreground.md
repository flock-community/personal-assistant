# The capture buffer is durable on capture and drains in the foreground

## Context

- The backend runs on a laptop that sleeps. Tailscale connects the client and the backend. The backend is unreachable for long periods.
- The user captures thoughts away from the desk. The client must accept input while the backend is unreachable.
- The client is a Progressive Web App (ADR 0009).
- No version of Safari has Background Sync, Periodic Sync or Background Fetch. Silent push is prohibited: a subscription that does not show a notification is revoked.
- Chrome on Android has Background Sync.
- IndexedDB survives backgrounding, app close and device restart.
- Browsers can evict site data. `navigator.storage.persist()` requests protection from eviction. `persisted()` reports the result.
- iOS 26 shows each site in standalone mode by default. `display-mode: standalone` and `navigator.standalone` therefore report true for a site that the user did not install, and neither reports anything about eviction.
- The client holds text only (ADR 0003). One capture is a few hundred bytes.

## Decision

The client writes each capture to IndexedDB before it sends anything. The queue drains while the app is open, plus one best-effort flush when the page becomes hidden. Delivery is at-least-once. The client mints a capture id when it writes the entry, and the backend uses that id as the idempotency key. The client removes an entry when the backend acknowledges a durable write.

The client always accepts input. Queued entries render as pending.

## Why

- A thought that the user captured must survive, whatever the state of the network. The write to IndexedDB gives that.
- The backend is a sleeping laptop. Background delivery needs the laptop awake and reaches it in few of the cases where the app is closed. Foreground delivery needs the laptop awake and the app open. The laptop is the limit in both cases.
- One drain path has one set of failure modes. The two device families then behave the same way while we compare them.
- Retries across app restarts send the same entry more than once. An idempotency key is the only way to keep the store clean, and duplicate Messages cannot be removed reliably afterwards.

## Considered options

- **Background Sync on Android.** Rejected for v0. It works, and it adds a second drain path for the case where the phone is closed and the laptop is awake. Recorded here as a known option for a later version.
- **Block input while the backend is unreachable.** Rejected. It fails at the moment the assistant is wanted most.
- **Detect installation instead of persistence.** Rejected. iOS 26 makes the standalone signals report true for sites that the user did not install, and those signals say nothing about eviction. `persisted()` reports the property itself and behaves the same on Safari and Chrome.

## Consequences

- The app calls `persist()` on the first capture and reads `persisted()`. Where the result is false, the app says so and keeps accepting captures.
- A capture leaves the device at the next app open at the earliest. What the backend does with it then is a separate decision.
- Web Push tells the user that there is something to come back for. Nothing depends on it: it needs an installed web app on iOS, and it is absent in a plain browser tab.
- The buffer holds the only copy of a capture until the backend acknowledges. Against a laptop that sleeps overnight that period is hours. The phone is therefore a device inside the custody boundary. Erase reaches the queue at the next app open, and Privacy Status reports the number of pending captures.
- The buffer holds plain text in IndexedDB behind the device lock. There is no application-level encryption. The threat model reports a thief and does not defend against one.
- We open this decision again if the backend moves to hardware that stays awake, because background delivery then has a reachable target.

## Amendment: the Android app drains in the background (ADR 0056)

The Android app keeps its own Capture Buffer: one WAV file for each voice note, in storage that is excluded from the
device backup. It sends at once, and every 15 minutes through WorkManager while a voice note waits, whether the app is
open or not. Delivery is still at-least-once with the capture id as the idempotency key, and an entry is still removed
only on acknowledgement. The Progressive Web App keeps the foreground drain of this decision.
