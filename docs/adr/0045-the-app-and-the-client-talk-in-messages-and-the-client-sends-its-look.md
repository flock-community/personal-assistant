# The app and the client talk in messages, and the client sends its look

Amends ADR 0044 and ADR 0034.

## Context

- ADR 0044 put a bridge, `window.PersonalAssistantAndroid`, on the client's page in the app's WebView. It was a Java
  object with methods (`addJavascriptInterface`). The client checked for one method and then called any of the ten.
- The client is served from the laptop and the app is installed on the phone. Either can be the older one. The app is
  also uploaded to Google Play for internal testing, so a phone can hold an app that is older than the client it loads.
  A call of a method that the app lacks throws in the page.
- `addJavascriptInterface` puts the object in every frame of the page, of any origin. The app checked the origin of the
  top page only.
- The bridge let the page change the address of the assistant without a question. The client and every later voice
  note then go to that address. The client renders text that the model, a mail and a web page wrote.
- The app drew the Voice notes view in a copy of the client's three themes: the colours in `themes.xml`, and the place
  and size of the reactor from a CSS class name and a formula of `app.css`. A change of the CSS did not reach the app.
  A new theme needed a new app. A change of theme made the screen again, which loaded the client again.
- The backend answers a voice note with the id of the Session it minted (ADR 0034). The app dropped the id.
- The service worker shows the cached client and fetches the new one behind it (ADR 0010). The user saw a new build of
  the client at the second open after it. The app had no control to load the client again.
- When the system kills the renderer of a WebView and the app does not handle that, the system stops the app.

## Decision

The app and the client post JSON messages to each other. The WebView offers the bridge to pages of the assistant's
origin only, in the top page only (`androidx.webkit`, a web message listener). The client posts `{"call", "args"}`. The
app posts its state: the phone's settings and voice notes, and why it refused an address. The app answers the client's
`hello` with the version of the bridge and the calls it knows. The client makes no call that the app did not list. The
contract is `client/src/ui/android-bridge/`, and both test suites read it.

The client still speaks to the bridge of the apps up to 0.1.3, through their methods, and asks the user to update the
app.

The client sends its look: the colours of its page, as it computed them, and the place of the reactor of its cold open.
The app keeps the colours and paints the Voice notes view with them, in place. The app holds the colours of the default
theme only, for a phone that has not loaded the client yet.

When the page asks for another address, the app shows a dialog of its own with that address. The address changes only
when the user confirms.

The app keeps the Session of each voice note that the backend stored, up to five. The client offers to open the newest
one, and marks its microphone button while a voice note on the phone needs the user.

The app takes text that another app shares to it. The client puts the text in the composer of a new Session. The user
sends it.

The service worker tells the client when it cached a new build. The client loads the new build when the composer is
empty and no reply or capture is on its way, and the user does not see the page: the page is not on screen, or the user
did not use it yet. This phone has a Reload control.

When the renderer of the WebView is gone, the app puts a new WebView in its place and loads the client again.

## Why

- Messages have no signature that the other side must match. An older app drops a call it does not know, and an older
  client does not read a field it does not know.
- The origin rule is the WebView's own. No frame of another origin gets the bridge, and the app keeps no record of
  which page is on screen.
- A dialog of the app is outside the page. Script in the page cannot answer it.
- One source of the colours: `app.css`. A new theme of the client needs no new app.
- Shared text comes from another app, and any app can send it. A text that waits in the composer does nothing until
  the user sends it.

## Considered options

- **Keep the method bridge and add a version method.** Rejected. A frame of another origin still gets the bridge, and
  a call of a missing method still throws unless the client checks each one.
- **Generate `themes.xml` from the CSS at build time.** Rejected. A new theme still needs a new app, and the reload
  after a change of theme stays.
- **Make Voice notes a page of the client.** Rejected. The lock screen must not show the client (ADR 0044), so a native
  recorder screen stays, and the two would differ.
- **Accept only `*.ts.net` addresses.** Rejected. The name of another tailnet passes that check, and an assistant
  behind another name does not.
- **Send shared text as a Message at once.** Rejected. Another app decides what the text is.
- **Load a new build of the client as soon as it is cached.** Rejected. It would take text out of the composer and
  move the page while the user reads it.

## Consequences

- **ADR 0044.** The bridge is a message listener. The client's theme key no longer reaches the app; its colours do.
  The reason of ADR 0044 that a call does nothing on a locked phone holds: on a locked phone the app answers only the
  `hello`, without shared text.
- **ADR 0034.** A phone gets the app from the checkout over USB, or from Google Play, where the app is in internal
  testing for a time. The phone's own transcription (ADR 0035) needs Android 13; on Android 12 the settings say that
  the phone cannot transcribe. `make android-test` runs lint, which finds a call that a later Android brought.
- **The bridge is asynchronous.** The client knows the phone's settings after the app's `hello`, not at its first
  script.
- **A call added after version 2** is not in every app with the message bridge. The client checks that the app listed
  it.
- **A new dependency.** `androidx.webkit`, for the message listener.
- **The place of the reactor** that the client sent holds for the screen it was measured on. After a fold or a turn,
  and before the client said anything, the app places the reactor itself.
- **The assist action.** Any app on the phone can send the assist action or a share to this app. The first starts or
  stops a recording; the audio goes only to the user's assistant. The second puts text in the composer. The threat
  model records both.
- **Tests on a device.** `make android-device-test` runs the bridge on a real WebView, on an emulator or a phone. CI
  does not run it.
- We open this decision again when the client must work in a WebView without the message listener.
