# The Android bridge contract

The Android app (ADR 0044) shows this client in a WebView and puts a bridge on `window`. These files are the contract
between the two sides, and both test suites read them:

- `contract.json`: the name of the bridge on `window`, the event the app fires when the phone changed, every method of
  the bridge, and the values both sides must know: the transcription keys, the speech pack states and the theme keys.
- `phone-settings.json`: what `phoneSettings()` returns, byte for byte, for the settings in `PhoneSettingsTest`.

`client/src/ui/android.contract.test.tsx` and `client/e2e/android.spec.ts` check the client against them;
`android/app/src/test/.../BridgeContractTest.kt` checks the app. A change to the bridge changes these files, and then
both sides until both suites pass.
