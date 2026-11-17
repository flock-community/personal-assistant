# The Android bridge contract

The Android app (ADR 0044) shows this client in a WebView and puts a bridge on `window`, for pages of the assistant's
origin only. The two sides talk in JSON messages, so an app and a client of different ages still understand each other.
These files are the contract, and both test suites read them:

- `contract.json`: the name of the bridge on `window`, the version of the bridge, every call the client may make, the
  colours of the client's look that the app draws with, and the values both sides must know: the transcription keys and
  the speech pack states. `legacy` is the bridge of the apps up to 0.1.3, which the client still speaks to.
- `messages.json`: one example of every message. `fromClient` is what the client posts; `fromApp` is what the app
  posts back.
- `phone-settings.json`: the `phone` object the app writes, byte for byte, for the settings in `PhoneSettingsTest`.

## The messages

The client posts `{"call": <name>, "args": [...]}` with `window.PersonalAssistantAndroid.postMessage`. The app answers
nothing to a call; it posts its state when the state changed:

- `{"hello": {"version", "calls"}, "phone": {...}}` after `hello`. `calls` is what this app understands: the client
  makes no call the app did not list.
- `{"phone": {...}}` when a setting or a voice note on the phone changed.
- `{"addressRefused": <why>}` when `setAddress` got an address the app does not take.

A call added after version 2 is not in every app: the client checks `can(call)` first.

`client/src/ui/android.contract.test.tsx` and `client/e2e/android.spec.ts` check the client against these files;
`android/app/src/test/.../BridgeContractTest.kt` checks the app. A change to the bridge changes these files, and then
both sides until both suites pass.
