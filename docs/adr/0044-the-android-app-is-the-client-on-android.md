# The Android app is the client on Android

Amends ADR 0009 and ADR 0056. Amended by ADR 0045: the bridge is messages, offered to the assistant's origin only, and
the client sends its look.

## Context

- ADR 0056 made a native Android app that records voice notes and does nothing else. The Progressive Web App stayed
  the client for sparring, typed captures and everything the user reads.
- On an Android phone the user then has two apps for one assistant: the PWA in Chrome, and the recorder.
- The user wants the Android app to do everything the PWA does, and to be the client they open on Android.
- The address of the assistant that the app already keeps is the `tailscale serve` URL in front of `vite preview`. It
  serves the client and proxies the API, so the client and its API have one origin (ADR 0029). The backend trusts
  `https://*.ts.net`.
- The Android System WebView runs the client: JavaScript, localStorage, IndexedDB, WebSocket and service workers. The
  client uses no browser API that the WebView lacks.
- The app's storage, the WebView's included, is excluded from the device backup and from device transfer (ADR 0056).

## Decision

The app has one screen with two views: Assistant, the web client in a WebView loaded from the address of the assistant,
and Voice notes, the native recorder. The launcher icon opens Assistant. In the client's Sessions panel, a microphone
button next to New session opens Voice notes and starts a recording, since a voice note starts a Session of its own;
the client comes back when the note is saved. Voice notes goes back to the client with its Assistant button or the back
gesture. The assist action opens Voice notes and starts or stops a recording. With no address yet, Assistant asks for
one and offers Voice notes, which record without it and wait.

The settings of the phone are one set, shown in the client's Settings page under This phone: the address, where a voice
note becomes text, and the language. The theme is the client's theme; Voice notes and the system bars follow it.

Over the lock screen only Voice notes shows, without its Assistant button. The screen shows over the lock screen only after
the assist action asked for it, and stops when the phone is unlocked or the voice note is saved.

Only pages of the assistant's origin show in the WebView. A tapped link to any other origin opens in the browser. A
bridge, `window.PersonalAssistantAndroid`, lets the client start a voice note, open Voice notes, pass its theme,
and read and change the phone's settings. The client shows its microphone button and its This phone section only when
the bridge is there.

## Why

- The phone gets every view of the PWA, now and when one is added, from one client code base. The contract does not
  change (ADR 0009).
- The client and the recorder are one screen, one icon and one set of settings. The user switches between them
  without leaving the app.
- A WebView is what the desktop app already does with the same client (ADR 0029).
- The lock screen shows the recorder state only. Conversations need an unlocked phone.

## Considered options

- **A native client in Kotlin.** Rejected. It repeats every view of the PWA and must follow each change to it.
- **A Trusted Web Activity.** Rejected. It needs Digital Asset Links served from the `ts.net` origin and Chrome, and
  it gives no bridge to the recorder.
- **The client bundled into the app.** Rejected for the reason in ADR 0029: the backend would need a trusted origin
  for the app's scheme, and each client change would need a new app build.

## Consequences

- **ADR 0056.** The icon opens the client, not the recorder. The assist action still starts and stops a recording. The address and the transcription settings move from the recorder to This phone, and
  the recorder's theme picker goes: the client chooses the theme. ADR 0057's rule that the setting changes only on an
  unlocked phone holds, because the client never shows on a locked one.
- **ADR 0009.** On Android the app is the client. The PWA stays the client on iOS and in a desktop browser, and still
  installs in Chrome on Android.
- **Two Capture Buffers.** Typed captures wait in the WebView's IndexedDB and drain in the foreground (ADR 0010).
  Voice notes wait in the app's queue and drain in the background (ADR 0056).
- **The service worker** is registered in the WebView, as in Chrome, so the shell loads while the laptop sleeps. It
  caches the shell when it installs, so one visit is enough. A first load with the laptop out of reach shows
  Unreachable in Assistant, with the address, Connect and Voice notes, and the app tries again each time it comes to the
  front. The WebView reports a failed page load even when the service worker answered with the cached shell, so the app
  shows Unreachable only when the loaded page has no shell.
- **The bridge** is exposed to the WebView's page. The WebView does not navigate off the assistant's origin, and each
  bridge call does nothing unless the page shown is of that origin and the phone is unlocked.
- **A secure context.** The client needs one (it calls `crypto.randomUUID`). The `https://*.ts.net` address is one.
  Debug builds also take `http://localhost` through `adb reverse`, for the emulator.
- **Storage persistence.** `navigator.storage.persist()` in a WebView answers no, but the storage is the app's own,
  which Android does not evict. In the app the client does not ask, shows no warning, and shows the storage as protected.
- The app's name on the launcher is Assistant. Voice notes keeps the title Braindump.
