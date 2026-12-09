import { useEffect, useId, useState, useSyncExternalStore, type FormEvent } from "react";
import type { TranscriptionView } from "../capture/port";
import { outdated, reactorPlace, type AndroidApp, type SpeechPack, type Transcription } from "./android";
import { laptopNote } from "./transcription";

export const PACK_TEXT: Record<SpeechPack, string> = {
  installed: "The speech pack for this language is on the phone. The audio never leaves it.",
  downloading: "The speech pack for this language is downloading.",
  available: "The speech pack for this language is not on the phone yet. Voice notes are kept aside until it is.",
  unsupported: "This phone cannot transcribe this language on the device.",
  no_recogniser: "This phone has no on-device speech recognition. Transcribe on the laptop instead.",
};

/** The places a voice note becomes text (ADR 0057), under the app's keys. */
export const TRANSCRIPTIONS: [Transcription, string][] = [
  ["laptop", "On the laptop"],
  ["phone", "On this phone"],
];

function plural(count: number, one: string, other: string): string {
  return `${count} ${count === 1 ? one : other}`;
}

/** A row of a choice, the chosen one marked, as the theme control's. */
function Option({ label, chosen, onChoose }: { label: string; chosen: boolean; onChoose: () => void }) {
  return (
    <button type="button" aria-pressed={chosen} onClick={onChoose} className="hud-option">
      <span aria-hidden="true" className="option-pip" />
      {label}
    </button>
  );
}

/**
 * The settings of the phone the client runs on, in the Android app only (ADR 0044): the address of the assistant,
 * where a voice note becomes text (ADR 0057), and the voice notes that wait. They live in the app, not in the
 * backend, so they save on their own, at once, and show while the backend is unreachable.
 */
export function PhoneSettingsSection({
  app,
  laptop,
}: {
  app: AndroidApp;
  /** Reads whether the laptop transcribes now (ADR 0068); undefined when it cannot be read. */
  laptop?: () => Promise<TranscriptionView | undefined>;
}) {
  const state = useSyncExternalStore(app.subscribe, app.state, app.state);
  const phone = state.phone;
  const onLaptop = phone?.transcription === "laptop";
  const [laptopView, setLaptopView] = useState<TranscriptionView | undefined>(undefined);
  // Undefined until the user types: the field then shows the app's address, also once the app has said it.
  const [typed, setTyped] = useState<string | undefined>(undefined);
  // The app's reason for refusing an address shows until the user types again.
  const [typedSince, setTypedSince] = useState(false);
  const addressId = useId();

  useEffect(() => app.call("checkSpeechPack"), [app]);

  useEffect(() => {
    if (!onLaptop || !laptop) return;
    let current = true;
    void laptop().then((view) => current && setLaptopView(view));
    return () => {
      current = false;
    };
  }, [onLaptop, laptop]);

  if (!phone) return null;
  const address = typed ?? phone.address ?? "";
  const problem = typedSince ? undefined : state.addressRefused;

  function connect(event: FormEvent) {
    event.preventDefault();
    setTypedSince(false);
    app.call("setAddress", address);
  }

  const onPhone = phone.transcription === "phone";
  const attention = phone.refused + phone.untranscribed;
  return (
    <section aria-label="This phone" className="settings-section">
      <h3 className="hud-label m-0 mb-2 text-accent">This phone</h3>
      <p className="m-0 mb-2 text-sm text-muted">Saved in the app on this phone, at once. The laptop does not hold them.</p>
      {outdated(state) && (
        <p role="status" className="m-0 mb-2 text-sm text-pending">
          This app is older than the assistant. Update the app: until then some of what is here does nothing.
        </p>
      )}

      {/* noValidate: the app says why it refused an address, not the browser's own check of a URL field. */}
      <form onSubmit={connect} noValidate className="flex w-full flex-col gap-1 py-2">
        <label className="hud-label" htmlFor={addressId}>
          Address of the assistant
        </label>
        <div className="flex gap-2">
          <input
            id={addressId}
            type="url"
            inputMode="url"
            autoCapitalize="off"
            spellCheck={false}
            value={address}
            onChange={(event) => {
              setTyped(event.target.value);
              setTypedSince(true);
            }}
            className="min-w-0 flex-1 rounded border border-line-soft bg-transparent px-2 py-1 font-mono text-sm"
          />
          <button type="submit" disabled={address.trim() === (phone.address ?? "")} className="hud-button flex-none">
            Connect
          </button>
        </div>
        {problem ? (
          <p role="alert" className="m-0 text-sm text-danger">
            {problem}
          </p>
        ) : (
          <p className="m-0 text-sm text-muted">The client loads from here, and voice notes go here. The app asks you before it moves.</p>
        )}
      </form>

      <div role="group" aria-label="Transcription" className="py-2">
        <p className="hud-label m-0 mb-1">Transcription of voice notes</p>
        {TRANSCRIPTIONS.map(([key, label]) => (
          <Option key={key} label={label} chosen={phone.transcription === key} onChoose={() => app.call("setTranscription", key)} />
        ))}
        {onLaptop && laptopView && laptopNote(laptopView) && (
          <p role="status" className="m-0 mt-1 text-sm text-pending">
            {laptopNote(laptopView)}
          </p>
        )}
      </div>

      {onPhone && (
        <div role="group" aria-label="Language" className="py-2">
          <p className="hud-label m-0 mb-1">Language</p>
          {phone.languages.map((language) => (
            <Option
              key={language.tag}
              label={language.label}
              chosen={language.tag === phone.language}
              onChoose={() => app.call("setLanguage", language.tag)}
            />
          ))}
          <p
            role="status"
            className={`m-0 mt-1 text-sm ${
              phone.speechPack === "installed" || phone.speechPack === null
                ? "text-muted"
                : phone.speechPack === "available" || phone.speechPack === "downloading"
                  ? "text-pending"
                  : "text-danger"
            }`}
          >
            {phone.speechPack ? PACK_TEXT[phone.speechPack] : "Checking the speech pack…"}
          </p>
          {phone.speechPack === "available" && (
            <button type="button" onClick={() => app.call("downloadSpeechPack")} className="hud-button mt-2">
              Download
            </button>
          )}
        </div>
      )}

      <div className="flex flex-wrap items-center gap-2 py-2">
        <p className={`m-0 flex-1 text-sm ${phone.waiting > 0 ? "text-pending" : "text-muted"}`}>
          {phone.waiting > 0
            ? `${plural(phone.waiting, "voice note is", "voice notes are")} waiting on this phone.`
            : "No voice notes are waiting on this phone."}
          {attention > 0 && <span className="text-danger"> {plural(attention, "voice note needs", "voice notes need")} you on the Voice notes tab.</span>}
        </p>
        <button type="button" onClick={() => app.call("openVoiceNotes", reactorPlace())} className="hud-button flex-none">
          Voice notes
        </button>
      </div>
      {app.can("reload") && (
        <div className="flex flex-wrap items-center gap-2 py-2">
          <p className="m-0 flex-1 text-sm text-muted">The client is loaded from the laptop. Load it again when a page is stuck.</p>
          <button type="button" onClick={() => app.call("reload")} className="hud-button flex-none">
            Reload
          </button>
        </div>
      )}
    </section>
  );
}
