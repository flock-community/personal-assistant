# The v0 client is a Progressive Web App

## Context

- The assistant needs a client for capture and for sparring. The user captures on a phone and spars at a desk.
- The team owns iOS devices and Android devices.
- On iOS, the fast capture entry points are Siri, Shortcuts, the Action Button, Control Center, the Lock Screen, widgets and the share sheet. They all need App Intents and WidgetKit. These are Swift frameworks. The web platform has no equivalent, and none is in development. WebKit opposes the install-prompt event.
- No version of Safari has Background Sync, Periodic Sync or Background Fetch.
- iOS 26 shows each site in standalone mode by default. The storage quota is 60% of the disk. Installed web apps get persistent storage by a heuristic.
- The assistant receives only text (ADR 0003). The client needs no microphone access and no background audio.
- Kotlin Multiplatform still needs Swift code for App Intents and widgets, because Swift export is Alpha. Compose Multiplatform Web is Beta and draws to a canvas.
- Native iOS development needs a Mac, Xcode, code signing and a paid developer account.
- ADR 0004 chose Kotlin for the backend on the experience of the team. It did not use the client as a reason.

## Decision

The v0 client is one Progressive Web App. It serves iOS, Android and the desktop browser. Safari and Chrome are the supported browsers. Installation to the home screen is optional. We expect to replace this client after v0.

## Why

- The client is the part of the system that costs least to build again.
- ADR 0003 removed audio from the system. The web platform limits for microphone access and for background audio no longer apply to this product.
- One code base serves three platforms. Kotlin Multiplatform serves two of them and needs Swift code for one.
- The backend runs on a laptop that sleeps, so background delivery adds little (ADR 0010).
- Distribution is a URL over Tailscale. There is no store review and no code signing.

## Considered options

- **Kotlin Multiplatform.** Rejected. It gives the capture entry points. It still needs Swift code, a Mac, Xcode and a paid developer account before the first capture reaches the backend, and it does not give the browser client.
- **A Progressive Web App with a native capture shim.** Rejected for v0. It pays the same iOS setup cost for entry points that v0 has not shown it needs. It stays available for a later version.
- **Mandatory installation to the home screen.** Rejected. The app measures storage persistence directly and reports it (ADR 0010).

## Consequences

- The assistant has no Siri, Shortcuts, Action Button, widget or share-sheet entry point. The user opens the app to capture.
- **Replaceable:** the UI, the framework, the styling, client-side session handling, and the app shell.
- **Foundation:** the HTTP contract, which a later native client speaks without change; the capture buffer contract of ADR 0010, including idempotent writes; the phone as a device inside the custody boundary; the count of pending captures in Privacy Status.
- Android is supported and tested. The Android limits already recorded in the threat model still apply.
- We open this decision again if the capture entry points become necessary for daily use.

## Amendment: a desktop app on the Mac (ADR 0029)

A Tauri app on macOS runs the stack and shows this client in a WKWebView. It does not register the service worker.
The phone keeps the PWA, and the client code and the HTTP contract are the same in both.

## Amendment: an Android app for voice notes (ADR 0056)

A capture entry point became necessary for daily use: the side button of an Android phone, from sleep. A native
Android app in `android/` records a voice note and sends it to the backend. It does nothing else. The Progressive Web
App stays the client for sparring, for typed captures and for everything the user reads, on every platform. iOS has
no native entry point.

## Amendment: the Android app is the client on Android (ADR 0044)

The Android app shows this client in a WebView from its launcher icon, next to its native recorder. On Android the app
is the client. The PWA stays the client on iOS and in a desktop browser.
